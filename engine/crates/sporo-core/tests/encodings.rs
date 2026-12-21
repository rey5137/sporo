//! Canonical JSON and protocol strings (AC-M1-01, AC-M1-32).

use serde_json::Value;
use sporo_core::{
    decimal::{BigUint, DecimalError, Seed},
    json::{Json, JsonError, canonical_json, parse},
};

fn check_bytes(value: &Json, expected: &str) {
    let bytes = canonical_json(value).unwrap();
    assert_eq!(bytes, expected.as_bytes(), "{value:?}");
    assert_eq!(bytes, canonical_json(value).unwrap());
    assert_eq!(bytes, canonical_json(&parse(&bytes).unwrap()).unwrap());
}

/// AC-M1-01. Appendix B covers the notation cutovers and shortest decimal ties.
#[test]
fn rfc8785_number_vectors() {
    let rows = include_str!("vectors/rfc8785.txt")
        .lines()
        .filter(|s| !s.starts_with('#'));
    assert_eq!(rows.clone().count(), 26);
    for row in rows {
        let (hex, expected) = row.split_once(' ').unwrap();
        let value = Json::Number(f64::from_bits(u64::from_str_radix(hex, 16).unwrap()));
        if expected == "reject" {
            assert_eq!(canonical_json(&value), Err(JsonError::NonFinite));
        } else {
            check_bytes(&value, expected);
        }
    }
}

/// AC-M1-01. UTF-16 ordering also applies inside arrays.
#[test]
fn rfc8785_objects_and_escaping() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("vectors/jcs.json")).unwrap();
    assert_eq!(cases.len(), 3);
    for case in cases {
        let value = parse(case["input"].to_string().as_bytes()).unwrap();
        check_bytes(&value, case["expected"].as_str().unwrap());
    }
}

/// AC-M1-01. No non-finite value may become null.
#[test]
fn rejects_invalid_input_and_nested_non_finite_values() {
    for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            canonical_json(&Json::Array(vec![Json::Number(n)])),
            Err(JsonError::NonFinite)
        );
    }
    for text in [
        r#"{"a":1,"\u0061":2}"#,
        r#""\ud800""#,
        "NaN",
        "Infinity",
        "-Infinity",
        "1e309",
        "1 2",
    ] {
        assert!(parse(text.as_bytes()).is_err(), "{text}");
    }
}

/// AC-M1-32. Both implementations compare against the same UTF-8 bytes.
#[test]
fn protocol_strings_and_correct_rounding() {
    let cases: Value = serde_json::from_str(include_str!("vectors/cross_lang.json")).unwrap();
    let seeds: Vec<Seed> = serde_json::from_value(cases["seeds"].clone()).unwrap();
    let integers: Vec<BigUint> = serde_json::from_value(cases["integers"].clone()).unwrap();
    assert_eq!(serde_json::to_value(&seeds).unwrap(), cases["seeds"]);
    assert_eq!(serde_json::to_value(&integers).unwrap(), cases["integers"]);
    let mut floats = Vec::new();
    for pair in cases["floats"].as_array().unwrap() {
        let text = pair[0].as_str().unwrap();
        let Json::Number(n) = parse(text.as_bytes()).unwrap() else {
            panic!("expected number")
        };
        assert_eq!(format!("{:016x}", n.to_bits()), pair[1], "{text}");
        floats.push(Json::Number(n));
    }
    assert_eq!((seeds.len(), integers.len(), floats.len()), (6, 7, 11));
    let value = Json::Object(
        [
            (
                "seeds".into(),
                parse(&serde_json::to_vec(&seeds).unwrap()).unwrap(),
            ),
            (
                "integers".into(),
                parse(&serde_json::to_vec(&integers).unwrap()).unwrap(),
            ),
            ("floats".into(), Json::Array(floats)),
        ]
        .into(),
    );
    check_bytes(&value, cases["expected"].as_str().unwrap());
}

/// AC-M1-32. Strings are unsigned canonical decimal with bounded widths.
#[test]
fn rejects_noncanonical_or_overflowing_protocol_integers() {
    for text in [
        "", "00", "01", "-1", "+1", " 1", "1 ", "1\n", "１", "1.0", "1e3",
    ] {
        assert_eq!(text.parse::<Seed>(), Err(DecimalError::InvalidDigits));
        assert_eq!(text.parse::<BigUint>(), Err(DecimalError::InvalidDigits));
    }
    for raw in ["1", "null", "true", r#""-1""#] {
        assert!(serde_json::from_str::<Seed>(raw).is_err());
        assert!(serde_json::from_str::<BigUint>(raw).is_err());
    }
    assert_eq!(
        "18446744073709551616".parse::<Seed>(),
        Err(DecimalError::Overflow)
    );
    assert_eq!(
        "340282366920938463463374607431768211456".parse::<BigUint>(),
        Err(DecimalError::Overflow)
    );
}
