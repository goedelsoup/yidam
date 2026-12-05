//! The two time limits a bundle fetch runs under (#1984).
//!
//! A fetch used to wait without limit on a server that accepted the connection and never
//! answered. There are two limits, each applied to each fetch on its own, and each is a whole
//! number of seconds read from the environment:
//!
//! - the idle limit, `YIDAM_FETCH_IDLE_SECS`, default 30: the fetch fails when nothing arrives
//!   for this long, whether it is still connecting, waiting for the answer, or between two
//!   bytes of the body. A large bundle on a slow line keeps going while bytes keep arriving.
//! - the whole-fetch limit, `YIDAM_FETCH_TOTAL_SECS`, default 300: the fetch fails when it has
//!   not finished by then, however steadily bytes arrive.
//!
//! A value that is not a positive whole number of seconds is an error, never a default and
//! never "no limit". An empty value is unset, as `YIDAM_CONTACT` is.

use std::time::Duration;

use anyhow::Result;

use crate::env::{Env, Var, FETCH_IDLE_SECS, FETCH_TOTAL_SECS};

const IDLE_DEFAULT: u32 = 30;
const TOTAL_DEFAULT: u32 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchLimits {
    pub idle: Duration,
    pub total: Duration,
}

impl FetchLimits {
    /// Read both limits from `env`, so a test passes its own rather than setting the process
    /// environment.
    pub fn from_env(env: &Env) -> Result<Self> {
        Ok(Self {
            idle: seconds(env, &FETCH_IDLE_SECS, IDLE_DEFAULT)?,
            total: seconds(env, &FETCH_TOTAL_SECS, TOTAL_DEFAULT)?,
        })
    }
}

fn seconds(env: &Env, var: &Var, default: u32) -> Result<Duration> {
    Ok(env
        .secs(var)?
        .unwrap_or_else(|| Duration::from_secs(default.into())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE_VAR: &str = FETCH_IDLE_SECS.name;
    const TOTAL_VAR: &str = FETCH_TOTAL_SECS.name;

    #[test]
    fn unset_gives_thirty_and_three_hundred() {
        let l = FetchLimits::from_env(&Env::default()).unwrap();
        assert_eq!(l.idle, Duration::from_secs(30));
        assert_eq!(l.total, Duration::from_secs(300));
    }

    /// The registry's default column is what the docs table is checked against.
    #[test]
    fn the_registry_states_the_same_defaults() {
        assert_eq!(FETCH_IDLE_SECS.default, Some("30"));
        assert_eq!(FETCH_TOTAL_SECS.default, Some("300"));
        assert_eq!(IDLE_DEFAULT.to_string(), "30");
        assert_eq!(TOTAL_DEFAULT.to_string(), "300");
    }

    #[test]
    fn each_variable_sets_its_own_limit_and_an_empty_one_is_unset() {
        let l = FetchLimits::from_env(&Env::of(&[(IDLE_VAR, " 7 "), (TOTAL_VAR, "")])).unwrap();
        assert_eq!(l.idle, Duration::from_secs(7));
        assert_eq!(l.total, Duration::from_secs(300));
    }

    #[test]
    fn a_bad_value_names_the_variable_and_the_value() {
        for bad in ["0", "-1", "1.5", "ten", "5s", "99999999999"] {
            for var in [IDLE_VAR, TOTAL_VAR] {
                let err = FetchLimits::from_env(&Env::of(&[(var, bad)]))
                    .unwrap_err()
                    .to_string();
                assert!(err.contains(var) && err.contains(bad), "{err}");
            }
        }
    }
}
