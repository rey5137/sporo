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

/// AC-M1-08. D-63 vectors use independent big-endian encodings.
#[test]
fn ac_m1_08_sandbox_and_run_vectors() {
    use sporo_core::hash::{BodyHash, InputHash, SandboxSettings, SensesHash};

    let v: serde_json::Value = serde_json::from_str(include_str!("vectors/sandbox.json")).unwrap();
    let digest = |key: &str| Sha256::digest(v[key].as_str().unwrap().as_bytes());
    let settings = SandboxSettings {
        fuel: v["fuel"].as_u64().unwrap(),
        memory_pages: v["memory_pages"].as_u64().unwrap().try_into().unwrap(),
        max_table_elements: v["max_table_elements"]
            .as_u64()
            .unwrap()
            .try_into()
            .unwrap(),
    };
    let key = |s: SandboxSettings| {
        s.run_key(
            BodyHash(digest("body")),
            InputHash(digest("input")),
            SensesHash(digest("senses")),
        )
    };
    assert_eq!(settings.hash().0.to_string(), v["settings_hash"]);
    assert_eq!(key(settings).0.to_string(), v["run_key"]);
    for changed in [
        SandboxSettings {
            max_table_elements: settings.max_table_elements + 1,
            ..settings
        },
        SandboxSettings {
            fuel: settings.fuel + 1,
            ..settings
        },
        SandboxSettings {
            memory_pages: settings.memory_pages + 1,
            ..settings
        },
    ] {
        assert_ne!(changed.hash(), settings.hash());
        assert_ne!(key(changed), key(settings));
    }
}

/// AC-M1-15, D-63, D-79. Vectors computed independently from raw tuple bytes.
#[test]
fn ac_m1_15_test_key_and_set_vectors() {
    use sporo_core::hash::{InputHash, InputSetHash, SettingsHash, TestKey};
    let h = |s: &str| Sha256::digest(s.as_bytes());
    let key = |run, candidate, set, settings| {
        TestKey::derive(
            h(run),
            h(candidate),
            InputSetHash(h(set)),
            SettingsHash(h(settings)),
        )
    };
    let vector = key("run", "candidate", "set", "settings");
    assert_eq!(
        vector.0.to_string(),
        "e3b8127a6679b032bd1fc1579f03836064475b63fbf5b786dd360221a98c7e79"
    );
    for other in [
        key("other", "candidate", "set", "settings"),
        key("run", "other", "set", "settings"),
        key("run", "candidate", "other", "settings"),
        key("run", "candidate", "set", "other"),
    ] {
        assert_ne!(other, vector);
    }
    let [a, b] = ["run", "candidate"].map(|s| InputHash(h(s)));
    assert_eq!(
        InputSetHash::derive(&[a, b]).0.to_string(),
        "5fba86e453aeb2ac4ea025cd4ec47157b1cd0a5807d349052e9cffd50e4a7542"
    );
    assert_ne!(InputSetHash::derive(&[b, a]), InputSetHash::derive(&[a, b]));
}

/// D-80. A fossil is checked with the Wasmtime version it was made on, whatever its file says.
#[test]
fn pinned_version_enters_both_hashes() {
    use sporo_core::hash::*;
    let s = SandboxSettings::new(1, 1);
    let own = SandboxSettings::VERSION;
    assert_eq!(s.hash_on(own), Ok(s.hash()));
    assert_ne!(s.hash_on("1.2.3"), Ok(s.hash()));
    let h = Sha256::digest(b"part");
    let key =
        |version: &str| RunKey::derive(s.hash(), version, BodyHash(h), InputHash(h), SensesHash(h));
    assert_eq!(
        key(own),
        Ok(s.run_key(BodyHash(h), InputHash(h), SensesHash(h)))
    );
    assert_ne!(key("1.2.3"), key(own));
    let long = "1".repeat(256);
    assert!(s.hash_on(&long).is_err() && key(&long).is_err());
}
