use crate::{Error, Result};
use serde_json::Value;

pub fn decode(bytes: &[u8]) -> Result<Value> {
    sporo_core::wire::decode(bytes).map_err(Error::InfraError)
}

pub fn canonical(value: &Value) -> Result<Vec<u8>> {
    sporo_core::wire::canonical(value).map_err(Error::InfraError)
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
