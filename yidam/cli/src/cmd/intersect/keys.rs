//! The keys of a role, a fixture, a binding and a collation, for the public roster (#2764,
//! #2765): see `src/file_keys.rs`.

use super::binding::{Binding, Seats};
use super::collate::{Collation, CollationFile};
use super::decl::{BindingFile, FixtureFile, RoleFile};
use super::opened::Opened;
use super::role::{load_fixtures, load_role};
use crate::file_keys::File;
use crate::newer::PinAt;
use crate::tiers::Kind;

const BINDING: &str = r#"
fail_on_violated = true

[subject]
corpus = "."

[[layers]]
name = "standards"
corpus = "rules"
role = "monitoring"
classes = { station = ["gage"] }
properties = { station = { gage = { depth = "stage" } } }
relationships = { on = { relationship = "sits-on", direction = "same" } }

[[layers]]
name = "local"
corpus = "ohio"
role = "monitoring"

[[precedence]]
over = "standards"
by = "local:depth"
because = "decision/why"
"#;

const COLLATION: &str = r#"
[template]
corpus = "."
role = "monitoring"

[[seats]]
name = "north"
corpus = "ohio"
classes = { station = ["gage"] }
properties = { station = { gage = { depth = "stage" } } }
relationships = { on = { relationship = "sits-on", direction = "same" } }
"#;

const ROLE: &str = r#"
description = "What a station answers for."

[norms]
class = "norm"
selects = "selects"
judges = "judges"
measures = "measures"
reads = "reads"

[norms.parameters.cap]
type = "number"
description = "The most."

[classes.station]
description = "A place."

[classes.station.properties.depth]
type = "number"
description = "How deep."

[relationships.on]
from = "station"
to = "station"
description = "Sits on."
"#;

const FIXTURE: &str = r#"
[[nodes]]
id = "a"
class = "station"
properties = { depth = "3" }
links = [{ relationship = "on", to = "a" }]
"#;

/// A corpus of nothing but the role `r`, with one fixture.
fn role(role: &str, fixture: &str) -> (tempfile::TempDir, Opened) {
    let tmp = tempfile::tempdir().unwrap();
    let fixtures = tmp.path().join("roles/r/fixtures");
    std::fs::create_dir_all(&fixtures).unwrap();
    std::fs::write(tmp.path().join("roles/r/role.toml"), role).unwrap();
    std::fs::write(fixtures.join("f.toml"), fixture).unwrap();
    let opened = Opened::read("rules", &tmp.path().join("corpus"), "unpinned".into());
    (tmp, opened)
}

pub(crate) fn files() -> Vec<File> {
    vec![
        File::toml::<BindingFile>(
            Kind::Binding,
            ".yidam/intersections/<name>.toml, a binding",
            BINDING,
        )
        .reader("Binding::parse", |text| {
            drop(Binding::parse("b", text.into(), &PinAt::Nowhere).expect("it parses"));
        })
        .reader("Seats::of", |text| {
            drop(Seats::of("b", text, &PinAt::Nowhere).expect("it parses"));
        }),
        File::toml::<CollationFile>(
            Kind::Collation,
            ".yidam/intersections/<name>.toml, a collation",
            COLLATION,
        )
        .reader("Collation::parse", |text| {
            drop(Collation::parse("c", text, &PinAt::Nowhere).expect("it parses"));
        })
        .reader("Seats::of", |text| {
            drop(Seats::of("c", text, &PinAt::Nowhere).expect("it parses"));
        }),
        // The corpus has no class for the norms, so the role is refused after it parses.
        File::toml::<RoleFile>(Kind::Role, ".yidam/roles/<role>/role.toml", ROLE).reader(
            "load_role",
            |text| {
                let (_tmp, corpus) = role(text, FIXTURE);
                drop(load_role(&corpus, "r"));
            },
        ),
        File::toml::<FixtureFile>(
            Kind::Fixture,
            ".yidam/roles/<role>/fixtures/<name>.toml",
            FIXTURE,
        )
        .reader("load_fixtures", |text| {
            let (_tmp, corpus) = role(ROLE, text);
            let file: RoleFile = toml::from_str(ROLE).unwrap();
            drop(load_fixtures(&corpus, "r", &file).expect("it parses"));
        }),
    ]
}
