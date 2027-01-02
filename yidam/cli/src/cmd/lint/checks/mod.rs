//! The invariants `yidam lint` enforces.
//!
//! Each function returns a [`Check`] whether or not it found anything — a check that
//! reports nothing when it passes cannot be distinguished from a check that did not run,
//! and the difference matters when someone is deciding whether the gate covers a case.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::parse::{CATALOG_LOCATION_KINDS, CATALOG_LOCATION_KINDS_RETIRED, CATALOG_TYPES};

use super::model::{Check, CheckSpec, FixEdit, Severity, Violation};
use super::moves::{self, Moves, Step, Went};
use super::quotations::Declared;
use crate::corpus::{
    authored_relationships, edge_views, normalize, sink_classes, source_classes, value_kind,
    written_links, Class, DecisionIndex, DecisionRecord, EdgePolicy, Edges, LinkBounds, Node,
    Omission, Qualifiers, Source, EDGE_KEYS,
};

mod bounds;
mod catalog;
mod claims;
mod classes;
mod copies;
mod cycles;
mod declarations;
mod edges;
mod instances;
mod intervals;
mod parse;
mod properties;
mod prose_links;
mod resolutions;
mod tables;

pub use bounds::*;
pub use catalog::*;
pub use claims::*;
pub use classes::*;
pub use copies::*;
pub use cycles::*;
pub use declarations::*;
pub use edges::*;
pub use instances::*;
pub use intervals::*;
pub use parse::*;
pub use properties::*;
pub use prose_links::*;
pub use resolutions::*;
pub use tables::*;
