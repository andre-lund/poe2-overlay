//! Crafting rules and moves (plan 0005 T5, ADR-0008): which crafting items can be used on
//! an item now, and what each can do for the slot's wish list. Rules, not odds: 1.0 has no
//! spawn weights, so a move says which missing wish-list mods it can add, never how likely.
//! Each rule cites the game text or patch note it comes from.
//!
//! Covered: the orbs that add, remove or lock mods, and the essences in the mod table.
//! The reforge items wait on in-game copies, bones and omens are T12's, and alloys,
//! Divine, Vaal, Chance and quality items add no mod a wish list can name.

use crate::item::{Item, Rarity, Source};
use crate::state::{self, item_state, AffixState, Block, StateError};
use crate::table::{EssenceKind, ModTable, Pool, Side};
use crate::wish::{Need, SlotList};
use std::collections::BTreeSet;

/// How much control a move gives over the wish list (ADR-0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Sure to add a missing wish-list mod at its minimum tier: an essence.
    Certain,
    /// Can add one, from a pool cut by a minimum modifier level.
    Narrowing,
    /// Can add one, or lock one the item has, from the full pool.
    Random,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moves {
    /// States that stop every move; when there is one, the lists below are empty.
    pub stopped_by: Vec<Block>,
    /// Legal moves that can add a missing wish-list mod (a Fracturing Orb: lock one the
    /// item has): certain first, then narrowing, then random; within a group, moves with a
    /// must-have hit first.
    pub helps: Vec<Move>,
    /// Legal moves that cannot add any missing wish-list mod, by crafting item name.
    pub no_help: Vec<String>,
    /// Crafting items that cannot be used on the item now.
    pub blocked: Vec<Blocked>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// The crafting item's name, as the game and the trade site show it.
    pub item: String,
    pub group: Group,
    pub hits: Vec<Hit>,
    /// Wish-list mods on the item that a random removal can take.
    pub at_risk: Vec<String>,
    /// The game text or patch note the rule comes from.
    pub source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub family: String,
    pub need: Need,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    pub item: String,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The item's rarity is not one the crafting item takes.
    Rarity,
    /// No room on a side the crafting item can add to.
    NoRoom,
    /// Nothing it may remove: no mods, or only fractured ones.
    NothingToRemove,
    /// The item has its crafted mod; an essence adds one and an item carries one.
    CraftedSlotUsed,
    /// The essence's mod family, or one of its groups, is on the item.
    HasModType,
    /// The item level is under the orb's minimum modifier level: no mod can roll.
    BelowFloor,
    /// A Fracturing Orb needs four fracturable mods.
    TooFewFracturable,
    /// A Fracturing Orb "cannot be used on Fractured items".
    Fractured,
}

#[derive(Clone, Copy)]
enum Act {
    Transmute,
    Augment,
    Regal,
    Alchemy,
    Exalt,
    Chaos,
    Annul,
    Fracture,
}

struct Orb {
    name: &'static str,
    act: Act,
    /// Minimum modifier level: only mods of at least this required level roll.
    floor: u32,
    source: &'static str,
}

const TRANSMUTE: &str = "game text (1.0): upgrades a Normal item to a Magic item with 1 modifier";
const AUGMENT: &str = "game text (1.0): augments a Magic item with a new random modifier";
const REGAL: &str = "game text (1.0): upgrades a Magic item to a Rare item, adding 1 modifier";
const EXALT: &str = "game text (1.0): augments a Rare item with a new random modifier";
const CHAOS: &str =
    "game text (1.0): removes a random modifier and augments a Rare item with a new random modifier";
const FLOOR_44: &str =
    "0.5.0 patch notes: Greater Orbs of Transmutation and Augmentation have a minimum modifier level of 44";
const FLOOR_OWN: &str = "0.3.0 patch notes: Greater and Perfect Orbs have their own minimum modifier levels \
                         (35, 50 or 70 on the 1.0 items, poe2db)";

