//! The one-time lifts `yidam migrate` carries, and when each one goes (#2702).
//!
//! A lift moves a corpus from a shape an old release wrote to the shape this one reads. A
//! corpus runs it once. The operations that change a class are permanent: an ontology changes
//! for as long as it is used. The lifts were accumulating beside them with nothing saying when
//! one could be deleted, so none ever was.
//!
//! The rule is in `VERSIONING.md`: a lift is carried for [`WINDOW`] minor releases, counting
//! the one that introduced it, and the next release removes it. A lift introduced in
//! `cli/v0.12.0` is last carried in the `0.23` series and gone from `cli/v0.24.0`.
//!
//! Three things hold the rule:
//!
//! - every operation says which lifts it carries ([`super::migrate_op::Migration::lifts`]),
//!   and each [`Lift`] names the release that introduced it;
//! - [`overdue`] is a test over [`LIFTS`] and this crate's own version, and it fails once a
//!   lift is past its window and still here;
//! - a lift that is deleted leaves a [`Retired`] record, which `yidam doctor` reads to tell a
//!   repository pinned before the removal which release to install first.

// The table and the gate over it are read by a test and by nothing that ships. What ships reads
// `RETIRED`, through `yidam doctor`.
#![cfg_attr(not(test), allow(dead_code))]

/// How many minor releases carry a one-time lift, counting the one that introduced it.
pub(crate) const WINDOW: u64 = 12;

/// A one-time lift this binary carries.
#[derive(Debug)]
pub(crate) struct Lift {
    /// What it is called: the `yidam migrate` subcommand, or `<subcommand>-<part>` for one
    /// part of a subcommand that also does something permanent.
    pub(crate) name: &'static str,
    /// The release that first carried it, as a `cli/v*` tag.
    pub(crate) introduced: &'static str,
    /// What to delete when it is retired, for the message [`overdue`] gives.
    pub(crate) carried_by: &'static str,
    /// Set for a lift that is past its window and carried on purpose. `None` otherwise.
    pub(crate) held: Option<Held>,
}

/// Why a lift past its window is still carried: its removal is a change of its own.
#[derive(Debug)]
pub(crate) struct Held {
    /// The issue the hold was decided in.
    pub(crate) decided_in: u32,
    /// The issue that removes the lift.
    pub(crate) removal: u32,
    /// The last release that may still carry it. The hold fails once this crate is past it.
    pub(crate) until: &'static str,
}

/// A one-time lift that was deleted. Kept so that a repository older than the removal can be
/// told which release to upgrade through.
#[derive(Debug)]
pub(crate) struct Retired {
    pub(crate) name: &'static str,
    /// The release that first carried it.
    pub(crate) introduced: &'static str,
    /// The last release that carried it: the one to install to run it.
    pub(crate) last_carried_in: &'static str,
}

/// The six lifts that were past their window when the window was decided. Each is carried in
/// one more release, so that taking an upgrade path away is a change the owner sees by itself.
const DECIDED: Held = Held {
    decided_in: 2702,
    removal: 3229,
    until: "cli/v0.38.0",
};

pub(crate) const REFERENCES: Lift = Lift {
    name: "references",
    introduced: "cli/v0.12.0",
    carried_by: "`Operation::References`, `MigrateCommand::References` and \
                 `cmd/migrate_references.rs`",
    held: Some(DECIDED),
};

pub(crate) const FINDINGS: Lift = Lift {
    name: "findings",
    introduced: "cli/v0.13.0",
    carried_by: "`Operation::Findings`, `MigrateCommand::Findings` and `cmd/migrate_findings.rs`",
    held: Some(DECIDED),
};

pub(crate) const ROUTES: Lift = Lift {
    name: "routes",
    introduced: "cli/v0.16.0",
    carried_by: "`Operation::Routes`, `MigrateCommand::Routes` and `cmd/migrate_routes.rs`",
    held: Some(DECIDED),
};

/// The regions `yidam-vendor-update` rewrites in `ci.yml` and `CLAUDE.md` (#1054).
pub(crate) const SCAFFOLD_REGIONS: Lift = Lift {
    name: "scaffold-regions",
    introduced: "cli/v0.17.0",
    carried_by: "the `ci.yml` and `CLAUDE.md` entries of `KINDS` in `cmd/migrate_scaffold.rs`, \
                 and what only they call",
    held: Some(DECIDED),
};

pub(crate) const LOCATIONS: Lift = Lift {
    name: "locations",
    introduced: "cli/v0.19.0",
    carried_by: "`Operation::Locations`, `MigrateCommand::Locations` and \
                 `cmd/migrate_locations.rs`",
    held: Some(DECIDED),
};

