use crate::{Error, Result};
use serde_json::Value;
use sporo_core::json::{canonical_json, parse};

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

pub fn decode(bytes: &[u8]) -> Result<Value> {
    if !safe_numbers(bytes) {
        return Err(Error::InfraError("unsafe integer".into()));
    }
    parse(bytes).map_err(|e| Error::InfraError(format!("invalid JSON: {e:?}")))?;
    serde_json::from_slice(bytes).map_err(|e| Error::InfraError(e.to_string()))
}

pub fn canonical(value: &Value) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(|e| Error::InfraError(e.to_string()))?;
    if !safe_numbers(&bytes) {
        return Err(Error::InfraError("unsafe integer".into()));
    }
    let canonical = parse(&bytes)
        .and_then(|v| canonical_json(&v))
        .map_err(|e| Error::InfraError(format!("{e:?}")))?;
    if !safe_numbers(&canonical) {
        return Err(Error::InfraError("unsafe integer".into()));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_wire_numbers_are_decodable() {
        for value in [1e20, -1e20, 9007199254740992.0] {
            assert!(
                matches!(canonical(&serde_json::json!([value])), Err(Error::InfraError(s)) if s.contains("unsafe integer"))
            );
        }
        let large = serde_json::json!([1e21, 9007199254740991.0]);
        let bytes = canonical(&large).unwrap();
        assert_eq!(canonical(&decode(&bytes).unwrap()).unwrap(), bytes);
    }

    #[test]
    fn strict_numbers_and_canonical_replies() {
        for invalid in [
            "9007199254740992",
            "-9007199254740992",
            "184467440737095516160",
            "NaN",
            "1e999",
            r#"{"a":1,"a":2}"#,
            r#""\ud800""#,
            "{}x",
        ] {
            assert!(decode(invalid.as_bytes()).is_err(), "{invalid}");
        }
        assert!(decode(&[0xff]).is_err());
        assert_eq!(
            canonical(&decode(br#"{"z":17.0,"a":"9007199254740993"}"#).unwrap()).unwrap(),
            br#"{"a":"9007199254740993","z":17}"#
        );
    }
}
