//! The trimmed mod table: everything the engine reads about mods (ADR-0008). Built by
//! [`crate::convert`], cached on disk by [`crate::store`].

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Bumped whenever the table's shape or meaning changes, so a table cached by an older
/// release is downloaded again rather than misread.
pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModTable {
    pub schema: u32,
    /// The game version of the RePoE export (its `version.txt`), e.g. "1.0.0.2.4".
    pub game_version: String,
    /// When the sources were downloaded, in Unix seconds.
    pub fetched_at: u64,
    /// Keyed by the class name the copy's `Item Class:` line shows ("Bucklers").
    pub classes: BTreeMap<String, ItemClass>,
    /// Every mod a pool or an essence names, keyed by RePoE mod id.
    pub mods: BTreeMap<String, Mod>,
    /// Essence name ("Lesser Essence of the Body") → item class name → the mod id the
    /// essence adds to that class.
    pub essences: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemClass {
    /// Base name → indices into `pools`. Bases that share a name share a pool today;
    /// more than one index means they differ and the name alone is ambiguous.
    pub bases: BTreeMap<String, Vec<usize>>,
    pub pools: Vec<Pool>,
}

/// The prefixes and suffixes that roll on one set of bases, by mod family, each
/// family's mod ids in tier order: tier 1 (highest required level) first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub prefix: BTreeMap<String, Vec<String>>,
    pub suffix: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mod {
    /// The affix name the copy shows ("Sanguine"); empty for display-only mods.
    pub name: String,
    /// `None` for mods that are neither, such as the `EssenceDisplay*` mods some
    /// essences name (RePoE generation type `unique`).
    pub side: Option<Side>,
    /// RePoE `type`: every tier of a family shares it.
    pub family: String,
    /// RePoE `groups`: an item carries at most one mod per group.
    pub groups: Vec<String>,
    pub required_level: u32,
    /// The stat text with roll ranges, when RePoE has one.
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Prefix,
    Suffix,
}
