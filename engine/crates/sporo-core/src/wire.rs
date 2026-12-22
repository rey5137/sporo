//! RFC 0002 wire numbers and canonical JSON shared by input rows and simulator messages.
use crate::json::{canonical_json, parse};
use serde_json::Value;

// Check integer *tokens* before serde can promote an overflowing u64 to f64.
fn safe_numbers(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            b'0'..=b'9' | b'-' => {
                let start = i;
                while i < bytes.len()
                    && matches!(bytes[i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                {
                    i += 1;
                }
                let token = &bytes[start..i];
                if !token.iter().any(|c| matches!(c, b'.' | b'e' | b'E'))
                    && !std::str::from_utf8(token)
                        .ok()
                        .and_then(|s| s.parse::<i64>().ok())
                        .is_some_and(|n| n.unsigned_abs() < 1 << 53)
                {
                    return false;
                }
            }
            _ => i += 1,
        }
    }
    true
}

pub fn decode(bytes: &[u8]) -> Result<Value, String> {
    if !safe_numbers(bytes) {
        return Err("unsafe integer".into());
    }
    parse(bytes).map_err(|e| format!("invalid JSON: {e:?}"))?;
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

pub fn canonical(value: &Value) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if !safe_numbers(&bytes) {
        return Err("unsafe integer".into());
    }
    let canonical = parse(&bytes)
        .and_then(|v| canonical_json(&v))
        .map_err(|e| format!("{e:?}"))?;
    if !safe_numbers(&canonical) {
        return Err("unsafe integer".into());
    }
    Ok(canonical)
}

// R-M1-01. Keep adjacent integers distinct across binary64 readers.
pub fn encode_large_integers(v: &mut Value) {
    match v {
        Value::Object(map) => map.values_mut().for_each(encode_large_integers),
        Value::Array(list) => list.iter_mut().for_each(encode_large_integers),
        Value::Number(n) if n.as_i64().is_some_and(|i| i.unsigned_abs() >= (1 << 53)) => {
            *v = Value::String(n.to_string())
        }
        _ => (),
    }
}

/// The inverse for one string. Only the spelling written above counts (RFC 0003 §3).
pub fn decode_large_integer(s: &str) -> Option<i64> {
    let n = s.parse::<i64>().ok()?;
    (n.unsigned_abs() >= (1 << 53) && n.to_string() == s).then_some(n)
}

/// D-74. Exact binary64 bits, including signed zero, infinities and NaN payloads.
pub fn encode_f64(n: f64) -> Value {
    json!(format!("f64:{:016x}", n.to_bits()))
}

pub fn decode_f64(v: &Value) -> Option<f64> {
    let bits = v.as_str()?.strip_prefix("f64:")?;
    let digits = bits.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (bits.len() == 16 && digits)
        .then(|| u64::from_str_radix(bits, 16).ok())
        .flatten()
        .map(f64::from_bits)
}
pub use serde_json::json;
