//! The CLI consumes the checked-in model output without installing Dafny.
use crate::common;

#[test]
fn link_resolution_and_cycle_reports_match_dafny() {
    let run = common::Run::of(
        common::cleared("python3")
            .arg(common::repo_root().join("yidam/sdks/parity/check_links.py"))
            .arg(common::yidam().get_program()),
    );
    run.ok();
}
