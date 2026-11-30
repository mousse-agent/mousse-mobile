use super::PairingError;
use mousse_net_core::mux::PriorityClass;
use mousse_net_io::Connection;
use serde_json::{json, Value};
use std::time::Duration;

const MAX_MESSAGE_BYTES: usize = 64 * 1024;
const HEADER_BYTES: usize = 4;

/// Mirrors the desktop's netEngine/session/frame.ts and session/client.ts.
pub(crate) async fn exchange(connection: &Connection, name: &str) -> Result<(), PairingError> {
    tokio::time::timeout(Duration::from_secs(15), async {
        let stream = connection
            .open_stream(PriorityClass::Interactive, "mousse.hello")
            .await?;
        let (mut reader, writer) = stream.split();
        let request = serde_json::to_vec(&json!({
            "t": "hello", "proto": 1, "name": name,
            "features": ["one-way"], "deviceKind": "phone",
        }))
        .map_err(|_| PairingError::AppProtocol)?;
        let mut frame = (request.len() as u32).to_be_bytes().to_vec();
        frame.extend_from_slice(&request);
        writer.write(&frame).await?;

        let mut received = Vec::new();
        while let Some(chunk) = reader.read().await? {
            if chunk.len() > MAX_MESSAGE_BYTES - received.len() {
                return Err(PairingError::AppProtocol);
            }
            received.extend_from_slice(&chunk);
            if received.len() < HEADER_BYTES {
                continue;
            }
            let header = u32::from_be_bytes(received[..HEADER_BYTES].try_into().unwrap()) as usize;
            if header > MAX_MESSAGE_BYTES - HEADER_BYTES {
                return Err(PairingError::AppProtocol);
            }
            if received.len() < HEADER_BYTES + header {
                continue;
            }
            let response: Value =
                serde_json::from_slice(&received[HEADER_BYTES..HEADER_BYTES + header])
                    .map_err(|_| PairingError::AppProtocol)?;
            if response["t"] != "hello"
                || response["proto"].as_u64().is_none()
                || response
                    .get("parts")
                    .is_some_and(|parts| parts.as_array().is_none_or(|a| !a.is_empty()))
            {
                return Err(PairingError::AppProtocol);
            }
            if response["proto"] != 1 {
                return Err(PairingError::NeedsUpdate);
            }
            writer.finish();
            return Ok(());
        }
        Err(PairingError::AppProtocol)
    })
    .await
    .map_err(|_| PairingError::AppProtocol)?
}