/// The loop's two hooks in `.claude/settings.json` (#1444).
pub(crate) const SCAFFOLD_HOOKS: Lift = Lift {
    name: "scaffold-hooks",
    introduced: "cli/v0.24.0",
    carried_by: "the `.claude/settings.json` entry of `KINDS` in `cmd/migrate_scaffold.rs`, and \
                 what only it calls",
    held: Some(DECIDED),
};

pub(crate) const PINS: Lift = Lift {
    name: "pins",
    introduced: "cli/v0.27.0",
    carried_by: "`Operation::Pins`, `MigrateCommand::Pins` and `cmd/migrate_pins.rs`",
    held: None,
};

pub(crate) const USED_BY: Lift = Lift {
    name: "used-by",
    introduced: "cli/v0.27.0",
    carried_by: "`Operation::UsedBy`, `MigrateCommand::UsedBy` and `cmd/migrate_used_by.rs`",
    held: None,
};

/// Every lift this binary carries, oldest first. A test holds it to what the operations say
/// they carry, in both directions.
pub(crate) const LIFTS: &[&Lift] = &[
    &REFERENCES,
    &FINDINGS,
    &ROUTES,
    &SCAFFOLD_REGIONS,
    &LOCATIONS,
    &SCAFFOLD_HOOKS,
    &PINS,
    &USED_BY,
];

/// Every lift that was deleted, oldest first. `yidam doctor` reads it.
pub(crate) const RETIRED: &[Retired] = &[];

/// `cli/v0.12.3`, or `0.12.3`, as numbers. `None` for anything else, a `+build` suffix included.
pub(crate) fn release(tag: &str) -> Option<(u64, u64, u64)> {
    let version = tag.strip_prefix("cli/v").unwrap_or(tag);
    let mut parts = version.split('.').map(|p| p.parse::<u64>().ok());
    let read = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(read)
}

impl Lift {
    /// The first release that does not carry this, as `(major, minor)`: [`WINDOW`] minors
    /// after the one that introduced it. `None` where `introduced` is not a release.
    pub(crate) fn removed_in(&self) -> Option<(u64, u64)> {
        let (major, minor, _) = release(self.introduced)?;
        Some((major, minor + WINDOW))
    }

    /// Whether `running` is past this lift's window. A later major release is.
    fn is_due(&self, running: (u64, u64, u64)) -> Option<bool> {
        Some((running.0, running.1) >= self.removed_in()?)
    }
}

/// What is wrong with `lifts` in a crate at version `running`: a line for each, and none where
/// every lift is inside its window or held. This is the gate.
///
/// A held lift is one past its window that an issue says to carry a little longer. The hold
/// names a last release, so it expires by itself.
pub(crate) fn overdue(lifts: &[&Lift], running: &str) -> Vec<String> {
    let Some(now) = release(running) else {
        return vec![format!("`{running}` is not a version")];
    };
    let mut out = vec![];
    for lift in lifts {
        let Lift {
            name,
            introduced,
            carried_by,
            held,
        } = lift;
        let (Some(due), Some((major, minor))) = (lift.is_due(now), lift.removed_in()) else {
            out.push(format!(
                "`{name}`: introduced in `{introduced}`, which is not a release"
            ));
            continue;
        };
        let gone = format!("cli/v{major}.{minor}.0");
        match (due, held) {
            (false, None) => {}
            (false, Some(h)) => out.push(format!(
                "`{name}` is held by #{}, and its window is open until {gone}: take the hold off",
                h.removal
            )),
            (true, None) => out.push(format!(
                "`{name}` was introduced in {introduced}, so {gone} is the first release without \
                 it, and this is {running}. Delete {carried_by}; take it out of `LIFTS` and out \
                 of its operation's `lifts`; and add `Retired {{ name: \"{name}\", introduced: \
                 \"{introduced}\", last_carried_in: \"cli/v…\" }}` to `RETIRED` in \
                 cmd/migrate_lifts.rs, naming the last release that shipped it. Stage an upgrade \
                 note that names that release. To carry it one release longer instead, set \
                 `held` to the issue that removes it."
            )),
            (true, Some(h)) => match release(h.until) {
                Some(until) if (now.0, now.1) <= (until.0, until.1) => {}
                Some(_) => out.push(format!(
                    "`{name}` was held until {} by #{} (decided in #{}), and this is {running}. \
                     Delete it as #{} says, or move the hold with a reason.",
                    h.until, h.removal, h.decided_in, h.removal
                )),
                None => out.push(format!(
                    "`{name}` is held until `{}`, which is not a release",
                    h.until
                )),
            },
        }
    }
    out
}

