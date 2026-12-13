//! Base verdict (plan 0005 T6, ADR-0008): Craft, Maybe or Skip for an item against its
//! slot's wish list and the pieces worn in the slot, with the reasons. Rules, not odds. The
//! must-haves decide the level; nice-to-haves count only against the worn piece.
//!
//! - **Skip:** a state that stops crafting; a must-have the base or the item level cannot
//!   give; a side that can never hold the must-haves; or no way to beat the worn piece.
//! - **Maybe:** a must-have needs a mod removed first; the item is unidentified; or the
//!   list has no must-haves.
//! - **Craft:** every must-have is on the item at its minimum or fits in open room.

use crate::item::{Item, Rarity, Source};
use crate::state::{self, item_state, AffixState, Block, ItemState, StateError};
use crate::table::{ModTable, Pool, Side};
use crate::wish::{Entry, Need, SlotList};
use std::cmp::Reverse;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Craft,
    Maybe,
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The worst level among the reasons.
    pub level: Level,
    /// Never empty; worst level first.
    pub reasons: Vec<Reason>,
    /// Facts that do not change the level.
    pub notes: Vec<Note>,
    /// One per wish-list entry, in list order: the comparison with the worn pieces.
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Skip: a state that stops every crafting move (T5): corrupted, mirrored, sanctified
    /// or unique. The other reasons are not judged.
    Stopped(Block),
    /// Skip: a must-have the base never rolls.
    NotOnBase(String),
    /// Skip: the must-have's minimum tier, or its lowest tier when it has no minimum,
    /// needs this item level.
    ItemLevel { family: String, needs: u32 },
    /// Skip: a must-have fractured under its minimum, which no move removes.
    FracturedUnder(String),
    /// Skip: the side can never hold its must-haves: the rare limit less the fractured
    /// mods that are no must-have.
    NoRoom { side: Side, wanted: u32, holds: u32 },
    /// Skip: every worn piece has each wish-list mod at a tier as good as the best this
    /// item can reach (room not counted, so an item that could beat it is never skipped).
    WornBetter,
    /// Maybe: the mods are hidden until it is identified.
    Unidentified,
    /// Maybe: the list has no must-haves to judge by; a seeded list has none.
    NoMustHaves,
    /// Maybe: a must-have on the item under its minimum, to be removed and rolled again.
    UnderMinimum(String),
    /// Maybe: a missing must-have shares a mod group with a mod on the item.
    GroupClash(String),
    /// Maybe: more must-haves missing on the side than it has open after the item turns
    /// rare.
    Crowded { side: Side, missing: u32, open: u32 },
    /// Craft: every must-have is on the item at its minimum, or missing with room to add.
    Fits { on_item: u32, to_add: u32 },
}

