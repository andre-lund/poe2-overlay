//! The trimmed mod table: everything the engine reads about mods (ADR-0008). Built by
//! [`crate::convert`], cached on disk by [`crate::store`].

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Bumped whenever the table's shape or meaning changes, so a table cached by an older
/// release is downloaded again rather than misread.
pub const SCHEMA: u32 = 3;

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
    /// Keyed by essence name ("Lesser Essence of the Body").
    pub essences: BTreeMap<String, Essence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Essence {
    pub kind: EssenceKind,
    /// Item class name → the mod id the essence adds to that class.
    pub mods: BTreeMap<String, String>,
}

/// From the essence's metadata id (`CurrencyLesserEssenceLife`, `CurrencyCorruptedEssence…`).
/// Lesser, normal and greater essences turn a magic item rare; perfect and corrupted ones
/// remove a mod from a rare item (game text, 1.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EssenceKind {
    Lesser,
    Normal,
    Greater,
    Perfect,
    Corrupted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemClass {
    /// Base name → its variants. Bases that share a name are one variant today; more
    /// than one means they differ and the name alone is ambiguous.
    pub bases: BTreeMap<String, Vec<Base>>,
    pub pools: Vec<Pool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Base {
    /// Index into the class's `pools`.
    pub pool: usize,
    /// Change to the prefixes and suffixes allowed, from the base's implicits
    /// (`local_maximum_prefixes_allowed_+`, `local_maximum_suffixes_allowed_+`):
    /// +2 / -2 on a Penumbra Ring, 0 / 0 on most bases.
    pub prefix_limit_change: i32,
    pub suffix_limit_change: i32,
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
