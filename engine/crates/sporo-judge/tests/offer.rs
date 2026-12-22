//! AC-M1-16. Exercise the archive's core offer boundary with gated survivors.
use sporo_core::{
    genome::{GeneValue, Genome},
    input::Unit,
    measure::{MeasureSet, Value},
    plan::Plan,
    rank::{Offer, Rank},
};
use sporo_judge::{Baseline, rank};

struct Table(f64);
impl MeasureSet for Table {
    type Error = ();
    fn check(&mut self, _: &str, _: &Value, _: &Value) -> Result<Option<String>, ()> {
        unreachable!()
    }
    fn measure(&mut self, _: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>, ()> {
        Ok(vec![self.0; selections.len()])
    }
    fn measure_output(&mut self, _: &str, _: &Value) -> Result<f64, ()> {
        unreachable!()
    }
}

#[test]
fn gated_offers_match_judge_order() {
    let plan = Plan::read(
        include_str!("support/plan.json")
            .replace("SEED", "42")
            .as_bytes(),
    )
    .unwrap();
    let rows = |_: &mut Table| {
        Ok((0..3)
            .map(|i| Unit {
                id: i.to_string(),
                tags: [("group".into(), i.to_string())].into(),
            })
            .collect())
    };
    let genome = |v| Genome::new([("items.a.x", GeneValue::Int(v))]).unwrap();
    let base = genome(0);
    let baseline = Baseline::new(&plan, &Value::Null, &base, &mut Table(1.), rows).unwrap();
    let a = baseline.survivor();
    let b = baseline.judge(&genome(1), &mut Table(2.), rows).unwrap();
    for scope in [None, Some("1")] {
        let offer = |s: &dyn Offer| Rank::of(s, scope).unwrap();
        assert_eq!(offer(&b).hash, genome(1).hash());
        assert_eq!(offer(&b).changed, 1);
        assert!(offer(&b).best_first(&offer(a)).is_lt());
        assert_eq!(rank(a, &b, scope), offer(a).best_first(&offer(&b)));
    }
    assert!(Rank::of(a, Some("unknown")).is_none());
}