impl Reason {
    pub fn level(&self) -> Level {
        match self {
            Reason::Stopped(_)
            | Reason::NotOnBase(_)
            | Reason::ItemLevel { .. }
            | Reason::FracturedUnder(_)
            | Reason::NoRoom { .. }
            | Reason::WornBetter => Level::Skip,
            Reason::Unidentified
            | Reason::NoMustHaves
            | Reason::UnderMinimum(_)
            | Reason::GroupClash(_)
            | Reason::Crowded { .. } => Level::Maybe,
            Reason::Fits { .. } => Level::Craft,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Headers the table does not know (data out of date, or an Abyssal-lord mod): each
    /// takes its slot and counts as no wish-list mod (operator, 2026-12-12).
    UnknownMods(u32),
    /// Headers two families share at that tier: counted as either.
    AmbiguousMods(u32),
    /// A worn copy that could not be read, by its index in [`SlotList::worn`].
    WornUnread(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub family: String,
    pub need: Need,
    pub min_tier: Option<u32>,
    /// The family's tier on the item; `None` when it is not on it.
    pub on_item: Option<u32>,
    /// The best tier this item level reaches on this base; `None` when none does or the
    /// base never rolls the family.
    pub reach: Option<u32>,
    /// The family's tier on each worn piece, in [`SlotList::worn`] order; `None` when it
    /// is not on it or the piece could not be read.
    pub worn: Vec<Option<u32>>,
}

/// The verdict for an item against its slot's list. `read` turns a worn copy into an item:
/// the engine has no parser, so the caller supplies its own.
pub fn verdict(
    table: &ModTable,
    item: &Item,
    list: &SlotList,
    read: impl Fn(&str) -> Option<Item>,
) -> Result<Verdict, StateError> {
    let state = item_state(table, item)?;
    let class = &table.classes[&item.class];
    let (_, base) = state::find_base(class, &item.base)?;

    let mut notes = Vec::new();
    let unknown = state.affixes.iter().filter(|a| a.matches.is_empty()).count() as u32;
    let ambiguous = state.affixes.iter().filter(|a| a.matches.len() > 1).count() as u32;
    if unknown > 0 {
        notes.push(Note::UnknownMods(unknown));
    }
    if ambiguous > 0 {
        notes.push(Note::AmbiguousMods(ambiguous));
    }
    let worn: Vec<Option<ItemState>> =
        list.worn.iter().map(|copy| read(copy).and_then(|w| item_state(table, &w).ok())).collect();
    notes.extend(worn.iter().enumerate().filter(|(_, w)| w.is_none()).map(|(i, _)| Note::WornUnread(i)));

    let rows = list
        .entries
        .iter()
        .map(|e| Row {
            family: e.family.clone(),
            need: e.need,
            min_tier: e.min_tier,
            on_item: tier_of(&state.affixes, &e.family, |_| true),
            reach: state.reach.get(&e.family).and_then(|r| r.best),
            worn: worn
                .iter()
                .map(|w| w.as_ref().and_then(|w| tier_of(&w.affixes, &e.family, |_| true)))
                .collect(),
        })
        .collect();

    let stops: Vec<Reason> =
        state.blocks.iter().filter(|b| **b != Block::Unidentified).map(|b| Reason::Stopped(*b)).collect();
    let mut reasons = if stops.is_empty() {
        let judge = Judge {
            table,
            item,
            state: &state,
            pool: &class.pools[base.pool],
            limits: [base.prefix_limit_change, base.suffix_limit_change]
                .map(|c| state::affix_limit(Rarity::Rare, c)),
        };
        judge.reasons(list, &worn.iter().flatten().collect::<Vec<_>>())
    } else {
        stops
    };
    reasons.sort_by_key(|r| Reverse(r.level()));
    let level = reasons.iter().map(Reason::level).max().unwrap_or(Level::Craft);
    Ok(Verdict { level, reasons, notes, rows })
}

struct Judge<'a> {
    table: &'a ModTable,
    item: &'a Item,
    state: &'a ItemState,
    pool: &'a Pool,
    /// The rare limits, prefix and suffix: what each side holds once the item is rare.
    limits: [u32; 2],
}

impl Judge<'_> {
    fn reasons(&self, list: &SlotList, worn: &[&ItemState]) -> Vec<Reason> {
        let musts: Vec<&Entry> = list.entries.iter().filter(|e| e.need == Need::Must).collect();
        let mut out = Vec::new();
        let (mut wanted, mut missing, mut on_item) = ([0u32; 2], [0u32; 2], 0);
        let taken = self.taken_groups();
        for e in &musts {
            let meets = |t: u32| e.min_tier.is_none_or(|min| t <= min);
            let on = tier_of(&self.state.affixes, &e.family, |_| true);
            let found = self.family(&e.family);
            if let Some((i, _)) = found {
                wanted[i] += 1;
            }
            if on.is_some_and(meets) {
                on_item += 1;
                continue;
            }
            let Some((i, ids)) = found else {
                out.push(Reason::NotOnBase(e.family.clone()));
                continue;
            };
            if tier_of(&self.state.affixes, &e.family, |a| a.affix.source == Source::Fractured).is_some() {
                out.push(Reason::FracturedUnder(e.family.clone()));
                continue;
            }
            let target = e.min_tier.map_or(ids.len(), |min| (min as usize).clamp(1, ids.len()));
            let needs = self.table.mods.get(&ids[target - 1]).map_or(0, |m| m.required_level);
            if needs > self.item.item_level {
                out.push(Reason::ItemLevel { family: e.family.clone(), needs });
            } else if on.is_some() {
                out.push(Reason::UnderMinimum(e.family.clone()));
            } else {
                missing[i] += 1;
                let groups = ids.first().and_then(|id| self.table.mods.get(id)).map(|m| &m.groups);
                if groups.is_some_and(|gs| gs.iter().any(|g| taken.contains(g.as_str()))) {
                    out.push(Reason::GroupClash(e.family.clone()));
                }
            }
        }

        let must_families: BTreeSet<&str> = musts.iter().map(|e| e.family.as_str()).collect();
        let used = [self.state.prefixes.used, self.state.suffixes.used];
        for (i, side) in [Side::Prefix, Side::Suffix].into_iter().enumerate() {
            let fixed = self
                .state
                .affixes
                .iter()
                .filter(|a| a.affix.side == side && a.affix.source == Source::Fractured)
                .filter(|a| !a.matches.iter().any(|f| must_families.contains(f.family.as_str())))
                .count() as u32;
            let holds = self.limits[i].saturating_sub(fixed);
            let open = self.limits[i].saturating_sub(used[i]);
            if wanted[i] > holds {
                out.push(Reason::NoRoom { side, wanted: wanted[i], holds });
            } else if missing[i] > open {
                out.push(Reason::Crowded { side, missing: missing[i], open });
            }
        }

        if !list.entries.is_empty() && !worn.is_empty() && worn.iter().all(|w| self.worn_as_good(w, list)) {
            out.push(Reason::WornBetter);
        }
        if self.state.blocks.contains(&Block::Unidentified) {
            out.push(Reason::Unidentified);
        }
        if musts.is_empty() {
            out.push(Reason::NoMustHaves);
        }
        if out.is_empty() {
            out.push(Reason::Fits { on_item, to_add: missing.iter().sum() });
        }
        out
    }

    /// Whether the worn piece has every wish-list family at a tier as good as the best
    /// this item can reach: a fractured mod's own tier, else the item level's best.
    fn worn_as_good(&self, worn: &ItemState, list: &SlotList) -> bool {
        list.entries.iter().all(|e| {
            let fractured = tier_of(&self.state.affixes, &e.family, |a| a.affix.source == Source::Fractured);
            let best = fractured.or_else(|| self.state.reach.get(&e.family).and_then(|r| r.best));
            match (tier_of(&worn.affixes, &e.family, |_| true), best) {
                (_, None) => true,
                (Some(w), Some(b)) => w <= b,
                (None, Some(_)) => false,
            }
        })
    }

    /// The family's side (0 prefix, 1 suffix) and mod ids on this base.
    fn family(&self, family: &str) -> Option<(usize, &Vec<String>)> {
        let mut sides = [&self.pool.prefix, &self.pool.suffix].into_iter().enumerate();
        sides.find_map(|(i, f)| Some((i, f.get(family)?)))
    }

    fn taken_groups(&self) -> BTreeSet<&str> {
        self.state
            .affixes
            .iter()
            .flat_map(|a| &a.matches)
            .filter_map(|f| self.table.mods.get(&f.mod_id))
            .flat_map(|m| m.groups.iter().map(String::as_str))
            .collect()
    }
}

/// The family's best tier among the affixes `which` keeps; every candidate of a shared
/// name counts. `None` when no such affix is the family.
fn tier_of(affixes: &[AffixState], family: &str, which: impl Fn(&AffixState) -> bool) -> Option<u32> {
    affixes
        .iter()
        .filter(|a| which(a) && a.matches.iter().any(|f| f.family == family))
        .filter_map(|a| a.affix.tier)
        .min()
}
