//! Decimal strings on the protocol boundary (R-M1-01, AC-M1-32).

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::str::FromStr;

#[derive(Debug, Eq, PartialEq)]
pub enum DecimalError {
    InvalidDigits,
    Overflow,
}

macro_rules! decimal {
    ($name:ident, $width:ty) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        pub struct $name(pub $width);

        impl FromStr for $name {
            type Err = DecimalError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                if s.is_empty()
                    || (s.len() > 1 && s.starts_with('0'))
                    || !s.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(DecimalError::InvalidDigits);
                }
                s.parse().map(Self).map_err(|_| DecimalError::Overflow)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                String::deserialize(deserializer)?
                    .parse()
                    .map_err(|_: DecimalError| {
                        de::Error::custom(concat!(
                            "expected a canonical decimal ",
                            stringify!($width),
                            " string"
                        ))
                    })
            }
        }
    };
}

decimal!(Seed, u64);
decimal!(BigUint, u128);
