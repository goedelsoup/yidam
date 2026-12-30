//! Telling what a document *says* from what it *shows*.
//!
//! The implementation is `yidam_core::markdown` since #2378: the SDKs' node-file regen writer
//! reads through the same mask, and two copies of one rule in one language are what this
//! module was written to end. Every reader here keeps its `crate::markdown::` path.

pub use yidam_core::markdown::{blank_into, mask_code, mask_code_spans, mask_fenced, Fences};
