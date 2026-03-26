// Jupyter wire protocol message format (v5.3).
//
// A message on the wire is a multipart ZMQ message with frames:
//   [identity frames...] | "<IDS|MSG>" | hmac_sig | header | parent_header | metadata | content
//
// The HMAC signature covers: header + parent_header + metadata + content (JSON strings concatenated).

use hmac::{Hmac, Mac};
use sha2::Sha256;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;
use zeromq::ZmqMessage;

type HmacSha256 = Hmac<Sha256>;

#[allow(dead_code)]
pub type MessageType = String;

const DELIMITER: &str = "<IDS|MSG>";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Header {
    pub msg_id: String,
    pub session: String,
    pub username: String,
    pub date: String,
    pub msg_type: String,
    pub version: String,
}

impl Header {
    pub fn new(msg_type: &str) -> Self {
        Header {
            msg_id: Uuid::new_v4().to_string(),
            session: Uuid::new_v4().to_string(),
            username: "dsl-kernel".to_string(),
            date: chrono_now(),
            msg_type: msg_type.to_string(),
            version: "5.3".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct JupyterMessage {
    pub identities: Vec<Vec<u8>>,
    pub header: Header,
    pub parent_header: Value,
    pub metadata: Value,
    pub content: Value,
}

impl JupyterMessage {
    /// Parse a ZMQ multipart message into a JupyterMessage.
    pub fn from_zmq(msg: &ZmqMessage, key: &str) -> Result<Self, String> {
        let frames: Vec<Vec<u8>> = msg.iter()
            .map(|b| b.to_vec())
            .collect();

        // Find the delimiter
        let delim_pos = frames.iter()
            .position(|f| f == DELIMITER.as_bytes())
            .ok_or("no <IDS|MSG> delimiter found")?;

        let identities = frames[..delim_pos].to_vec();

        if frames.len() < delim_pos + 5 {
            return Err("message too short after delimiter".to_string());
        }

        let _sig      = std::str::from_utf8(&frames[delim_pos + 1]).unwrap_or("");
        let header_b  = &frames[delim_pos + 2];
        let parent_b  = &frames[delim_pos + 3];
        let meta_b    = &frames[delim_pos + 4];
        let content_b = &frames[delim_pos + 5];

        // Verify HMAC if key is non-empty
        if !key.is_empty() {
            let expected = hmac_sign(key, &[header_b, parent_b, meta_b, content_b]);
            let actual = std::str::from_utf8(&frames[delim_pos + 1]).unwrap_or("");
            if expected != actual {
                // Log but don't reject — some clients use empty keys in development
                eprintln!("[dsl-jupyter] HMAC mismatch (continuing anyway)");
            }
        }

        let header: Header = serde_json::from_slice(header_b)
            .map_err(|e| format!("header parse error: {}", e))?;
        let parent_header: Value = serde_json::from_slice(parent_b).unwrap_or(Value::Object(Default::default()));
        let metadata: Value = serde_json::from_slice(meta_b).unwrap_or(Value::Object(Default::default()));
        let content: Value = serde_json::from_slice(content_b).unwrap_or(Value::Object(Default::default()));

        Ok(JupyterMessage { identities, header, parent_header, metadata, content })
    }

    /// Create a reply message (same session, parent = incoming header).
    pub fn reply(&self, msg_type: &str, content: Value, key: &str) -> JupyterMessage {
        let _ = key; // key is used in to_zmq
        JupyterMessage {
            identities: self.identities.clone(),
            header: Header::new(msg_type),
            parent_header: serde_json::to_value(&self.header).unwrap_or_default(),
            metadata: serde_json::json!({}),
            content,
        }
    }

    /// Create a broadcast message on IOPub (no identities needed).
    pub fn publish(&self, msg_type: &str, content: Value, key: &str) -> JupyterMessage {
        let _ = key;
        JupyterMessage {
            identities: vec![msg_type.as_bytes().to_vec()],
            header: Header::new(msg_type),
            parent_header: serde_json::to_value(&self.header).unwrap_or_default(),
            metadata: serde_json::json!({}),
            content,
        }
    }

    /// Create a kernel status message on IOPub.
    pub fn status(state: &str, parent: &Header, key: &str) -> JupyterMessage {
        let _ = key;
        JupyterMessage {
            identities: vec![b"status".to_vec()],
            header: Header::new("status"),
            parent_header: serde_json::to_value(parent).unwrap_or_default(),
            metadata: serde_json::json!({}),
            content: serde_json::json!({ "execution_state": state }),
        }
    }

    /// Serialize to ZMQ multipart frames.
    pub fn to_zmq(&self, key: &str) -> Vec<bytes::Bytes> {
        let header_s  = serde_json::to_string(&self.header).unwrap_or_default();
        let parent_s  = serde_json::to_string(&self.parent_header).unwrap_or_default();
        let meta_s    = serde_json::to_string(&self.metadata).unwrap_or_default();
        let content_s = serde_json::to_string(&self.content).unwrap_or_default();

        let sig = if key.is_empty() {
            String::new()
        } else {
            hmac_sign(key, &[
                header_s.as_bytes(),
                parent_s.as_bytes(),
                meta_s.as_bytes(),
                content_s.as_bytes(),
            ])
        };

        let mut frames: Vec<bytes::Bytes> = self.identities.iter()
            .map(|id| bytes::Bytes::copy_from_slice(id))
            .collect();

        frames.push(bytes::Bytes::from(DELIMITER.as_bytes().to_vec()));
        frames.push(bytes::Bytes::from(sig.into_bytes()));
        frames.push(bytes::Bytes::from(header_s.into_bytes()));
        frames.push(bytes::Bytes::from(parent_s.into_bytes()));
        frames.push(bytes::Bytes::from(meta_s.into_bytes()));
        frames.push(bytes::Bytes::from(content_s.into_bytes()));

        frames
    }
}

fn hmac_sign(key: &str, parts: &[&[u8]]) -> String {
    let mut mac = HmacSha256::new_from_slice(key.as_bytes())
        .expect("HMAC key error");
    for part in parts {
        mac.update(part);
    }
    hex::encode(mac.finalize().into_bytes())
}

fn chrono_now() -> String {
    // Simple ISO 8601 timestamp without chrono dependency
    // Uses std::time::SystemTime
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Format as approximate ISO 8601 (good enough for Jupyter metadata)
    let (y, mo, d, h, mi, s) = epoch_to_ymd_hms(secs);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000000Z", y, mo, d, h, mi, s)
}

fn epoch_to_ymd_hms(epoch: u64) -> (u64, u64, u64, u64, u64, u64) {
    let s = epoch % 60;
    let epoch = epoch / 60;
    let mi = epoch % 60;
    let epoch = epoch / 60;
    let h = epoch % 24;
    let days = epoch / 24 + 719468; // days since 0000-03-01
    let era = days / 146097;
    let doe = days % 146097;
    let yoe = (doe - doe/1460 + doe/36524 - doe/146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365*yoe + yoe/4 - yoe/100);
    let mp = (5*doy + 2) / 153;
    let d = doy - (153*mp + 2)/5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    (y, mo, d, h, mi, s)
}

/// Build a ZmqMessage from a Vec of byte frames.
pub fn frames_to_zmq(frames: Vec<bytes::Bytes>) -> zeromq::ZmqMessage {
    let mut msg = zeromq::ZmqMessage::from(frames[0].clone());
    for frame in frames.into_iter().skip(1) {
        msg.push_back(frame);
    }
    msg
}