/// The retired lifts a repository pinned at `pin` may not have run: each one this binary no
/// longer carries and the pinned release still did.
///
/// `pin` is `.yidam.toml`'s `release`. A repository pinned after the removal upgraded past it
/// already, and whatever it did not lift then, no release in between can lift now.
pub(crate) fn passed_over<'r>(pin: &str, retired: &'r [Retired]) -> Vec<&'r Retired> {
    let Some(pinned) = release(pin) else {
        return vec![];
    };
    retired
        .iter()
        .filter(|r| release(r.last_carried_in).is_some_and(|last| pinned <= last))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::migrate::Operation;
    use crate::cmd::migrate_op::Kind;

    const fn lift(introduced: &'static str, held: Option<Held>) -> Lift {
        Lift {
            name: "example",
            introduced,
            carried_by: "`Operation::Example` and `cmd/migrate_example.rs`",
            held,
        }
    }

    fn hold(until: &'static str) -> Option<Held> {
        Some(Held {
            decided_in: 1,
            removal: 2,
            until,
        })
    }

    /// **The gate.** No lift this binary carries is past its window, unless an issue holds it
    /// and the hold has not run out. The message says what to delete and what to record.
    #[test]
    fn no_lift_is_carried_past_its_window() {
        let late = overdue(LIFTS, env!("CARGO_PKG_VERSION"));
        assert!(late.is_empty(), "\n{}\n", late.join("\n\n"));
    }

    /// Twelve minors are carried, counting the first: `0.12` through `0.23`.
    #[test]
    fn a_lift_is_due_in_the_twelfth_minor_after_its_own() {
        let l = lift("cli/v0.12.0", None);
        assert_eq!(l.removed_in(), Some((0, 24)));
        for inside in ["0.12.0", "0.23.0", "0.23.9"] {
            assert_eq!(overdue(&[&l], inside), Vec::<String>::new(), "{inside}");
        }
        for past in ["0.24.0", "0.38.0", "1.0.0"] {
            let said = overdue(&[&l], past);
            assert_eq!(said.len(), 1, "{past}: {said:?}");
        }
    }

    /// What the gate says names the files to delete and the record to leave.
    #[test]
    fn a_lift_past_its_window_fails_with_what_to_delete_and_what_to_record() {
        let l = lift("cli/v0.12.0", None);
        let said = overdue(&[&l], "0.24.0").join("\n");
        for part in [
            "`example` was introduced in cli/v0.12.0",
            "cli/v0.24.0 is the first release without it",
            "Delete `Operation::Example` and `cmd/migrate_example.rs`",
            "Retired { name: \"example\", introduced: \"cli/v0.12.0\", last_carried_in:",
            "`RETIRED`",
            "upgrade note",
        ] {
            assert!(said.contains(part), "{part}\n{said}");
        }
    }

    /// A hold passes the gate until the release it names, and fails after it.
    #[test]
    fn a_hold_lasts_until_the_release_it_names() {
        let l = lift("cli/v0.12.0", hold("cli/v0.38.0"));
        assert!(overdue(&[&l], "0.37.0").is_empty());
        assert!(overdue(&[&l], "0.38.2").is_empty());
        let said = overdue(&[&l], "0.39.0").join("\n");
        assert!(said.contains("held until cli/v0.38.0 by #2"), "{said}");
    }

    /// A hold on a lift that is not due is a mistake: it would outlive the window unseen.
    #[test]
    fn a_hold_on_a_lift_inside_its_window_is_refused() {
        let l = lift("cli/v0.30.0", hold("cli/v0.38.0"));
        let said = overdue(&[&l], "0.38.0").join("\n");
        assert!(said.contains("take the hold off"), "{said}");
    }

    #[test]
    fn a_release_that_does_not_read_is_named() {
        let l = lift("v0.12", None);
        assert!(overdue(&[&l], "0.38.0")[0].contains("not a release"));
        assert!(overdue(&[], "next")[0].contains("not a version"));
        assert_eq!(release("cli/v0.23.1"), Some((0, 23, 1)));
        assert_eq!(release("cli/v0.23.0+5"), None);
        assert_eq!(release("cli/v0.23"), None);
    }

    /// The tables are well formed: a name is in one of them once, and every release reads.
    #[test]
    fn every_lift_and_every_record_names_releases() {
        let mut names: Vec<&str> = LIFTS.iter().map(|l| l.name).collect();
        names.extend(RETIRED.iter().map(|r| r.name));
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            count,
            "a lift is listed twice, or retired and carried"
        );
        for l in LIFTS {
            assert!(release(l.introduced).is_some(), "{}", l.name);
            assert!(l.introduced.starts_with("cli/v"), "{}", l.name);
        }
        for r in RETIRED {
            let (first, last) = (release(r.introduced), release(r.last_carried_in));
            assert!(first.is_some() && first <= last, "{}", r.name);
        }
    }

    /// One operation of each kind. Every kind is named, so a new one has to be given here.
    fn sample(kind: Kind) -> Operation {
        use crate::cmd::{migrate_move, migrate_promote, migrate_reclass, migrate_remove};
        let s = || "x".to_string();
        match kind {
            Kind::ClassRename => Operation::ClassRename { old: s(), new: s() },
            Kind::PropertyRename => Operation::PropertyRename {
                class: s(),
                old: s(),
                new: s(),
            },
            Kind::PropertyRetype => Operation::PropertyRetype {
                class: s(),
                property: s(),
                new_type: s(),
            },
            Kind::ValueRename => Operation::ValueRename {
                class: s(),
                property: s(),
                from: s(),
                to: s(),
            },
            Kind::EdgeRetarget => Operation::EdgeRetarget {
                class: s(),
                relationship: s(),
                new_target: s(),
            },
            Kind::Promote => Operation::Promote(migrate_promote::Promote {
                class: s(),
                property: s(),
                to: s(),
                also: vec![],
                name_from: s(),
                link: None,
                map: vec![],
                cites: None,
            }),
            Kind::MoveProperty => Operation::MoveProperty(migrate_move::MoveProperty {
                from: s(),
                property: s(),
                to: s(),
                via: None,
                assign: vec![],
                keep: false,
            }),
            Kind::MoveEdge => Operation::MoveEdge(migrate_move::MoveEdge {
                from: s(),
                relationship: s(),
                to: s(),
                via: None,
                assign: vec![],
            }),
            Kind::RemoveProperty => Operation::RemoveProperty(migrate_remove::RemoveProperty {
                class: s(),
                property: s(),
            }),
            Kind::RemoveEdge => Operation::RemoveEdge(migrate_remove::RemoveEdge {
                class: s(),
                relationship: s(),
                target: None,
            }),
            Kind::Split => Operation::Split(migrate_reclass::Split {
                class: s(),
                new: s(),
                instances: vec![],
            }),
            Kind::Merge => Operation::Merge(migrate_reclass::Merge {
                class: s(),
                into: s(),
            }),
            Kind::Retire => Operation::Retire(migrate_reclass::Retire { classes: vec![] }),
            Kind::References => Operation::References,
            Kind::Findings => Operation::Findings,
            Kind::Routes => Operation::Routes,
            Kind::Scaffold => Operation::Scaffold { entries: vec![] },
            Kind::Locations => Operation::Locations,
            Kind::Pins => Operation::Pins,
            Kind::UsedBy => Operation::UsedBy,
        }
    }

    /// `LIFTS` is what the operations carry: nothing an operation declares is missing from it,
    /// and nothing in it is unclaimed. The gate reads `LIFTS`, so a lift left out of it would
    /// never come due.
    #[test]
    fn the_table_is_what_the_operations_say_they_carry() {
        let mut declared: Vec<&str> = vec![];
        let mut kinds = 0;
        let mut next = Some(Kind::FIRST);
        while let Some(kind) = next {
            let op = sample(kind);
            assert_eq!(op.kind(), kind, "the sample of {kind} is another operation");
            let lifts = op.op().lifts();
            assert!(
                lifts.is_empty() || !op.changes_a_class(),
                "{kind} changes a class, which is permanent, and declares a lift"
            );
            declared.extend(lifts.iter().map(|l| l.name));
            kinds += 1;
            next = kind.after();
        }
        assert_eq!(
            kinds, 20,
            "`Kind::after` skips an operation, or one was added"
        );
        let mut listed: Vec<&str> = LIFTS.iter().map(|l| l.name).collect();
        declared.sort_unstable();
        listed.sort_unstable();
        assert_eq!(declared, listed);
    }

    const GONE: &[Retired] = &[
        Retired {
            name: "references",
            introduced: "cli/v0.12.0",
            last_carried_in: "cli/v0.38.0",
        },
        Retired {
            name: "pins",
            introduced: "cli/v0.27.0",
            last_carried_in: "cli/v0.40.1",
        },
    ];

    /// A repository is told of each lift the release it pins still carried, and no other.
    #[test]
    fn a_pin_is_held_to_each_lift_its_release_still_carried() {
        let named =
            |pin: &str| -> Vec<&str> { passed_over(pin, GONE).iter().map(|r| r.name).collect() };
        assert_eq!(named("cli/v0.10.0"), ["references", "pins"]);
        assert_eq!(named("cli/v0.38.0"), ["references", "pins"]);
        assert_eq!(named("cli/v0.39.0"), ["pins"]);
        assert_eq!(named("cli/v0.40.1"), ["pins"]);
        assert!(named("cli/v0.41.0").is_empty());
        assert!(named("a1b2c3d").is_empty());
    }
}
