//! One canonical JSON request to the promotion runner and its closed reply (D-79, INV-2).
//! No reply field can carry a case, a unit, a reason, a row or a raw measure.
use crate::{
    hash::{InputSetHash, SettingsHash, Sha256, TestKey, test_settings_hash},
    measure::Value,
    store::reference,
    wire::{canonical, decode, decode_f64, encode_f64, json},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Refuse an unusable set before the search starts.
    Check,
    Test {
        candidate: Sha256,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub root: String,
    pub simulator: String,
    pub run: Sha256,
    pub action: Action,
}

impl Request {
    pub fn bytes(&self) -> Vec<u8> {
        let mut v = json!({"format":1,"action":"check","root":self.root,
            "simulator":self.simulator,"run":self.run.to_string()});
        if let Action::Test { candidate } = self.action {
            v["action"] = json!("test");
            v["candidate"] = json!(candidate.to_string());
        }
        canonical(&v).expect("strings and a fixed integer")
    }

    /// Accept only the exact bytes this format writes.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let v = decode(bytes).ok()?;
        let request = Self {
            root: v["root"].as_str()?.into(),
            simulator: v["simulator"].as_str()?.into(),
            run: hash(&v["run"])?,
            action: match v["action"].as_str()? {
                "check" => Action::Check,
                "test" => Action::Test {
                    candidate: hash(&v["candidate"])?,
                },
                _ => return None,
            },
        };
        (request.bytes() == bytes).then_some(request)
    }
}

fn hash(v: &Value) -> Option<Sha256> {
    reference(v.as_str()?).ok()
}

macro_rules! names {
    ($(#[$doc:meta])* $id:ident { $($variant:ident = $name:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $id { $($variant),+ }
        impl $id {
            pub const ALL: &[Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name),+ }
            }
            pub fn read(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.name() == name)
            }
        }
    };
}

names!(Verdict {
    Pass = "pass",
    Fail = "fail",
    Undefined = "undefined",
});

names!(
    /// A category only. The runner keeps the details in the vault.
    Refusal {
        Spent = "spent",
        Stratum = "stratum",
        Total = "total",
        Run = "run",
        Identity = "identity",
        Reimport = "reimport",
        Inputs = "inputs",
        Claimed = "claimed",
        Expired = "expired",
        Record = "record",
        Simulator = "simulator",
        Store = "store",
        Internal = "internal",
    }
);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tested {
    pub verdict: Verdict,
    pub lower: f64,
    pub whole: f64,
    pub units: u64,
    pub set: InputSetHash,
    pub key: TestKey,
}

/// The public bar of the test. With the judge version it gives the settings hash (D-63, D-80).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestRule {
    pub resamples: u64,
    pub lower_index: u64,
    pub minimum_gain: f64,
    pub units_per_stratum: u64,
    pub units_total: u64,
}
impl TestRule {
    pub fn hash(&self, judge_version: u64) -> SettingsHash {
        test_settings_hash(
            self.resamples,
            self.lower_index,
            self.minimum_gain,
            self.units_per_stratum,
            self.units_total,
            judge_version,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    Ready,
    NoInputs,
    Refused(Refusal),
    Tested(Tested),
}

impl Reply {
    pub fn bytes(&self) -> Vec<u8> {
        let v = match self {
            Self::Ready => json!({"format":1,"status":"ready"}),
            Self::NoInputs => json!({"format":1,"status":"no_inputs"}),
            Self::Refused(r) => json!({"format":1,"status":"refused","category":r.name()}),
            Self::Tested(t) => json!({"format":1,"status":"tested","verdict":t.verdict.name(),
                "lower":encode_f64(t.lower),"whole":encode_f64(t.whole),"units":t.units,
                "set":t.set.0.to_string(),"test":t.key.0.to_string()}),
        };
        canonical(&v).expect("strings and counts")
    }

    /// Accept only the exact bytes this format writes, so no extra field can carry text out.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let v = decode(bytes).ok()?;
        let reply = match v["status"].as_str()? {
            "ready" => Self::Ready,
            "no_inputs" => Self::NoInputs,
            "refused" => Self::Refused(Refusal::read(v["category"].as_str()?)?),
            "tested" => Self::Tested(Tested {
                verdict: Verdict::read(v["verdict"].as_str()?)?,
                lower: decode_f64(&v["lower"])?,
                whole: decode_f64(&v["whole"])?,
                units: v["units"].as_u64()?,
                set: InputSetHash(hash(&v["set"])?),
                key: TestKey(hash(&v["test"])?),
            }),
            _ => return None,
        };
        (reply.bytes() == bytes).then_some(reply)
    }
}

/// AC-M1-19. Every message survives a round trip. An added field, value or space is refused.
#[test]
fn closed_messages() {
    let h = Sha256::digest(b"run");
    for action in [Action::Check, Action::Test { candidate: h }] {
        let request = Request {
            root: "/project".into(),
            simulator: "game".into(),
            run: h,
            action,
        };
        assert_eq!(Request::read(&request.bytes()), Some(request));
    }
    let tested = Tested {
        verdict: Verdict::Undefined,
        lower: f64::NEG_INFINITY,
        whole: -0.,
        units: 60,
        set: InputSetHash(h),
        key: TestKey(h),
    };
    let mut replies = vec![Reply::Ready, Reply::NoInputs, Reply::Tested(tested)];
    replies.extend(Refusal::ALL.iter().map(|&r| Reply::Refused(r)));
    for reply in replies {
        let bytes = reply.bytes();
        assert_eq!(Reply::read(&bytes), Some(reply));
        let mut extra = decode(&bytes).unwrap();
        extra["reason"] = json!("case");
        assert_eq!(Reply::read(&canonical(&extra).unwrap()), None);
        assert_eq!(Reply::read(&[&bytes[..], b" "].concat()), None);
    }
    assert_eq!(
        Reply::read(br#"{"category":"unit-7","format":1,"status":"refused"}"#),
        None
    );
}
