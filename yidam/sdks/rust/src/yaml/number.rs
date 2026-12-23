//! A YAML number.

use serde::de::Visitor;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Ordering;
use std::fmt::{self, Debug, Display};
use std::hash::{Hash, Hasher};

/// A YAML number: an unsigned integer, a negative integer, or a float.
///
/// The three are kept apart, so `1` and `1.0` are different numbers and print differently.
/// A float may be `.inf`, `-.inf` or `.nan`; YAML has one NaN, so every NaN is equal to every
/// other and is stored without its sign or payload.
#[derive(Clone, PartialEq, PartialOrd)]
pub struct Number {
    n: N,
}

#[derive(Copy, Clone)]
enum N {
    /// Zero or above. An integer read as non-negative is always this variant.
    PosInt(u64),
    /// Below zero, always.
    NegInt(i64),
    Float(f64),
}

impl Number {
    /// Whether this is an integer that fits an `i64`.
    pub fn is_i64(&self) -> bool {
        match self.n {
            N::PosInt(v) => i64::try_from(v).is_ok(),
            N::NegInt(_) => true,
            N::Float(_) => false,
        }
    }

    /// Whether this is an integer of zero or above.
    pub fn is_u64(&self) -> bool {
        matches!(self.n, N::PosInt(_))
    }

    /// Whether this is a float. `1.0` is; `1` is not.
    pub fn is_f64(&self) -> bool {
        matches!(self.n, N::Float(_))
    }

    /// The integer, when it is one and fits an `i64`.
    pub fn as_i64(&self) -> Option<i64> {
        match self.n {
            N::PosInt(n) => i64::try_from(n).ok(),
            N::NegInt(n) => Some(n),
            N::Float(_) => None,
        }
    }

    /// The integer, when it is one of zero or above.
    pub fn as_u64(&self) -> Option<u64> {
        match self.n {
            N::PosInt(n) => Some(n),
            N::NegInt(_) | N::Float(_) => None,
        }
    }

    /// The number as a float. An integer converts, so this is always `Some`.
    pub fn as_f64(&self) -> Option<f64> {
        match self.n {
            N::PosInt(n) => Some(n as f64),
            N::NegInt(n) => Some(n as f64),
            N::Float(n) => Some(n),
        }
    }

    /// Whether this is `.nan`.
    pub fn is_nan(&self) -> bool {
        match self.n {
            N::PosInt(_) | N::NegInt(_) => false,
            N::Float(f) => f.is_nan(),
        }
    }

    /// Whether this is `.inf` or `-.inf`.
    pub fn is_infinite(&self) -> bool {
        match self.n {
            N::PosInt(_) | N::NegInt(_) => false,
            N::Float(f) => f.is_infinite(),
        }
    }

    /// Whether this is neither infinite nor NaN. Every integer is finite.
    pub fn is_finite(&self) -> bool {
        match self.n {
            N::PosInt(_) | N::NegInt(_) => true,
            N::Float(f) => f.is_finite(),
        }
    }

    /// An order over every number, used to sort mapping entries before comparing mappings.
    pub(super) fn total_cmp(&self, other: &Self) -> Ordering {
        self.n.total_cmp(&other.n)
    }
}

/// The text a number is written as in a key, a message, or `Debug` output.
///
/// A float keeps its point: `1.0` prints as `1.0`, never `1`. The formatting follows
/// `serde_yaml`'s `Number` (MIT OR Apache-2.0), which is what every stored key and message
/// was written with.
impl Display for Number {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.n {
            N::PosInt(i) => formatter.write_str(itoa::Buffer::new().format(i)),
            N::NegInt(i) => formatter.write_str(itoa::Buffer::new().format(i)),
            N::Float(f) if f.is_nan() => formatter.write_str(".nan"),
            N::Float(f) if f.is_infinite() => {
                if f.is_sign_negative() {
                    formatter.write_str("-.inf")
                } else {
                    formatter.write_str(".inf")
                }
            }
            N::Float(f) => formatter.write_str(ryu::Buffer::new().format_finite(f)),
        }
    }
}

impl Debug for Number {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Number({self})")
    }
}

