//! The item engine (ADR-0008): the mod table and, in later tasks of plan 0005, the item
//! state, crafting rules, verdict and moves. No Tauri or overlay dependency, so other
//! callers can use it too.
//!
//! - [`table`]: the trimmed mod table the engine reads.
//! - [`convert`]: builds it from RePoE and Path of Building; the only code that knows
//!   their formats.
//! - [`store`]: downloads the sources and keeps the table in a cache folder.

pub mod convert;
mod essence;
pub mod store;
pub mod table;

pub use table::{ModTable, Side};
