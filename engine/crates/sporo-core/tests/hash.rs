//! Identity and tuple vectors (R-DET-01, D-62).

use sporo_core::hash::{Field::*, Sha256, TupleError, hash_tuple};

#[test]
fn raw_sha256_matches_known_digest() {
    assert_eq!(
        Sha256::digest(b"abc").to_string(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

/// AC-M1-02 framing only. R-M0-16 reference digest from season_seed.
#[test]
fn tuple_reproduces_reference_framing() {
    let fields = [U64(0x0102030405060708), U32(0x90abcdef)];
    assert_eq!(
        hash_tuple("sporo0/season/v1", &fields).unwrap().to_string(),
        "30edc72ab5c19501fcc8387059198215709c04177c497172fb92928ee39281cb"
    );
}

#[test]
fn tuple_frames_all_field_types_in_order() {
    let fields = [
        U64(0x0102030405060708),
        U32(0x90abcdef),
        Name("猫"),
        Hash(Sha256(std::array::from_fn(|i| i as u8))),
    ];
    let encode = || hash_tuple("sporo/test/v1", &fields).unwrap();
    assert_eq!(encode(), encode());
    assert_eq!(
        encode().to_string(),
        "609baa4204bd3af5c98755c669fec40b7afb1c58cdeedc0cde93fc6160efb064"
    );
    assert_eq!(
        hash_tuple("sporo/test/v1", &[]).unwrap().to_string(),
        "09d2dccc6393777e4c14dd242da6b4fef9b450b89058a5081fb6c81b347c0509"
    );
}

#[test]
fn tuple_checks_ascii_tag_and_utf8_byte_length() {
    for tag in ["a\0b", "a\0", "é"] {
        assert_eq!(hash_tuple(tag, &[]), Err(TupleError::InvalidTag));
    }
    let name = "猫".repeat(85);
    assert!(hash_tuple("sporo/test/v1", &[Name(&name)]).is_ok());
    assert_eq!(
        hash_tuple("sporo/test/v1", &[Name(&(name + "x"))]),
        Err(TupleError::NameTooLong)
    );
}