impl PartialEq for N {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::PosInt(a), Self::PosInt(b)) => a == b,
            (Self::NegInt(a), Self::NegInt(b)) => a == b,
            // YAML has one NaN, so two of them are the same number.
            (Self::Float(a), Self::Float(b)) => (a.is_nan() && b.is_nan()) || a == b,
            _ => false,
        }
    }
}

impl PartialOrd for N {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (*self, *other) {
            (Self::Float(a), Self::Float(b)) => {
                if a.is_nan() && b.is_nan() {
                    Some(Ordering::Equal)
                } else {
                    a.partial_cmp(&b)
                }
            }
            _ => Some(self.total_cmp(other)),
        }
    }
}

impl N {
    fn total_cmp(&self, other: &Self) -> Ordering {
        match (*self, *other) {
            (Self::PosInt(a), Self::PosInt(b)) => a.cmp(&b),
            (Self::NegInt(a), Self::NegInt(b)) => a.cmp(&b),
            // A `NegInt` is below zero and a `PosInt` is not.
            (Self::NegInt(_), Self::PosInt(_)) => Ordering::Less,
            (Self::PosInt(_), Self::NegInt(_)) => Ordering::Greater,
            // NaN sorts last.
            (Self::Float(a), Self::Float(b)) => a.partial_cmp(&b).unwrap_or_else(|| {
                if !a.is_nan() {
                    Ordering::Less
                } else if !b.is_nan() {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                }
            }),
            // Integers sort below floats, whatever their values.
            (_, Self::Float(_)) => Ordering::Less,
            (Self::Float(_), _) => Ordering::Greater,
        }
    }
}

/// Every float hashes alike, which is consistent with `==` (equal numbers hash equally) and
/// is all a float used as a mapping key can be given.
impl Hash for Number {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self.n {
            N::Float(_) => 3_i32.hash(state),
            N::PosInt(u) => u.hash(state),
            N::NegInt(i) => i.hash(state),
        }
    }
}

impl Serialize for Number {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self.n {
            N::PosInt(i) => serializer.serialize_u64(i),
            N::NegInt(i) => serializer.serialize_i64(i),
            N::Float(f) => serializer.serialize_f64(f),
        }
    }
}

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct NumberVisitor;

        impl Visitor<'_> for NumberVisitor {
            type Value = Number;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a number")
            }

            fn visit_i64<E>(self, value: i64) -> Result<Number, E> {
                Ok(value.into())
            }

            fn visit_u64<E>(self, value: u64) -> Result<Number, E> {
                Ok(value.into())
            }

            /// Past 64 bits a [`Number`] has no integer, so the nearest float.
            fn visit_i128<E>(self, value: i128) -> Result<Number, E> {
                Ok((value as f64).into())
            }

            fn visit_u128<E>(self, value: u128) -> Result<Number, E> {
                Ok((value as f64).into())
            }

            fn visit_f64<E>(self, value: f64) -> Result<Number, E> {
                Ok(value.into())
            }
        }

        deserializer.deserialize_any(NumberVisitor)
    }
}

macro_rules! from_signed {
    ($($ty:ident)*) => {
        $(
            impl From<$ty> for Number {
                fn from(i: $ty) -> Self {
                    if i < 0 {
                        Self { n: N::NegInt(i as i64) }
                    } else {
                        Self { n: N::PosInt(i as u64) }
                    }
                }
            }
        )*
    };
}

macro_rules! from_unsigned {
    ($($ty:ident)*) => {
        $(
            impl From<$ty> for Number {
                fn from(u: $ty) -> Self {
                    Self { n: N::PosInt(u as u64) }
                }
            }
        )*
    };
}

from_signed!(i8 i16 i32 i64 isize);
from_unsigned!(u8 u16 u32 u64 usize);

impl From<f32> for Number {
    fn from(f: f32) -> Self {
        Self::from(f64::from(f))
    }
}

impl From<f64> for Number {
    fn from(f: f64) -> Self {
        // YAML has one NaN: its sign and payload are dropped here, not carried.
        let f = if f.is_nan() {
            f64::NAN.copysign(1.0)
        } else {
            f
        };
        Self { n: N::Float(f) }
    }
}
