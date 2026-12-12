//! The engine's input (plan 0005 T3): what an advanced copy (Ctrl+Alt+C) says about an
//! item. Callers map their own parsed item to it; the engine reads no copy text.

use crate::table::Side;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The copy's `Item Class:` value ("Bucklers").
    pub class: String,
    /// The base type line of a rare or unique; the name line of a normal or magic item,
    /// which contains the base name.
    pub base: String,
    pub rarity: Rarity,
    pub item_level: u32,
    /// One per prefix or suffix header, in copy order. Implicit, rune and unique
    /// modifiers are not affixes.
    pub affixes: Vec<Affix>,
    pub corrupted: bool,
    pub mirrored: bool,
    pub unidentified: bool,
    pub sanctified: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

/// One `{ [Source] Prefix|Suffix Modifier "Name" (Tier: N) — tags }` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affix {
    pub side: Side,
    pub source: Source,
    /// `None` when the header shows no name or no tier, as an unrevealed mod may.
    pub name: Option<String>,
    pub tier: Option<u32>,
}

/// The header's word before "Prefix" or "Suffix".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// No word.
    Regular,
    Crafted,
    Desecrated,
    Fractured,
    /// A word the engine does not know, as shown.
    Other(String),
}
