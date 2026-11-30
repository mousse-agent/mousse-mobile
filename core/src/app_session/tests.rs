use super::*;

const VECTORS: &str = include_str!("../../../contracts/app-session/session.json");

fn fixture_frame(header: &Value, parts: &[Vec<u8>]) -> Vec<u8> {
    let mut header = header.clone();
    if !parts.is_empty() {
        header["parts"] = json!(parts.iter().map(Vec::len).collect::<Vec<_>>());
    }
    let json = serde_json::to_vec(&header).unwrap();
    let mut bytes = (json.len() as u32).to_be_bytes().to_vec();
    bytes.extend(json);
    bytes.extend(parts.iter().flatten());
    bytes
}

#[test]
fn app_session_vector_framing() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    for case in vectors["cases"].as_array().unwrap() {
        if let Some(raw) = case.get("rawHeader") {
            assert!(matches!(
                Frame::decode(&fixture_frame(raw, &[])),
                Err(AppError::Protocol)
            ));
            continue;
        }
        for step in case["steps"].as_array().unwrap() {
            if let Some(header) = step.get("send") {
                let mut actual = match header["t"].as_str().unwrap() {
                    "hello" => hello_request(header["name"].as_str().unwrap()),
                    "call" => rpc::call_header(
                        header["id"].as_str().unwrap(),
                        header["method"].as_str().unwrap(),
                        header["params"].clone(),
                        header["deadline"].as_u64().unwrap() as u32,
                    ),
                    other => {
                        assert!(matches!(other, "subscribe" | "snapshot.get"));
                        header.clone()
                    }
                };
                if let Some(idempotency_key) = header["idem"].as_str() {
                    actual["idem"] = json!(idempotency_key);
                }
                assert_eq!(
                    Frame::encode_json(&actual).unwrap(),
                    fixture_frame(header, &[]),
                    "outgoing frame for {}",
                    case["name"]
                );
            }
            let Some(header) = step.get("receive") else {
                continue;
            };
            let parts: Vec<Vec<u8>> = step["partsHex"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|part| {
                    part.as_str()
                        .unwrap()
                        .as_bytes()
                        .chunks_exact(2)
                        .map(|pair| {
                            u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()
                        })
                        .collect()
                })
                .collect();
            let mut wire = fixture_frame(header, &parts);
            if !parts.is_empty() && std::env::var_os("MOUSSE_M6_BREAK_SNAPSHOT_FRAME").is_some() {
                wire.pop();
            }
            for split in 0..wire.len() {
                assert!(Frame::decode(&wire[..split]).unwrap().is_none());
            }
            let length = wire.len();
            wire.extend(fixture_frame(&json!({"t":"caughtUp"}), &[]));
            let (frame, used) = Frame::decode(&wire).unwrap().unwrap();
            assert_eq!(used, length, "frame length for {}", case["name"]);
            assert_eq!(frame.parts, parts);
            let mut decoded = frame.header.clone();
            decoded.as_object_mut().unwrap().remove("parts");
            assert_eq!(&decoded, header);
            match header["t"].as_str().unwrap() {
                "hello" => {
                    let hello = parse_hello(frame).unwrap();
                    assert_eq!(hello._features, ["one-way"]);
                    assert_eq!(hello._role.as_deref(), Some("owner"));
                }
                "result" => assert_eq!(rpc::reply(frame).unwrap(), Some(header["result"].clone())),
                "error" => {
                    let error = rpc::reply(frame).unwrap_err();
                    let expected = match header["error"]["code"].as_str().unwrap() {
                        "forbidden" | "stream_unknown" => crate::CallFailureKind::AccessDenied,
                        "bad_request" => crate::CallFailureKind::DidNotAnswer,
                        code => panic!("unhandled error vector: {code}"),
                    };
                    assert_eq!(error.kind(), expected);
                }
                _ => {}
            }
        }
    }
}
