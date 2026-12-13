//! Wish lists (plan 0005 T4, ADR-0008): what the player wants on each gear slot, saved per
//! named profile with the worn pieces kept as the bar to beat. Saved player data: a file
//! that cannot be read is reported, never written over.

use crate::item::Affix;
use crate::state::ItemState;
use crate::table::{ModTable, Side};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

/// Bumped when the saved shape changes; an older release then refuses the file rather
/// than misread it.
pub const SCHEMA: u32 = 1;

/// The file's name inside the folder the caller names (the overlay's app data folder).
pub const FILE_NAME: &str = "wish-lists.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WishLists {
    pub schema: u32,
    /// The profile items are judged against.
    pub active: String,
    /// Keyed by name, so a second character needs no migration.
    pub profiles: BTreeMap<String, Profile>,
}

impl Default for WishLists {
    /// One empty profile, "Default", active.
    fn default() -> Self {
        let name = "Default".to_string();
        let profiles = BTreeMap::from([(name.clone(), Profile::default())]);
        WishLists { schema: SCHEMA, active: name, profiles }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// A slot with no entries and no worn piece may be absent.
    pub slots: BTreeMap<Slot, SlotList>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotList {
    pub entries: Vec<Entry>,
    /// The advanced copies (Ctrl+Alt+C) of the pieces worn in the slot, as copied: read
    /// again on each use, so parser and mod-table fixes reach them. At most
    /// [`Slot::worn_max`].
    pub worn: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// A mod family ([`crate::table::Mod::family`]).
    pub family: String,
    pub need: Need,
    /// The worst tier that counts (tier 1 is the best); `None`: any tier.
    pub min_tier: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Need {
    Must,
    Nice,
}

/// The nine gear slot types of ADR-0008.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Helmet,
    Body,
    Gloves,
    Boots,
    Belt,
    Amulet,
    Ring,
    MainHand,
    OffHand,
}

impl Slot {
    pub const ALL: [Slot; 9] = [
        Slot::Helmet,
        Slot::Body,
        Slot::Gloves,
        Slot::Boots,
        Slot::Belt,
        Slot::Amulet,
        Slot::Ring,
        Slot::MainHand,
        Slot::OffHand,
    ];

    /// The item classes (the copy's `Item Class:` names, RePoE 1.0) the slot holds. Every
    /// weapon is main hand, including a one-handed weapon wielded in the off hand.
    pub fn classes(self) -> &'static [&'static str] {
        match self {
            Slot::Helmet => &["Helmets"],
            Slot::Body => &["Body Armours"],
            Slot::Gloves => &["Gloves"],
            Slot::Boots => &["Boots"],
            Slot::Belt => &["Belts"],
            Slot::Amulet => &["Amulets"],
            Slot::Ring => &["Rings"],
            Slot::MainHand => &[
                "Bows",
                "Claws",
                "Crossbows",
                "Daggers",
                "Flails",
                "One Hand Axes",
                "One Hand Maces",
                "One Hand Swords",
                "Quarterstaves",
                "Sceptres",
                "Spears",
                "Staves",
                "Talismans",
                "Traps",
                "Two Hand Axes",
                "Two Hand Maces",
                "Two Hand Swords",
                "Wands",
            ],
            Slot::OffHand => &["Bucklers", "Crest Shields", "Foci", "Quivers", "Targes", "Tower Shields"],
        }
    }

    /// The slot an item class goes in; `None` outside the Craft tool's gear (jewels,
    /// flasks, charms, waystones).
    pub fn for_class(class: &str) -> Option<Slot> {
        Slot::ALL.into_iter().find(|s| s.classes().contains(&class))
    }

    /// Worn pieces kept: both rings, one piece elsewhere.
    pub fn worn_max(self) -> usize {
        match self {
            Slot::Ring => 2,
            _ => 1,
        }
    }
}

impl SlotList {
    /// Seed from a worn piece: each mod matched to one family becomes a nice-to-have entry
    /// with its tier as the minimum. A family already listed keeps its entry, so seeding
    /// from the second ring adds to the first and the player's edits stay. Returns the
    /// headers not added: unknown, or shared by two families (never guessed).
    pub fn seed(&mut self, state: &ItemState) -> Vec<Affix> {
        let mut skipped = Vec::new();
        for a in &state.affixes {
            let [found] = a.matches.as_slice() else {
                skipped.push(a.affix.clone());
                continue;
            };
            if !self.entries.iter().any(|e| e.family == found.family) {
                let family = found.family.clone();
                self.entries.push(Entry { family, need: Need::Nice, min_tier: a.affix.tier });
            }
        }
        skipped
    }
}

/// A mod family that rolls on a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyHit {
    pub family: String,
    pub side: Side,
    /// The tier-1 mod's text with numbers as `#` ("+# to maximum Life"); the family
    /// name when the table has no text.
    pub label: String,
    /// The most tiers the family has on any base of the slot.
    pub tiers: u32,
}

