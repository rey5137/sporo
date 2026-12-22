//! D-72, D-74. Replay the exact request sequence, including the summary's unit order.
use super::*;
use sporo_core::{input::Unit, measure::MeasureSet};

pub(super) fn number(value: f64) -> Value {
    json!(format!("f64:{:016x}", value.to_bits()))
}
fn parse(v: &Value) -> Result<f64> {
    v.as_str()
        .and_then(|s| s.strip_prefix("f64:"))
        .filter(|s| {
            s.len() == 16
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .and_then(|s| u64::from_str_radix(s, 16).ok())
        .map(f64::from_bits)
        .ok_or(Error::Recording)
}
pub struct Recorder<T> {
    pub session: T,
    pub calls: Vec<Value>,
    pub case: String,
}
impl<T: Session> Recorder<T>
where
    T::Error: std::fmt::Display,
{
    fn record(&mut self, request: Value, reply: Value) {
        self.calls.push(json!([request, reply]))
    }
    pub fn infra(&self, e: T::Error) -> Error {
        Error::Infra(format!("{}: {e}", self.case))
    }
    pub fn summary(&mut self, cases: &[Case], results: &[Value]) -> Result<Vec<Unit>> {
        let units = self
            .session
            .summarize(cases, results)
            .map_err(|e| self.infra(e))?;
        self.record(json!(["summary"]), json!(units));
        Ok(units)
    }
}
impl<T: Session> MeasureSet for Recorder<T>
where
    T::Error: std::fmt::Display,
{
    type Error = Error;
    fn check(&mut self, name: &str, params: &Value, baseline: &Value) -> Result<Option<String>> {
        let reply = self
            .session
            .check(name, params, baseline)
            .map_err(|e| self.infra(e))?;
        self.record(json!(["check", name, params, baseline]), json!(reply));
        Ok(reply)
    }
    fn measure(&mut self, name: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>> {
        let reply = self
            .session
            .measure(name, selections)
            .map_err(|e| self.infra(e))?;
        self.record(
            json!(["records", name, selections]),
            Value::Array(reply.iter().copied().map(number).collect()),
        );
        Ok(reply)
    }
    fn measure_output(&mut self, name: &str, baseline: &Value) -> Result<f64> {
        let reply = self
            .session
            .measure_output(name, baseline)
            .map_err(|e| self.infra(e))?;
        self.record(json!(["output", name, baseline]), number(reply));
        Ok(reply)
    }
}
pub struct Replay(std::vec::IntoIter<Value>);
impl Replay {
    pub fn new(bytes: &[u8]) -> Result<Self> {
        let Value::Array(calls) = decode(bytes)? else {
            return Err(Error::Recording);
        };
        Ok(Self(calls.into_iter()))
    }
    pub fn end(&mut self) -> Result<()> {
        if self.0.next().is_some() {
            Err(Error::Recording)
        } else {
            Ok(())
        }
    }
    fn reply(&mut self, request: Value) -> Result<Value> {
        let Some(Value::Array(mut pair)) = self.0.next() else {
            return Err(Error::Recording);
        };
        if pair.len() != 2 || pair[0] != request {
            return Err(Error::Recording);
        }
        Ok(pair.pop().unwrap())
    }
    pub fn summary(&mut self) -> Result<Vec<Unit>> {
        let Value::Array(rows) = self.reply(json!(["summary"]))? else {
            return Err(Error::Recording);
        };
        rows.into_iter()
            .map(|v| {
                let id = string(&v["id"])?;
                let tags = v["tags"]
                    .as_object()
                    .ok_or(Error::Recording)?
                    .iter()
                    .map(|(k, v)| Ok((k.clone(), string(v)?)))
                    .collect::<Result<_>>()?;
                Ok(Unit { id, tags })
            })
            .collect()
    }
}
fn string(v: &Value) -> Result<String> {
    v.as_str().map(str::to_owned).ok_or(Error::Recording)
}
impl MeasureSet for Replay {
    type Error = Error;
    fn check(&mut self, name: &str, params: &Value, baseline: &Value) -> Result<Option<String>> {
        match self.reply(json!(["check", name, params, baseline]))? {
            Value::Null => Ok(None),
            v => Ok(Some(string(&v)?)),
        }
    }
    fn measure(&mut self, name: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>> {
        self.reply(json!(["records", name, selections]))?
            .as_array()
            .ok_or(Error::Recording)?
            .iter()
            .map(parse)
            .collect()
    }
    fn measure_output(&mut self, name: &str, baseline: &Value) -> Result<f64> {
        parse(&self.reply(json!(["output", name, baseline]))?)
    }
}

/// AC-M1-17. Replay requires exactly the recorded requests and preserves D-72 numbers.
#[test]
fn exact_recording() {
    let replies = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 2.5].map(number);
    let bytes = canonical(&json!([[["records", "cost", [[1]]], replies]])).unwrap();
    let mut replay = Replay::new(&bytes).unwrap();
    let values = replay.measure("cost", &[vec![1]]).unwrap();
    assert!(values[0].is_nan());
    assert_eq!(values[1..], [f64::INFINITY, f64::NEG_INFINITY, 2.5]);
    replay.end().unwrap();
    assert_eq!(replay.measure("cost", &[vec![1]]), Err(Error::Recording));
    assert_eq!(
        Replay::new(&bytes).unwrap().measure("cost", &[vec![2]]),
        Err(Error::Recording)
    );
    assert_eq!(Replay::new(&bytes).unwrap().end(), Err(Error::Recording));
}

/// AC-M1-17. Preserve the payload of every binary64 reply through canonical storage.
#[test]
fn number_bits() {
    for x in [
        -0.,
        1e17,
        f64::from_bits(1),
        f64::MAX,
        f64::from_bits(0x7ff8000000000001),
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let bytes = canonical(&number(x)).unwrap();
        assert_eq!(
            parse(&decode(&bytes).unwrap()).unwrap().to_bits(),
            x.to_bits()
        );
    }
}
