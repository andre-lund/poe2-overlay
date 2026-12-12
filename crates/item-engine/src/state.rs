//! Item state (plan 0005 T3): an [`Item`] read against the mod table. Mods are matched on
//! item class + affix name + tier, never on values (ADR-0008); what the table does not
//! settle is reported, never guessed.

use crate::item::{Affix, Item, Rarity, Source};
use crate::table::{Base, ItemClass, ModTable, Pool, Side};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemState {
    /// The base name as the table has it.
    pub base: String,
    pub affixes: Vec<AffixState>,
    pub prefixes: Slots,
    pub suffixes: Slots,
    /// An item carries at most one crafted and one desecrated mod (0.5.0 patch notes).
    pub crafted: Slots,
    pub desecrated: Slots,
    /// Mods a Fracturing Orb could lock: regular and crafted ones. Desecrated mods cannot
    /// be fractured (1.0 patch notes); fractured and unknown-source ones are not counted.
    /// Crafted mods counting is an assumption to check in game. Fracturing needs 4 (1.0).
    pub fracturable: u32,
    pub blocks: Vec<Block>,
    /// Every mod family the base rolls, with the best tier this item level reaches.
    pub reach: BTreeMap<String, Reach>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slots {
    pub used: u32,
    pub max: u32,
}

impl Slots {
    pub fn open(&self) -> u32 {
        self.max.saturating_sub(self.used)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffixState {
    pub affix: Affix,
    /// The mods this header can be: none when the table does not have it (data may be
    /// out of date) or the header shows no name or tier; more than one when two
    /// families share the name at that tier, as on some maces, swords and wands.
    pub matches: Vec<Found>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub mod_id: String,
    pub family: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    pub side: Side,
    /// How many tiers the family has on this base.
    pub tiers: u32,
    /// The best tier whose required level the item level meets; `None` when none does.
    pub best: Option<u32>,
}

/// States that stop or limit crafting. Which moves each one rules out is T5's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Corrupted,
    Mirrored,
    Unidentified,
    Sanctified,
    Unique,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateError {
    /// An identified magic or rare item with no prefix or suffix headers: a plain
    /// Ctrl+C copy, which carries no affix names or tiers.
    NeedsAdvancedCopy,
    /// The table has no such item class: data out of date, or a pre-1.0 class.
    UnknownClass(String),
    /// The class has no base by that name: data out of date.
    UnknownBase(String),
    /// Bases of that name differ in mod pool or affix limits.
    AmbiguousBase(String),
}

pub fn item_state(table: &ModTable, item: &Item) -> Result<ItemState, StateError> {
    let can_have_affixes = matches!(item.rarity, Rarity::Magic | Rarity::Rare);
    if can_have_affixes && !item.unidentified && item.affixes.is_empty() {
        return Err(StateError::NeedsAdvancedCopy);
    }
    let class = table
        .classes
        .get(&item.class)
        .ok_or_else(|| StateError::UnknownClass(item.class.clone()))?;
    let (base_name, base) = find_base(class, &item.base)?;
    let pool = &class.pools[base.pool];

    let affixes: Vec<AffixState> = item
        .affixes
        .iter()
        .map(|a| AffixState { affix: a.clone(), matches: find_mods(table, pool, a) })
        .collect();
    let count = |f: &dyn Fn(&Affix) -> bool| item.affixes.iter().filter(|a| f(a)).count() as u32;

    let blocks = [
        (item.corrupted, Block::Corrupted),
        (item.mirrored, Block::Mirrored),
        (item.unidentified, Block::Unidentified),
        (item.sanctified, Block::Sanctified),
        (item.rarity == Rarity::Unique, Block::Unique),
    ]
    .into_iter()
    .filter_map(|(on, b)| on.then_some(b))
    .collect();

    let mut reach = BTreeMap::new();
    for (side, families) in [(Side::Prefix, &pool.prefix), (Side::Suffix, &pool.suffix)] {
        for (family, ids) in families {
            let best = ids
                .iter()
                .position(|id| table.mods.get(id).is_some_and(|m| m.required_level <= item.item_level))
                .map(|i| i as u32 + 1);
            reach.insert(family.clone(), Reach { side, tiers: ids.len() as u32, best });
        }
    }

    Ok(ItemState {
        base: base_name.clone(),
        prefixes: Slots {
            used: count(&|a| a.side == Side::Prefix),
            max: affix_limit(item.rarity, base.prefix_limit_change),
        },
        suffixes: Slots {
            used: count(&|a| a.side == Side::Suffix),
            max: affix_limit(item.rarity, base.suffix_limit_change),
        },
        crafted: Slots { used: count(&|a| a.source == Source::Crafted), max: 1 },
        desecrated: Slots { used: count(&|a| a.source == Source::Desecrated), max: 1 },
        fracturable: count(&|a| matches!(a.source, Source::Regular | Source::Crafted)),
        affixes,
        blocks,
        reach,
    })
}

/// The base named by the line: an exact name, else the longest base name the line
/// contains (a magic item's name line holds its base).
pub(crate) fn find_base<'a>(class: &'a ItemClass, line: &str) -> Result<(&'a String, &'a Base), StateError> {
    let (name, variants) = class
        .bases
        .get_key_value(line)
        .or_else(|| {
            class
                .bases
                .iter()
                .filter(|(name, _)| line.contains(name.as_str()))
                .max_by_key(|(name, _)| name.len())
        })
        .ok_or_else(|| StateError::UnknownBase(line.to_string()))?;
    match variants.as_slice() {
        [base] => Ok((name, base)),
        _ => Err(StateError::AmbiguousBase(name.clone())),
    }
}

/// Every family on the header's side whose mod at the header's tier has its name.
fn find_mods(table: &ModTable, pool: &Pool, affix: &Affix) -> Vec<Found> {
    let (Some(name), Some(tier)) = (&affix.name, affix.tier) else { return Vec::new() };
    let Some(index) = (tier as usize).checked_sub(1) else { return Vec::new() };
    let families = match affix.side {
        Side::Prefix => &pool.prefix,
        Side::Suffix => &pool.suffix,
    };
    families
        .iter()
        .filter_map(|(family, ids)| {
            let id = ids.get(index)?;
            (table.mods.get(id)?.name == *name).then(|| Found { mod_id: id.clone(), family: family.clone() })
        })
        .collect()
}

/// Prefixes or suffixes allowed, Path of Building's rule (`Classes/Item.lua`): one per
/// side on magic items and three on rares, moved by the base's change and held to 0-2 on
/// magic and 0-6 on rare items. Normal and unique items have none to fill.
pub(crate) fn affix_limit(rarity: Rarity, change: i32) -> u32 {
    let (base, most) = match rarity {
        Rarity::Magic => (1, 2),
        Rarity::Rare => (3, 6),
        Rarity::Normal | Rarity::Unique => return 0,
    };
    (base + change).clamp(0, most) as u32
}