/// The mod families that roll on any base of the slot whose label holds every word of
/// `query` (any case), prefixes first, then by label. An empty query lists them all.
pub fn search(table: &ModTable, slot: Slot, query: &str) -> Vec<FamilyHit> {
    let mut hits: BTreeMap<&str, FamilyHit> = BTreeMap::new();
    let pools = slot.classes().iter().filter_map(|c| table.classes.get(*c)).flat_map(|c| &c.pools);
    for pool in pools {
        for (side, families) in [(Side::Prefix, &pool.prefix), (Side::Suffix, &pool.suffix)] {
            for (family, ids) in families {
                let tiers = ids.len() as u32;
                let hit = hits.entry(family.as_str()).or_insert_with(|| FamilyHit {
                    family: family.clone(),
                    side,
                    label: ids
                        .first()
                        .and_then(|id| table.mods.get(id)?.text.as_deref())
                        .map_or_else(|| family.clone(), label),
                    tiers,
                });
                hit.tiers = hit.tiers.max(tiers);
            }
        }
    }
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut found: Vec<FamilyHit> = hits
        .into_values()
        .filter(|h| {
            let label = h.label.to_lowercase();
            words.iter().all(|w| label.contains(w.as_str()))
        })
        .collect();
    found.sort_by(|a, b| (a.side == Side::Suffix, &a.label).cmp(&(b.side == Side::Suffix, &b.label)));
    found
}

/// A family's label, as [`FamilyHit::label`]: the text of its mod with the highest
/// required level; the family name when none of its mods has text.
pub fn family_label(table: &ModTable, family: &str) -> String {
    table
        .mods
        .values()
        .filter(|m| m.family == family && m.text.is_some())
        .max_by_key(|m| m.required_level)
        .and_then(|m| m.text.as_deref())
        .map_or_else(|| family.to_string(), label)
}

/// RePoE stat text as a label: `[Key|Shown]` and `[Shown]` links as their shown words,
/// roll ranges and numbers as `#`, lines joined with " / ".
fn label(text: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[(?:[^\]|]*\|)?([^\]]*)\]").expect("valid regex"));
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\(-?[\d.]+--?[\d.]+\)|\d+(?:\.\d+)?").expect("valid regex"));
    let shown = LINK.replace_all(text, "$1");
    NUMBER.replace_all(&shown, "#").replace('\n', " / ")
}

/// The saved wish lists; `Ok(None)` when there is no file yet. A file that cannot be read
/// or was written in another shape is an error, and the caller must not save over it.
pub fn load(dir: &Path) -> Result<Option<WishLists>, String> {
    let path = dir.join(FILE_NAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("reading {}: {e}", path.display())),
    };
    let lists: WishLists =
        serde_json::from_slice(&bytes).map_err(|e| format!("reading {}: {e}", path.display()))?;
    if lists.schema != SCHEMA {
        return Err(format!("{} is schema {}, this release reads {SCHEMA}", path.display(), lists.schema));
    }
    Ok(Some(lists))
}

/// Write the wish lists, readable, through a temporary file and a rename, so a crash
/// mid-write leaves the previous file whole.
pub fn save(dir: &Path, lists: &WishLists) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(lists)?)?;
    std::fs::rename(tmp, dir.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_drop_links_and_numbers() {
        assert_eq!(label("+(24-27)% to [Resistances|Chaos Resistance]"), "+#% to Chaos Resistance");
        let hybrid = "(39-42)% increased [Evasion|Evasion] Rating\n+(95-136) to [StunThreshold|Stun Threshold]";
        assert_eq!(label(hybrid), "#% increased Evasion Rating / +# to Stun Threshold");
        let leech = "[LifeLeech|Leeches] (9-9.9)% of [Physical] Damage as Life";
        assert_eq!(label(leech), "Leeches #% of Physical Damage as Life");
        assert_eq!(label("+4 to Level of all [Projectile] Skills"), "+# to Level of all Projectile Skills");
        assert_eq!(label("(-10--5)% reduced Cost"), "#% reduced Cost");
    }
}