const ORBS: [Orb; 18] = [
    Orb { name: "Orb of Transmutation", act: Act::Transmute, floor: 0, source: TRANSMUTE },
    Orb { name: "Greater Orb of Transmutation", act: Act::Transmute, floor: 44, source: FLOOR_44 },
    Orb { name: "Perfect Orb of Transmutation", act: Act::Transmute, floor: 70, source: FLOOR_OWN },
    Orb { name: "Orb of Augmentation", act: Act::Augment, floor: 0, source: AUGMENT },
    Orb { name: "Greater Orb of Augmentation", act: Act::Augment, floor: 44, source: FLOOR_44 },
    Orb { name: "Perfect Orb of Augmentation", act: Act::Augment, floor: 70, source: FLOOR_OWN },
    Orb { name: "Regal Orb", act: Act::Regal, floor: 0, source: REGAL },
    Orb { name: "Greater Regal Orb", act: Act::Regal, floor: 35, source: FLOOR_OWN },
    Orb { name: "Perfect Regal Orb", act: Act::Regal, floor: 50, source: FLOOR_OWN },
    Orb {
        name: "Orb of Alchemy",
        act: Act::Alchemy,
        floor: 0,
        source: "game text (1.0): upgrades a Normal or Magic item to a Rare item with 4 random modifiers; \
                 current modifiers are not retained",
    },
    Orb { name: "Exalted Orb", act: Act::Exalt, floor: 0, source: EXALT },
    Orb { name: "Greater Exalted Orb", act: Act::Exalt, floor: 35, source: FLOOR_OWN },
    Orb { name: "Perfect Exalted Orb", act: Act::Exalt, floor: 50, source: FLOOR_OWN },
    Orb { name: "Chaos Orb", act: Act::Chaos, floor: 0, source: CHAOS },
    Orb { name: "Greater Chaos Orb", act: Act::Chaos, floor: 35, source: FLOOR_OWN },
    Orb { name: "Perfect Chaos Orb", act: Act::Chaos, floor: 50, source: FLOOR_OWN },
    Orb {
        name: "Orb of Annulment",
        act: Act::Annul,
        floor: 0,
        source: "game text (1.0): removes a random modifier from a magic or rare item",
    },
    Orb {
        name: "Fracturing Orb",
        act: Act::Fracture,
        floor: 0,
        source: "1.0.0 patch notes: only on a Rare item with at least 4 Fracturable Modifiers; \
                 game text (1.0): cannot be used on Fractured items",
    },
];

const ESSENCE_MAGIC: &str = "0.3.0 patch notes: essences add a specific modifier; 0.5.0: crafted \
                             modifiers are guaranteed, one per item; game text (1.0): upgrades a Magic \
                             item to a Rare item";
const ESSENCE_RARE: &str = "0.3.0 patch notes: Perfect and corrupted essences remove a random modifier \
                            and augment a Rare item with a guaranteed modifier; 0.5.0: one crafted \
                            modifier per item";

/// The legal moves for an item against the wish list of its slot.
pub fn moves(table: &ModTable, item: &Item, list: &SlotList) -> Result<Moves, StateError> {
    let state = item_state(table, item)?;
    let mut out = Moves { stopped_by: state.blocks.clone(), helps: vec![], no_help: vec![], blocked: vec![] };
    if !out.stopped_by.is_empty() {
        return Ok(out);
    }
    let class = &table.classes[&item.class];
    let (_, base) = state::find_base(class, &item.base)?;
    let changes = [base.prefix_limit_change, base.suffix_limit_change];
    let at = Judge {
        table,
        item,
        list,
        pool: &class.pools[base.pool],
        affixes: &state.affixes,
        used: [state.prefixes.used, state.suffixes.used],
        open: [state.prefixes.open(), state.suffixes.open()],
        magic: changes.map(|c| state::affix_limit(Rarity::Magic, c)),
        rare: changes.map(|c| state::affix_limit(Rarity::Rare, c)),
        crafted_free: state.crafted.open() > 0,
        fracturable: state.fracturable,
    };

    let mut keep = |name: &str, judged: Result<Option<Move>, Why>| match judged {
        Ok(Some(m)) => out.helps.push(m),
        Ok(None) => out.no_help.push(name.to_string()),
        Err(why) => out.blocked.push(Blocked { item: name.to_string(), why }),
    };
    for orb in &ORBS {
        keep(orb.name, at.orb(orb));
    }
    for (name, essence) in &table.essences {
        if let Some(id) = essence.mods.get(&item.class) {
            keep(name, at.essence(name, essence.kind, id));
        }
    }
    let must = |m: &Move| m.hits.iter().any(|h| h.need == Need::Must);
    out.helps.sort_by_key(|m| (m.group, !must(m)));
    Ok(out)
}

/// The item as the rules read it. Arrays are indexed prefix, suffix.
struct Judge<'a> {
    table: &'a ModTable,
    item: &'a Item,
    list: &'a SlotList,
    pool: &'a Pool,
    affixes: &'a [AffixState],
    used: [u32; 2],
    open: [u32; 2],
    magic: [u32; 2],
    rare: [u32; 2],
    crafted_free: bool,
    fracturable: u32,
}

