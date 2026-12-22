//! Numeric genome identity (R-IFC-03, AC-M1-01).

use sporo_core::genome::{GeneValue, Genome, GenomeError};
use sporo_core::hash::{GenomeHash, Sha256, TupleError};

/// AC-M1-01. Check all six orders against the same D-62 bytes.
#[test]
fn genome_hash_is_independent_of_insertion_order() {
    let a = ("attack", GeneValue::Int(-2));
    let b = ("cost", GeneValue::from(-0.0));
    let c = ("猫", GeneValue::Int(i64::MAX));
    let mut bytes = b"sporo/genome/v1\0".to_vec();
    bytes.extend(3_u64.to_be_bytes());
    bytes.extend(b"\x06attack\x03int");
    bytes.extend((-2_i64).to_be_bytes());
    bytes.extend(b"\x04cost\x05float");
    bytes.extend((-0.0_f64).to_be_bytes());
    bytes.extend("\x03猫\x03int".as_bytes());
    bytes.extend(i64::MAX.to_be_bytes());
    let expected = GenomeHash(Sha256::digest(&bytes));

    for order in [
        [a, b, c],
        [a, c, b],
        [b, a, c],
        [b, c, a],
        [c, a, b],
        [c, b, a],
    ] {
        let genome = Genome::new(order).unwrap();
        assert_eq!(genome, Genome::new(order).unwrap());
        assert_eq!(genome.hash(), expected);
        assert!(
            genome
                .genes()
                .iter()
                .map(|(k, v)| (k.as_str(), *v))
                .eq([a, b, c])
        );
    }
}

/// AC-M1-01. Even identical payload bits in different kinds have distinct identities.
#[test]
fn genome_hash_distinguishes_names_kinds_and_exact_values() {
    let hash = |name, value| Genome::new([(name, value)]).unwrap().hash();
    let zero = hash("x", GeneValue::from(0.0));
    assert_ne!(zero, hash("x", GeneValue::from(-0.0)));
    assert_ne!(zero, hash("x", GeneValue::from(f64::from_bits(1))));
    assert_ne!(zero, hash("x", GeneValue::Int(0)));
    assert_ne!(zero, hash("y", GeneValue::from(0.0)));
    assert_ne!(
        hash("x", GeneValue::Int(i64::MIN)),
        hash("x", GeneValue::Int(i64::MIN + 1))
    );
}

/// AC-M1-01. Raw float bits go through the same validation as converted floats.
#[test]
fn genome_rejects_non_finite_values() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for gene in [GeneValue::from(value), GeneValue::Float(value.to_bits())] {
            assert_eq!(
                Genome::new([("x", gene)]),
                Err(GenomeError::NonFinite("x".into()))
            );
        }
    }
}

/// AC-M1-01. Name uniqueness and D-62 length are checked before returning a genome.
#[test]
fn genome_rejects_duplicate_and_oversized_names() {
    let value = GeneValue::Int(1);
    for other in [value, GeneValue::from(1.0)] {
        assert_eq!(
            Genome::new([("x", value), ("x", other)]),
            Err(GenomeError::DuplicateName("x".into()))
        );
    }
    assert!(Genome::new([("猫".repeat(85), value)]).is_ok());
    assert_eq!(
        Genome::new([("猫".repeat(86), value)]),
        Err(GenomeError::Tuple(TupleError::NameTooLong))
    );
}

#[test]
fn choice_and_body_vectors() {
    use sporo_core::hash::{BodyHash, TemplateHash, rule_id};
    let v: serde_json::Value = serde_json::from_str(include_str!("vectors/body.json")).unwrap();
    let path = "creatures.10.color";
    let derive = || {
        let genome = Genome::new([(path, GeneValue::Choice(2))]).unwrap().hash();
        let template =
            TemplateHash::derive(Sha256::digest(b"manifest"), Sha256::digest(b"component"));
        assert_eq!(v["template"], template.0.to_string());
        let body = BodyHash::derive(template, Sha256::digest(b"baseline"), genome);
        (genome.0, rule_id(path).unwrap(), body.0)
    };
    let ids = derive();
    assert_eq!(ids, derive());
    assert_eq!(v["choice"], ids.0.to_string());
    assert_eq!(v["rule"], ids.1.to_string());
    assert_eq!(v["body"], ids.2.to_string());
    assert_ne!(ids.1, rule_id("creatures.1.color").unwrap());
    assert_ne!(
        ids.0,
        Genome::new([(path, GeneValue::Int(2))]).unwrap().hash().0
    );
}
