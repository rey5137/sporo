//! AC-M1-15. Fixed null experiment on independent draws from the same distribution.
use super::*;
use sporo_core::{
    hash::{Sha256, test_settings_hash},
    streams::precheck_key,
};

struct Mean(Vec<f64>);
impl MeasureSet for Mean {
    type Error = ();
    fn check(&mut self, _: &str, _: &Value, _: &Value) -> Result<Option<String>, ()> {
        unreachable!()
    }
    fn measure_output(&mut self, _: &str, _: &Value) -> Result<f64, ()> {
        unreachable!()
    }
    fn measure(&mut self, name: &str, draws: &[Vec<usize>]) -> Result<Vec<f64>, ()> {
        assert_eq!(name, "mean");
        Ok(draws
            .iter()
            .map(|d| d.iter().map(|&i| self.0[i]).sum::<f64>() / d.len() as f64)
            .collect())
    }
}

#[test]
fn ac_m1_15_null_trials() {
    let rows: Vec<_> = (0..60)
        .map(|i| Unit {
            id: format!("{i:02}"),
            tags: BTreeMap::from([("group".into(), (i % 3).to_string())]),
        })
        .collect();
    let mut passes = 0;
    for seed in 0..1000 {
        let mut noise = Stream::new(precheck_key(seed));
        let mut side = || {
            Mean(
                (0..60)
                    .map(|_| 1. + f64::from(noise.word()) / 4294967296.)
                    .collect(),
            )
        };
        let plan = Plan::read(
            include_str!("plan.json")
                .replace("SEED", &seed.to_string())
                .as_bytes(),
        )
        .unwrap();
        let Promotion::Tested(result, _, _) = run(
            &plan,
            &Value::Null,
            InputSetHash(Sha256::digest(b"null")),
            (&mut side(), Ok(rows.clone())),
            (&mut side(), Ok(rows.clone())),
            256,
            0.,
        )
        .unwrap() else {
            panic!("gate failed")
        };
        passes += usize::from(result.pass);
    }
    println!("null passes {passes}/1000");
    assert!(passes <= 68);
}

#[test]
fn ac_m1_15_strict_lower_bound() {
    let mut gains = vec![0.06; 10_000];
    gains[..500].fill(-1.0);
    gains[500] = 0.05;
    gains.reverse();
    assert_eq!(
        verdict(gains, MINIMUM),
        Verdict {
            lower: 0.05,
            pass: false
        }
    );
    assert_eq!(
        settings_hash(),
        test_settings_hash(10_000, 500, 0.05, 20, 60, 1)
    );
}
