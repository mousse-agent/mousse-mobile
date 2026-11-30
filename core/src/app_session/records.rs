use super::{rpc::RpcError, Frame};
use base64ct::{Base64UrlUnpadded, Encoding};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const CHUNK_BYTES: usize = 32 * 1024;
const MAX_SAFE: u64 = (1 << 53) - 1;
pub(super) const SUBJECT: &str = "mousse:lists";

#[derive(Clone, Copy, Default, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Cursor {
    pub epoch: u64,
    pub seq: u64,
}

impl Cursor {
    pub fn parse(value: &Value) -> Result<Self, RpcError> {
        let cursor: Self =
            serde_json::from_value(value.clone()).map_err(|_| RpcError::protocol())?;
        if cursor.epoch > MAX_SAFE || cursor.seq > MAX_SAFE {
            return Err(RpcError::protocol());
        }
        Ok(cursor)
    }
}

/// A descriptor received in direct response to opening this computer's own list.
/// It has scope only on the authenticated connection that returned it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Binding {
    pub stream: String,
    authority: String,
    subject: String,
}

impl Binding {
    pub fn parse(result: &Value) -> Result<Self, RpcError> {
        Self::for_subject(result, "lists", SUBJECT)
    }

    pub fn for_subject(result: &Value, kind: &str, subject: &str) -> Result<Self, RpcError> {
        let descriptor = &result["descriptor"];
        if result["kind"] != kind
            || result["subject"] != subject
            || descriptor["kind"] != "node.thread"
        {
            return Err(RpcError::protocol());
        }
        let id = |key: &str, prefix: &str| {
            descriptor[key]
                .as_str()
                .filter(|value| {
                    value.starts_with(prefix)
                        && value.len() == 30
                        && value[4..]
                            .bytes()
                            .all(|c| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&c))
                })
                .map(str::to_owned)
                .ok_or_else(RpcError::protocol)
        };
        Ok(Self {
            stream: id("id", "str_")?,
            authority: id("authority", "nod_")?,
            subject: subject.into(),
        })
    }

    pub fn subscribe(&self, after: Cursor) -> Value {
        json!({"t":"subscribe","stream":self.stream,"after":after})
    }

    pub fn records(&self, frame: Frame) -> Result<Vec<(Cursor, Value)>, RpcError> {
        let rows = frame.header["records"]
            .as_array()
            .ok_or_else(RpcError::protocol)?;
        if rows.len().checked_mul(2) != Some(frame.parts.len()) {
            return Err(RpcError::protocol());
        }
        rows.iter()
            .zip(frame.parts.chunks_exact(2))
            .map(|(row, parts)| {
                let cursor = Cursor::parse(row)?;
                let envelope = self.envelope(&parts[0], &parts[1])?;
                Ok((cursor, envelope))
            })
            .collect()
    }

    fn envelope(&self, encoded: &[u8], signature: &[u8]) -> Result<Value, RpcError> {
        if signature.len() != 64 {
            return Err(RpcError::protocol());
        }
        let value: Value = serde_json::from_slice(encoded).map_err(|_| RpcError::protocol())?;
        if value["v"] != 1 || value["minor"] != 0 {
            return Err(RpcError::protocol());
        }
        if value["stream"] != self.stream
            || value["author"]["node"] != self.authority
            || value["author"].get("bot").is_some()
            || value["body"]["threadId"] != self.subject
        {
            return Err(super::rpc::refusal(&json!({"code":"forbidden"})));
        }
        Ok(value)
    }
}

#[derive(Default)]
pub(super) struct Assembler {
    pending: Option<Pending>,
}

struct Pending {
    id: String,
    expected: usize,
    hash: String,
    data: Vec<u8>,
}

impl Assembler {
    /// No snapshot is half received: a cursor taken now can be resumed from.
    pub fn idle(&self) -> bool {
        self.pending.is_none()
    }

    pub fn apply(&mut self, envelope: Value) -> Result<Option<Value>, RpcError> {
        let body = &envelope["body"];
        let id = || body["snapshot"].as_str().ok_or_else(RpcError::protocol);
        match envelope["type"].as_str() {
            Some("thread.snapshot.begin") => {
                let expected = body["totalBytes"]
                    .as_u64()
                    .filter(|&n| n > 0 && n <= MAX_BYTES as u64)
                    .ok_or_else(RpcError::protocol)? as usize;
                if body["chunks"].as_u64() != Some(expected.div_ceil(CHUNK_BYTES) as u64) {
                    return Err(RpcError::protocol());
                }
                let hash = body["sha256"]
                    .as_str()
                    .filter(|hash| hash.len() == 43)
                    .ok_or_else(RpcError::protocol)?;
                self.pending = Some(Pending {
                    id: id()?.to_owned(),
                    expected,
                    hash: hash.to_owned(),
                    data: Vec::new(),
                });
            }
            Some("thread.snapshot.chunk") => {
                let Some(pending) = &mut self.pending else {
                    return Ok(None);
                };
                let left = pending.expected - pending.data.len();
                if id()? != pending.id
                    || left == 0
                    || body["index"].as_u64() != Some((pending.data.len() / CHUNK_BYTES) as u64)
                {
                    return Err(RpcError::protocol());
                }
                let data = Base64UrlUnpadded::decode_vec(
                    body["data"].as_str().ok_or_else(RpcError::protocol)?,
                )
                .map_err(|_| RpcError::protocol())?;
                if data.len() != left.min(CHUNK_BYTES) {
                    return Err(RpcError::protocol());
                }
                pending.data.extend(data);
            }
            Some("thread.snapshot.end") => {
                let Some(pending) = self.pending.take() else {
                    return Ok(None);
                };
                if id()? != pending.id
                    || pending.data.len() != pending.expected
                    || body["sha256"] != pending.hash
                    || Base64UrlUnpadded::encode_string(&Sha256::digest(&pending.data))
                        != pending.hash
                {
                    return Err(RpcError::protocol());
                }
                let snapshot: Value =
                    serde_json::from_slice(&pending.data).map_err(|_| RpcError::protocol())?;
                return Ok(Some(snapshot));
            }
            _ => {}
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CallFailureKind;

    #[test]
    fn rejects_foreign_stream_and_foreign_owner() {
        let binding = Binding {
            stream: "opened".into(),
            authority: "paired".into(),
            subject: SUBJECT.into(),
        };
        let envelope = |stream: &str, node: &str| {
            serde_json::to_vec(&json!({
                "v":1,"minor":0,"stream":stream,"author":{"node":node},
                "body":{"threadId":SUBJECT}
            }))
            .unwrap()
        };
        let signature = [0; 64];
        assert!(binding
            .envelope(&envelope("opened", "paired"), &signature)
            .is_ok());
        for (stream, author) in [("foreign", "paired"), ("opened", "foreign")] {
            assert_eq!(
                binding
                    .envelope(&envelope(stream, author), &signature)
                    .unwrap_err()
                    .kind(),
                CallFailureKind::AccessDenied
            );
        }
        assert!(binding
            .envelope(&envelope("opened", "paired"), &signature[..63])
            .is_err());
    }
}
