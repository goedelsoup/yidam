//! The numeric arguments of `pack`, `estimate` and `bench` reach the report through the
//! binary.
//!
//! Each command's arguments live in a `clap::Args` struct (#1629), and `run(self)` hands the
//! fields on by position. A parser test holds that a flag lands in its field; it cannot see
//! `run` pass two `usize`s in the wrong order. These tests read the number back out of the
//! report, with a distinct value for every flag so that a swap shows.
//!
//! `--anchor-k` is passed to `estimate` only so that a swap with `--limit` shows: it is neither
//! 1 (its default, and the `--limit` used) nor the limit. Its own effect on a report is
//! untested, because it only changes one when the query resolves through an index, and no
//! example ships one.

use crate::common;

fn json(e: &common::Example, args: &[&str]) -> serde_json::Value {
    let (out, err, code) = e.run(args);
    assert_eq!(code, 0, "`yidam {args:?}` failed: {err}");
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("`yidam {args:?}` is not JSON: {e}"))
}

/// `pack --budget` is the budget the report states.
#[test]
fn pack_budget_is_the_budget_it_reports() {
    let e = common::Example::materialize("streamflow");
    let v = json(
        &e,
        &["pack", "reach", "--budget", "777", "--format", "json"],
    );
    assert_eq!(v["budget"]["tokens"], 777, "{v}");
}

/// `estimate --limit`, `--budget` and `--select` each land where the report shows them.
#[test]
fn estimate_limit_budget_and_select_land_in_their_own_places() {
    let e = common::Example::materialize("streamflow");
    let v = json(
        &e,
        &[
            "estimate",
            "reach",
            "--limit",
            "1",
            "--anchor-k",
            "3",
            "--budget",
            "777",
            "--select",
            "node",
            "--format",
            "json",
        ],
    );
    assert_eq!(v["limit"], 1, "{v}");
    assert_eq!(v["budget"], 777, "{v}");
    assert_eq!(v["projections"][0]["rows"], 1, "{v}");
    assert_eq!(v["projections"][0]["select"], "node", "{v}");
}

/// `bench --budget` is the budget the report states.
#[test]
fn bench_budget_is_the_budget_it_reports() {
    let e = common::Example::materialize("streamflow");
    let v = json(
        &e,
        &["bench", "--keyword", "--budget", "7", "--format", "json"],
    );
    assert_eq!(v["budget"], 7, "{v}");
}
