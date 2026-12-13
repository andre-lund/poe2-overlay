//! The item engine (ADR-0008): the mod table and, in later tasks of plan 0005, the item
//! state, crafting rules, verdict and moves. No Tauri or overlay dependency, so other
//! callers can use it too.
//!
//! - [`table`]: the trimmed mod table the engine reads.
//! - [`convert`]: builds it from RePoE and Path of Building; the only code that knows
//!   their formats.
//! - [`store`]: downloads the sources and keeps the table in a cache folder.
//! - [`item`]: the engine's input, what an advanced copy says about an item.
//! - [`state`]: the item read against the table.
//! - [`wish`]: the player's wish lists per gear slot, saved per profile.
//! - [`moves`]: the crafting rules and the moves they allow against a wish list.
//! - [`verdict`]: Craft, Maybe or Skip against a wish list and the worn piece.

pub mod convert;
mod essence;
pub mod item;
pub mod moves;
pub mod state;
pub mod store;
pub mod table;
pub mod verdict;
pub mod wish;

pub use item::{Affix, Item, Rarity, Source};
pub use state::{item_state, ItemState, StateError};
pub use table::{ModTable, Side};
