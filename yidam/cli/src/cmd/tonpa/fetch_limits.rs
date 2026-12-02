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

pub const IDLE_VAR: &str = "YIDAM_FETCH_IDLE_SECS";
pub const TOTAL_VAR: &str = "YIDAM_FETCH_TOTAL_SECS";
const IDLE_DEFAULT: u32 = 30;
const TOTAL_DEFAULT: u32 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchLimits {
    pub idle: Duration,
    pub total: Duration,
}

impl FetchLimits {
    /// Read both limits through `env`, so a test passes a closure rather than setting the
    /// process environment.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        Ok(Self {
            idle: seconds(env, IDLE_VAR, IDLE_DEFAULT)?,
            total: seconds(env, TOTAL_VAR, TOTAL_DEFAULT)?,
        })
    }
}

fn seconds(
    env: &dyn Fn(&str) -> Option<String>,
    var: &str,
    default: u32,
) -> Result<Duration, String> {
    let Some(raw) = env(var) else {
        return Ok(Duration::from_secs(default.into()));
    };
    let v = raw.trim();
    if v.is_empty() {
        return Ok(Duration::from_secs(default.into()));
    }
    match v.parse::<u32>() {
        Ok(n) if n > 0 => Ok(Duration::from_secs(n.into())),
        _ => Err(format!(
            "{var} is {raw:?}; set it to a positive whole number of seconds (at most {})",
            u32::MAX
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn unset_gives_thirty_and_three_hundred() {
        let l = FetchLimits::from_env(&read(&[])).unwrap();
        assert_eq!(l.idle, Duration::from_secs(30));
        assert_eq!(l.total, Duration::from_secs(300));
    }

    #[test]
    fn each_variable_sets_its_own_limit_and_an_empty_one_is_unset() {
        let l = FetchLimits::from_env(&read(&[(IDLE_VAR, " 7 "), (TOTAL_VAR, "")])).unwrap();
        assert_eq!(l.idle, Duration::from_secs(7));
        assert_eq!(l.total, Duration::from_secs(300));
    }

    #[test]
    fn a_bad_value_names_the_variable_and_the_value() {
        for bad in ["0", "-1", "1.5", "ten", "5s", "99999999999"] {
            for var in [IDLE_VAR, TOTAL_VAR] {
                let env = move |k: &str| (k == var).then(|| bad.to_string());
                let err = FetchLimits::from_env(&env).unwrap_err();
                assert!(err.contains(var) && err.contains(bad), "{err}");
            }
        }
    }
}