fn index(side: Side) -> usize {
    match side {
        Side::Prefix => 0,
        Side::Suffix => 1,
    }
}

impl Judge<'_> {
    /// `Ok(None)`: legal, but it cannot add any missing wish-list mod.
    fn orb(&self, orb: &Orb) -> Result<Option<Move>, Why> {
        let rarity = self.item.rarity;
        let needs = |ok: bool| if ok { Ok(()) } else { Err(Why::Rarity) };
        let removable = self.removable();
        let (sides, keeps_mods) = match orb.act {
            Act::Transmute => {
                needs(rarity == Rarity::Normal)?;
                (self.magic.map(|n| n > 0), true)
            }
            Act::Augment => {
                needs(rarity == Rarity::Magic)?;
                (self.open.map(|n| n > 0), true)
            }
            Act::Regal => {
                needs(rarity == Rarity::Magic)?;
                ([0, 1].map(|i| self.rare[i] > self.used[i]), true)
            }
            Act::Alchemy => {
                needs(matches!(rarity, Rarity::Normal | Rarity::Magic))?;
                (self.rare.map(|n| n > 0), false)
            }
            Act::Exalt => {
                needs(rarity == Rarity::Rare)?;
                (self.open.map(|n| n > 0), true)
            }
            Act::Chaos => {
                needs(rarity == Rarity::Rare)?;
                if removable.iter().all(|n| *n == 0) {
                    return Err(Why::NothingToRemove);
                }
                ([0, 1].map(|i| self.open[i] > 0 || removable[i] > 0), true)
            }
            Act::Annul => {
                needs(matches!(rarity, Rarity::Magic | Rarity::Rare))?;
                if removable.iter().all(|n| *n == 0) {
                    return Err(Why::NothingToRemove);
                }
                return Ok(None);
            }
            Act::Fracture => {
                needs(rarity == Rarity::Rare)?;
                if self.affixes.iter().any(|a| a.affix.source == Source::Fractured) {
                    return Err(Why::Fractured);
                }
                if self.fracturable < 4 {
                    return Err(Why::TooFewFracturable);
                }
                return Ok(self.lockable().map(|hits| Move {
                    item: orb.name.into(),
                    group: Group::Random,
                    hits,
                    at_risk: vec![],
                    source: orb.source,
                }));
            }
        };
        if orb.floor > self.item.item_level {
            return Err(Why::BelowFloor);
        }
        if !sides.iter().any(|s| *s) {
            return Err(Why::NoRoom);
        }
        let hits = self.can_add(sides, orb.floor, keeps_mods);
        if hits.is_empty() {
            return Ok(None);
        }
        let at_risk = match orb.act {
            Act::Chaos => self.at_risk(),
            Act::Alchemy => self.wish_families_on_item(|_| true),
            _ => vec![],
        };
        let group = if orb.floor > 0 { Group::Narrowing } else { Group::Random };
        Ok(Some(Move { item: orb.name.into(), group, hits, at_risk, source: orb.source }))
    }

    fn essence(&self, name: &str, kind: EssenceKind, id: &str) -> Result<Option<Move>, Why> {
        let removes = matches!(kind, EssenceKind::Perfect | EssenceKind::Corrupted);
        let rarity = if removes { Rarity::Rare } else { Rarity::Magic };
        if self.item.rarity != rarity {
            return Err(Why::Rarity);
        }
        if !self.crafted_free {
            return Err(Why::CraftedSlotUsed);
        }
        // The converter keeps every mod an essence names; a hand-made table might not.
        let Some(m) = self.table.mods.get(id) else { return Ok(None) };
        let taken = self.taken_groups();
        if self.present().contains(m.family.as_str()) || m.groups.iter().any(|g| taken.contains(g.as_str())) {
            return Err(Why::HasModType);
        }
        let removable = self.removable();
        if removes && removable.iter().all(|n| *n == 0) {
            return Err(Why::NothingToRemove);
        }
        // A display-only mod (no side) names no slot to check.
        if let Some(side) = m.side {
            let i = index(side);
            let room =
                if removes { self.open[i] > 0 || removable[i] > 0 } else { self.rare[i] > self.used[i] };
            if !room {
                return Err(Why::NoRoom);
            }
        }
        let tier = m.side.and_then(|side| {
            let families = if side == Side::Prefix { &self.pool.prefix } else { &self.pool.suffix };
            families.get(&m.family)?.iter().position(|x| x == id).map(|i| i as u32 + 1)
        });
        let hits: Vec<Hit> = self
            .list
            .entries
            .iter()
            .filter(|e| e.family == m.family && e.min_tier.is_none_or(|min| tier.is_some_and(|t| t <= min)))
            .map(|e| Hit { family: e.family.clone(), need: e.need })
            .collect();
        if hits.is_empty() {
            return Ok(None);
        }
        let at_risk = if removes { self.at_risk() } else { vec![] };
        let source = if removes { ESSENCE_RARE } else { ESSENCE_MAGIC };
        Ok(Some(Move { item: name.into(), group: Group::Certain, hits, at_risk, source }))
    }

    /// Missing wish-list families on an allowed side with a tier at or above the entry's
    /// minimum whose required level is within [floor, item level]. When the item keeps its
    /// mods, a family sharing a group with one of them cannot roll.
    fn can_add(&self, sides: [bool; 2], floor: u32, keeps_mods: bool) -> Vec<Hit> {
        let present = self.present();
        let taken = self.taken_groups();
        self.list
            .entries
            .iter()
            .filter(|e| !present.contains(e.family.as_str()))
            .filter(|e| {
                let found = [&self.pool.prefix, &self.pool.suffix]
                    .into_iter()
                    .enumerate()
                    .find_map(|(i, families)| Some((i, families.get(&e.family)?)));
                let Some((i, ids)) = found else { return false };
                let clashes = || {
                    let groups = ids.first().and_then(|id| self.table.mods.get(id)).map(|m| &m.groups);
                    groups.is_some_and(|gs| gs.iter().any(|g| taken.contains(g.as_str())))
                };
                sides[i]
                    && !(keeps_mods && clashes())
                    && ids.iter().enumerate().any(|(t, id)| {
                        let tier = t as u32 + 1;
                        let level = self.table.mods.get(id).map_or(u32::MAX, |m| m.required_level);
                        let rolls = (floor..=self.item.item_level).contains(&level);
                        e.min_tier.is_none_or(|min| tier <= min) && rolls
                    })
            })
            .map(|e| Hit { family: e.family.clone(), need: e.need })
            .collect()
    }

    /// For a Fracturing Orb: the wish-list mods on the item, at their minimum tier, that it
    /// may lock (regular or crafted). `None` when there are none.
    fn lockable(&self) -> Option<Vec<Hit>> {
        let hits: Vec<Hit> = self
            .list
            .entries
            .iter()
            .filter(|e| {
                self.affixes.iter().any(|a| {
                    matches!(a.affix.source, Source::Regular | Source::Crafted)
                        && matches!(a.matches.as_slice(), [one] if one.family == e.family)
                        && e.min_tier.is_none_or(|min| a.affix.tier.is_some_and(|t| t <= min))
                })
            })
            .map(|e| Hit { family: e.family.clone(), need: e.need })
            .collect();
        (!hits.is_empty()).then_some(hits)
    }

    /// Mods a random removal may take, per side: all but fractured ones.
    fn removable(&self) -> [u32; 2] {
        let mut n = [0, 0];
        for a in self.affixes.iter().filter(|a| a.affix.source != Source::Fractured) {
            n[index(a.affix.side)] += 1;
        }
        n
    }

    fn at_risk(&self) -> Vec<String> {
        self.wish_families_on_item(|a| a.affix.source != Source::Fractured)
    }

    /// Wish-list families any matching affix may be, in list order.
    fn wish_families_on_item(&self, which: impl Fn(&AffixState) -> bool) -> Vec<String> {
        let on: BTreeSet<&str> = self
            .affixes
            .iter()
            .filter(|a| which(a))
            .flat_map(|a| a.matches.iter().map(|f| f.family.as_str()))
            .collect();
        let wished = self.list.entries.iter().filter(|e| on.contains(e.family.as_str()));
        wished.map(|e| e.family.clone()).collect()
    }

    /// Every family an affix may be: all candidates count, so none is guessed missing.
    fn present(&self) -> BTreeSet<&str> {
        self.affixes.iter().flat_map(|a| a.matches.iter().map(|f| f.family.as_str())).collect()
    }

    fn taken_groups(&self) -> BTreeSet<&str> {
        self.affixes
            .iter()
            .flat_map(|a| &a.matches)
            .filter_map(|f| self.table.mods.get(&f.mod_id))
            .flat_map(|m| m.groups.iter().map(String::as_str))
            .collect()
    }
}
