//! The Craft tool (plan 0005 T3, T6, T7): a copied item mapped to the item engine's own
//! item type, judged against its slot's wish list with the moves it allows, and the wish
//! lists the player edits. Every text the tool shows is built here, so the event's shape
//! and wording are tested in one place.

use crate::trade::{display_name, parse_item, ParsedItem};
use item_engine::moves::{moves, Group, Moves, Why};
use item_engine::state::Block;
use item_engine::verdict::{verdict, Level, Note, Reason, Verdict};
use item_engine::wish::{self, Need, Profile, Slot, SlotList, WishLists};
use item_engine::{item_state, Item, ModTable, Rarity, Side, StateError};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// The engine's view of a parsed copy; `None` for anything but a normal, magic, rare or
/// unique item with an item level (currency, gems and the like).
pub fn engine_item(p: &ParsedItem) -> Option<Item> {
    let rarity = match p.rarity.as_str() {
        "Normal" => Rarity::Normal,
        "Magic" => Rarity::Magic,
        "Rare" => Rarity::Rare,
        "Unique" => Rarity::Unique,
        _ => return None,
    };
    Some(Item {
        class: p.item_class.clone(),
        // The base line of a rare or unique; the name line otherwise (parse.rs).
        base: p.base_type.clone(),
        rarity,
        item_level: p.ilvl?,
        affixes: p.affixes.clone(),
        corrupted: p.props.corrupted,
        mirrored: p.props.mirrored,
        unidentified: p.props.unidentified,
        sanctified: p.props.sanctified,
    })
}

// --- The craft result: event `craft-check-result`, camelCase like ADR-0004's ----------

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CraftStatus {
    /// Nothing checked yet.
    Empty,
    Ok,
    NoItem,
    /// Not a weapon, armour piece or jewellery: currency, gems, jewels, flasks, waystones.
    NotGear,
    NeedsAdvancedCopy,
    /// The class or base is not in the mod data.
    UnknownItem,
    NoModData,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftResult {
    pub status: CraftStatus,
    /// What to do, for every status but `ok`.
    pub message: Option<String>,
    /// The outcome of the last edit when it needs saying: a change refused, or mods
    /// that seeding left out.
    pub notice: Option<String>,
    /// The display name, `"Name (Base Type)"` for a rare, as the price check sends it.
    pub item: String,
    pub rarity: String,
    pub slot: Option<Slot>,
    /// "Off hand"; empty without a slot.
    pub slot_name: String,
    pub verdict: Option<VerdictView>,
    pub moves: Option<MovesView>,
    /// The item's total DPS as copied (quality included, not scaled to 20 as the trade
    /// filter is); `None` for anything but a weapon. Shown, never judged.
    pub dps: Option<f64>,
    /// The slot's stored worn pieces, in list order.
    pub worn: Vec<WornView>,
    /// How many worn pieces the slot keeps: 2 for rings.
    pub worn_max: usize,
    /// Whether this copy is one of the slot's worn pieces.
    pub is_worn: bool,
    pub profiles: Vec<String>,
    pub profile: String,
    /// The wish-list file cannot be read: editing is off and nothing saves over it.
    pub list_error: Option<String>,
    /// The mod data's game version; `None` before the first download.
    pub game_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerdictView {
    /// `craft`, `maybe` or `skip`.
    pub level: &'static str,
    pub reasons: Vec<ReasonView>,
    pub notes: Vec<String>,
    /// The slot's wish list, one row per entry, with the tiers to compare.
    pub rows: Vec<RowView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasonView {
    pub level: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowView {
    pub family: String,
    pub label: String,
    pub need: Need,
    pub min_tier: Option<u32>,
    /// Tiers the family has on this base, for the minimum-tier picker; 0 when it never
    /// rolls here.
    pub tiers: u32,
    pub on_item: Option<u32>,
    pub reach: Option<u32>,
    pub worn: Vec<Option<u32>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovesView {
    /// Moves that help, by group: certain, narrowing, random (empty groups left out).
    pub groups: Vec<GroupView>,
    pub no_help: Vec<String>,
    pub blocked: Vec<BlockedView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupView {
    /// `certain`, `narrowing` or `random`.
    pub group: &'static str,
    pub moves: Vec<MoveView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveView {
    pub item: String,
    /// What it does with the hits: `adds` (certain), `can add`, or `can lock` (fracturing).
    pub verb: &'static str,
    pub hits: Vec<HitView>,
    /// Labels of wish-list mods on the item a random removal can take.
    pub at_risk: Vec<String>,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HitView {
    pub label: String,
    pub must: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedView {
    pub item: String,
    pub why: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WornView {
    pub name: String,
    pub dps: Option<f64>,
}

/// A mod family found by the wish-list search.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FamilyView {
    pub family: String,
    pub label: String,
    /// `prefix` or `suffix`.
    pub side: &'static str,
    pub tiers: u32,
}

/// A wish-list entry as the overlay sends it back after an edit.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryIn {
    pub family: String,
    pub need: Need,
    pub min_tier: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileAction {
    Select,
    New,
    /// Renames the active profile.
    Rename,
}

const EMPTY: &str = "Nothing checked yet. Hover an item in the game and press Ctrl+Alt+E.";
const NO_ITEM: &str = "No PoE2 item under the cursor: hover an item, then press Ctrl+Alt+E.";
const NOT_GEAR: &str = "The Craft tool judges weapons, armour, belts, amulets and rings.";
const NO_DATA: &str = "No mod data yet. It downloads at startup; Refresh now tries again.";
const NO_DIR: &str = "No app data folder: wish lists can't be saved.";

impl CraftResult {
    fn with(mut self, status: CraftStatus, message: impl Into<String>) -> Self {
        self.status = status;
        self.message = Some(message.into());
        self
    }
}

/// The result for a copy (`None`: nothing checked yet) against the active profile.
fn result(
    table: Option<&ModTable>,
    lists: &Result<WishLists, String>,
    copy: Option<&str>,
    notice: Option<String>,
) -> CraftResult {
    let (profiles, profile, list_error) = match lists {
        Ok(l) => (l.profiles.keys().cloned().collect(), l.active.clone(), None),
        Err(e) => (Vec::new(), String::new(), Some(e.clone())),
    };
    let r = CraftResult {
        status: CraftStatus::Empty,
        message: Some(EMPTY.into()),
        notice,
        item: String::new(),
        rarity: String::new(),
        slot: None,
        slot_name: String::new(),
        verdict: None,
        moves: None,
        dps: None,
        worn: Vec::new(),
        worn_max: 0,
        is_worn: false,
        profiles,
        profile,
        list_error,
        game_version: table.map(|t| t.game_version.clone()),
    };
    let Some(copy) = copy else { return r };
    let Some(p) = parse_item(copy) else { return r.with(CraftStatus::NoItem, NO_ITEM) };
    let mut r = CraftResult { item: display_name(&p), rarity: p.rarity.clone(), ..r };
    let (Some(item), Some(slot)) = (engine_item(&p), Slot::for_class(&p.item_class)) else {
        return r.with(CraftStatus::NotGear, NOT_GEAR);
    };
    let list = lists
        .as_ref()
        .ok()
        .and_then(|l| l.profiles.get(&l.active)?.slots.get(&slot).cloned())
        .unwrap_or_default();
    r.slot = Some(slot);
    r.slot_name = slot_name(slot).into();
    r.worn_max = slot.worn_max();
    r.is_worn = list.worn.iter().any(|w| w == copy);
    r.worn = list
        .worn
        .iter()
        .map(|w| {
            let worn = parse_item(w);
            WornView {
                name: worn.as_ref().map_or_else(|| "Unreadable copy".into(), display_name),
                dps: worn.and_then(|w| w.props.dps()),
            }
        })
        .collect();
    let Some(table) = table else { return r.with(CraftStatus::NoModData, NO_DATA) };
    let read = |copy: &str| parse_item(copy).as_ref().and_then(engine_item);
    let judged = verdict(table, &item, &list, read).and_then(|v| Ok((v, moves(table, &item, &list)?)));
    let (v, m) = match judged {
        Ok(both) => both,
        Err(e) => {
            let (status, text) = state_error(table, e);
            return r.with(status, text);
        }
    };
    r.status = CraftStatus::Ok;
    r.message = None;
    r.dps = p.props.dps();
    r.verdict = Some(verdict_view(table, &item, slot, &list, &v));
    r.moves = Some(moves_view(table, &m));
    r
}

fn state_error(table: &ModTable, e: StateError) -> (CraftStatus, String) {
    let unknown = |what: String| {
        let version = &table.game_version;
        let text = format!(
            "{what} not in the mod data for game version {version}. Refresh it, or wait for the data to catch \
             up after a patch."
        );
        (CraftStatus::UnknownItem, text)
    };
    match e {
        StateError::NeedsAdvancedCopy => (
            CraftStatus::NeedsAdvancedCopy,
            "This copy has no mod tiers. Press Ctrl+Alt+E over the item: it copies with Ctrl+Alt+C.".into(),
        ),
        StateError::UnknownClass(c) => unknown(format!("{c} are")),
        StateError::UnknownBase(b) | StateError::AmbiguousBase(b) => unknown(format!("{b} is")),
    }
}

fn verdict_view(table: &ModTable, item: &Item, slot: Slot, list: &SlotList, v: &Verdict) -> VerdictView {
    let reach = item_state(table, item).map(|s| s.reach).unwrap_or_default();
    VerdictView {
        level: level_name(v.level),
        reasons: v
            .reasons
            .iter()
            .map(|r| ReasonView { level: level_name(r.level()), text: reason_text(table, item, slot, list, r) })
            .collect(),
        notes: v.notes.iter().map(note_text).collect(),
        rows: v
            .rows
            .iter()
            .map(|r| RowView {
                family: r.family.clone(),
                label: wish::family_label(table, &r.family),
                need: r.need,
                min_tier: r.min_tier,
                tiers: reach.get(&r.family).map_or(0, |x| x.tiers),
                on_item: r.on_item,
                reach: r.reach,
                worn: r.worn.clone(),
            })
            .collect(),
    }
}

fn moves_view(table: &ModTable, m: &Moves) -> MovesView {
    let mut groups: Vec<GroupView> = Vec::new();
    for mv in &m.helps {
        let group = match mv.group {
            Group::Certain => "certain",
            Group::Narrowing => "narrowing",
            Group::Random => "random",
        };
        let verb = match mv.group {
            Group::Certain => "adds",
            // The one move whose hits are mods it keeps (T5).
            _ if mv.item == "Fracturing Orb" => "can lock",
            _ => "can add",
        };
        let view = MoveView {
            item: mv.item.clone(),
            verb,
            hits: mv
                .hits
                .iter()
                .map(|h| HitView { label: wish::family_label(table, &h.family), must: h.need == Need::Must })
                .collect(),
            at_risk: mv.at_risk.iter().map(|f| wish::family_label(table, f)).collect(),
            source: mv.source,
        };
        // `helps` comes sorted by group.
        match groups.last_mut() {
            Some(g) if g.group == group => g.moves.push(view),
            _ => groups.push(GroupView { group, moves: vec![view] }),
        }
    }
    MovesView {
        groups,
        no_help: m.no_help.clone(),
        blocked: m.blocked.iter().map(|b| BlockedView { item: b.item.clone(), why: why_text(b.why) }).collect(),
    }
}

fn slot_name(slot: Slot) -> &'static str {
    match slot {
        Slot::Helmet => "Helmet",
        Slot::Body => "Body armour",
        Slot::Gloves => "Gloves",
        Slot::Boots => "Boots",
        Slot::Belt => "Belt",
        Slot::Amulet => "Amulet",
        Slot::Ring => "Ring",
        Slot::MainHand => "Main hand",
        Slot::OffHand => "Off hand",
    }
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Craft => "craft",
        Level::Maybe => "maybe",
        Level::Skip => "skip",
    }
}

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn side_words(side: Side) -> (&'static str, &'static str) {
    match side {
        Side::Prefix => ("prefix", "prefixes"),
        Side::Suffix => ("suffix", "suffixes"),
    }
}

fn reason_text(table: &ModTable, item: &Item, slot: Slot, list: &SlotList, r: &Reason) -> String {
    let label = |f: &str| wish::family_label(table, f);
    let min = |f: &str| list.entries.iter().find(|e| e.family == f).and_then(|e| e.min_tier).unwrap_or(1);
    let must = |side: Side, n: u32| {
        let (one, many) = side_words(side);
        plural(n, &format!("must-have {one}"), &format!("must-have {many}"))
    };
    match r {
        Reason::Stopped(Block::Corrupted) => "Corrupted: no crafting item works on it.".into(),
        Reason::Stopped(Block::Mirrored) => "Mirrored: it can't be changed.".into(),
        Reason::Stopped(Block::Sanctified) => "Sanctified: no crafting item works on it.".into(),
        Reason::Stopped(Block::Unique) => "Unique: its mods can't be crafted.".into(),
        Reason::Stopped(Block::Unidentified) | Reason::Unidentified => {
            "Unidentified: identify it to see its mods.".into()
        }
        Reason::NotOnBase(f) => format!("{} never rolls on this base.", label(f)),
        Reason::ItemLevel { family, needs } => {
            let at = match list.entries.iter().find(|e| &e.family == family).and_then(|e| e.min_tier) {
                Some(t) => format!("at T{t}"),
                None => "at any tier".into(),
            };
            format!("{} {at} needs item level {needs}; this is {}.", label(family), item.item_level)
        }
        Reason::FracturedUnder(f) => {
            format!("{} is fractured under T{}: it can't be removed.", label(f), min(f))
        }
        Reason::NoRoom { side, wanted, holds } => {
            format!("{} on the list, but this item can only ever hold {holds}.", must(*side, *wanted))
        }
        Reason::WornBetter if list.worn.len() > 1 => {
            "Both worn rings are as good in every wish-list mod as this can reach.".into()
        }
        Reason::WornBetter => "The worn piece is as good in every wish-list mod as this can reach.".into(),
        Reason::NoMustHaves => {
            format!("The {} list has no must-haves: mark the mods you need.", slot_name(slot).to_lowercase())
        }
        Reason::UnderMinimum(f) => {
            format!("{} is under T{}: it must be removed and rolled again.", label(f), min(f))
        }
        Reason::GroupClash(f) => {
            format!("{} can't roll beside a mod on the item: that mod must go first.", label(f))
        }
        Reason::Crowded { side, missing, open } => {
            let (one, _) = side_words(*side);
            let room = if *open == 0 { format!("no {one} open") } else { format!("only {open} open") };
            format!("{} missing and {room}: a mod must go first.", must(*side, *missing))
        }
        Reason::Fits { to_add: 0, .. } => "Every must-have is on it.".into(),
        Reason::Fits { on_item: 0, to_add: 1 } => "Room for the must-have.".into(),
        Reason::Fits { on_item: 0, to_add } => format!("Room for all {to_add} must-haves."),
        Reason::Fits { on_item, to_add } => {
            format!("{} on it, room for the other {to_add}.", plural(*on_item, "must-have", "must-haves"))
        }
    }
}

fn note_text(n: &Note) -> String {
    match n {
        Note::UnknownMods(k) => format!(
            "{} not in the mod data (out of date, or an Abyssal-lord mod): counted as no wish-list mod.",
            plural(*k, "mod", "mods")
        ),
        Note::AmbiguousMods(k) => {
            format!("{} two mod types share: counted as either.", plural(*k, "mod name", "mod names"))
        }
        Note::WornUnread(i) => {
            format!("Worn piece {} can't be read: copy it again with Ctrl+Alt+E and set it as worn.", i + 1)
        }
    }
}

fn why_text(why: Why) -> &'static str {
    match why {
        Why::Rarity => "wrong rarity",
        Why::NoRoom => "no open slot",
        Why::NothingToRemove => "nothing it can remove",
        Why::CraftedSlotUsed => "crafted mod already on it",
        Why::HasModType => "has that mod type",
        Why::BelowFloor => "item level under its minimum modifier level",
        Why::TooFewFracturable => "fewer than 4 fracturable mods",
        Why::Fractured => "already fractured",
    }
}

// --- State: the wish lists and the last copy (Tauri state) ---------------------------

/// The wish lists, saved as `wish-lists.json` in the app data folder (plan 0005 T4), and
/// the last copy checked, which every list edit judges again.
pub struct CraftState {
    dir: Option<PathBuf>,
    inner: Mutex<Inner>,
}

struct Inner {
    /// `Err`: the file can't be read, so nothing saves over it.
    lists: Result<WishLists, String>,
    last: Option<String>,
}

/// The slot an edit applies to and the copy it was taken from.
type Target<'a> = Option<(Slot, &'a str)>;

impl CraftState {
    pub fn load(dir: Option<PathBuf>) -> Self {
        let lists = match &dir {
            Some(d) => wish::load(d).map(Option::unwrap_or_default).map_err(|e| {
                format!("{} can't be read ({e}). Fix or move it to edit wish lists.", wish::FILE_NAME)
            }),
            None => Err(NO_DIR.into()),
        };
        CraftState { dir, inner: Mutex::new(Inner { lists, last: None }) }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Judge a fresh copy and keep it for the edits that follow.
    pub fn check(&self, table: Option<&ModTable>, copy: String) -> CraftResult {
        let mut inner = self.lock();
        inner.last = Some(copy);
        result(table, &inner.lists, inner.last.as_deref(), None)
    }

    /// A key press that found no item. The last copy stays for edits.
    pub fn nothing(&self, table: Option<&ModTable>) -> CraftResult {
        result(table, &self.lock().lists, None, None).with(CraftStatus::NoItem, NO_ITEM)
    }

    /// The last copy judged again, as the tool shows it when opened from the rail.
    pub fn current(&self, table: Option<&ModTable>) -> CraftResult {
        let inner = self.lock();
        result(table, &inner.lists, inner.last.as_deref(), None)
    }

    /// The last copy parsed, for pricing a Skip.
    pub fn last_item(&self) -> Option<ParsedItem> {
        self.lock().last.as_deref().and_then(parse_item)
    }

    /// Replace the entries of the last copy's slot.
    pub fn set_entries(&self, table: Option<&ModTable>, entries: Vec<EntryIn>) -> CraftResult {
        self.edit(table, |lists, target| {
            let (slot, _) = target.ok_or(CHECK_FIRST)?;
            active_profile(lists).slots.entry(slot).or_default().entries = entries
                .into_iter()
                .map(|e| wish::Entry { family: e.family, need: e.need, min_tier: e.min_tier })
                .collect();
            Ok(None)
        })
    }

    /// Store the last copy as the slot's worn piece and seed the list from it. A ring
    /// takes a free place, or replaces the one at `replace`; other slots keep one piece.
    pub fn set_worn(&self, table: Option<&ModTable>, replace: Option<usize>) -> CraftResult {
        self.edit(table, |lists, target| {
            let (slot, copy) = target.ok_or(CHECK_FIRST)?;
            let table = table.ok_or("No mod data yet: the list can't be seeded.")?;
            let item = parse_item(copy).as_ref().and_then(engine_item).ok_or(CHECK_FIRST)?;
            let state = item_state(table, &item).map_err(|e| state_error(table, e).1)?;
            let list = active_profile(lists).slots.entry(slot).or_default();
            if list.worn.iter().any(|w| w == copy) {
                return Err("It is already set as worn.".into());
            }
            match (replace, slot.worn_max()) {
                (_, 1) => list.worn = vec![copy.to_string()],
                (Some(i), _) if i < list.worn.len() => list.worn[i] = copy.to_string(),
                (None, max) if list.worn.len() < max => list.worn.push(copy.to_string()),
                _ => return Err("Pick the ring it replaces.".into()),
            }
            let skipped = list.seed(&state);
            if skipped.is_empty() {
                return Ok(None);
            }
            let names: Vec<&str> =
                skipped.iter().map(|a| a.name.as_deref().unwrap_or("an unnamed mod")).collect();
            let not_added = plural(skipped.len() as u32, "mod was", "mods were");
            Ok(Some(format!(
                "Set as worn. {not_added} not added to the list (not in the mod data, or two mod types \
                 share the name): {}.",
                names.join(", ")
            )))
        })
    }

    pub fn profile(&self, table: Option<&ModTable>, action: ProfileAction, name: &str) -> CraftResult {
        let name = name.trim().to_string();
        self.edit(table, |lists, _| {
            if name.is_empty() {
                return Err("A profile needs a name.".into());
            }
            let exists = lists.profiles.contains_key(&name);
            match action {
                ProfileAction::Select if !exists => return Err(format!("No profile is named {name}.")),
                ProfileAction::Select => {}
                ProfileAction::Rename if name == lists.active => return Ok(None),
                _ if exists => return Err(format!("A profile is already named {name}.")),
                ProfileAction::New => {
                    lists.profiles.insert(name.clone(), Profile::default());
                }
                ProfileAction::Rename => {
                    let profile = lists.profiles.remove(&lists.active).unwrap_or_default();
                    lists.profiles.insert(name.clone(), profile);
                }
            }
            lists.active = name;
            Ok(None)
        })
    }

    /// Mod families that roll on the last copy's slot, for adding to its list.
    pub fn search(&self, table: Option<&ModTable>, query: &str) -> Vec<FamilyView> {
        let (Some(table), Some(slot)) = (table, self.lock().last.as_deref().and_then(slot_of)) else {
            return Vec::new();
        };
        wish::search(table, slot, query)
            .into_iter()
            .map(|h| FamilyView {
                family: h.family,
                label: h.label,
                side: side_words(h.side).0,
                tiers: h.tiers,
            })
            .collect()
    }

    /// Apply an edit to a copy of the lists and save it; the copy replaces the lists only
    /// once saved. `Err` is the notice for a change refused.
    fn edit(
        &self,
        table: Option<&ModTable>,
        f: impl FnOnce(&mut WishLists, Target) -> Result<Option<String>, String>,
    ) -> CraftResult {
        let mut guard = self.lock();
        let inner = &mut *guard;
        let target = inner.last.as_deref().and_then(|c| Some((slot_of(c)?, c)));
        let outcome = match (&inner.lists, &self.dir) {
            (Err(e), _) => Err(e.clone()),
            (Ok(_), None) => Err(NO_DIR.into()),
            (Ok(lists), Some(dir)) => {
                let mut next = lists.clone();
                f(&mut next, target).and_then(|notice| {
                    wish::save(dir, &next).map_err(|e| format!("Couldn't save the wish lists: {e}"))?;
                    Ok((next, notice))
                })
            }
        };
        let notice = match outcome {
            Ok((next, notice)) => {
                inner.lists = Ok(next);
                notice
            }
            Err(why) => Some(why),
        };
        result(table, &inner.lists, inner.last.as_deref(), notice)
    }
}

const CHECK_FIRST: &str = "Check an item with Ctrl+Alt+E first: the list is the one for its slot.";

fn slot_of(copy: &str) -> Option<Slot> {
    Slot::for_class(&parse_item(copy)?.item_class)
}

fn active_profile(lists: &mut WishLists) -> &mut Profile {
    lists.profiles.entry(lists.active.clone()).or_default()
}

#[cfg(test)]
mod tests {
    //! The six item fixtures (`trade/fixtures/`) through the parser, this mapping and the
    //! engine, against the engine's RePoE 1.0 samples (`crates/item-engine/tests/data/`).

    use super::*;
    use crate::trade::parse_item;
    use item_engine::convert::{build, Sources};
    use item_engine::state::{Block, Slots};
    use item_engine::moves::{moves, Group, Moves, Why};
    use item_engine::wish::{Entry, Need, Slot, SlotList};
    use item_engine::{item_state, ItemState, ModTable, StateError};
    use serde_json::{json, Value};

    fn sample(path: &str) -> String {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/item-engine/tests/data/");
        std::fs::read_to_string(format!("{dir}{path}")).unwrap()
    }

    fn table() -> ModTable {
        let sources = Sources {
            version: "1.0.0.2.4".into(),
            mods: sample("repoe/mods.sample.json"),
            mods_by_base: sample("repoe/mods_by_base.sample.json"),
            base_items: sample("repoe/base_items.sample.json"),
            item_classes: sample("repoe/item_classes.sample.json"),
            essences: sample("pob/Essence.sample.lua"),
        };
        build(&sources, 0).unwrap()
    }

    fn state(copy: &str) -> Result<ItemState, StateError> {
        item_state(&table(), &engine_item(&parse_item(copy).unwrap()).unwrap())
    }

    /// (affix name, tier, matched family) for each header, `None` family when unmatched.
    fn matched(s: &ItemState) -> Vec<(String, u32, Option<String>)> {
        s.affixes
            .iter()
            .map(|a| {
                let family = match a.matches.as_slice() {
                    [one] => Some(one.family.clone()),
                    _ => None,
                };
                (a.affix.name.clone().unwrap(), a.affix.tier.unwrap(), family)
            })
            .collect()
    }

    fn full(used: u32) -> Slots {
        Slots { used, max: 3 }
    }

    #[test]
    fn buckler_legacy_roll_still_matches() {
        let s = state(include_str!("trade/fixtures/buckler_doom_bastion.txt")).unwrap();
        assert_eq!(s.base, "Bladeguard Buckler");
        // Adroit's +197(182-204) is under 1.0's T2 range; name and tier still match.
        assert_eq!(
            matched(&s),
            [
                ("Adroit".into(), 2, Some("LocalEvasionRating".into())),
                ("Athlete's".into(), 3, Some("IncreasedLife".into())),
                ("Mosquito's".into(), 6, Some("LocalEvasionAndStunThreshold".into())),
                ("of the Phantom".into(), 1, Some("Dexterity".into())),
                ("of Obsidian Skin".into(), 1, Some("StunThreshold".into())),
                ("of Expulsion".into(), 3, Some("ChaosResistance".into())),
            ]
        );
        assert_eq!((s.prefixes, s.suffixes), (full(3), full(3)));
        assert_eq!((s.crafted.used, s.desecrated.used, s.fracturable), (0, 0, 6));
        assert!(s.blocks.is_empty());
        // Item level 81 reaches chaos resistance T1 (required level 81) and life T1.
        assert_eq!(s.reach["ChaosResistance"].best, Some(1));
        assert_eq!(s.reach["IncreasedLife"].best, Some(1));
    }

    #[test]
    fn worn_buckler_seeds_the_off_hand_list_at_its_tiers() {
        let copy = include_str!("trade/fixtures/buckler_doom_bastion.txt");
        assert_eq!(Slot::for_class(&parse_item(copy).unwrap().item_class), Some(Slot::OffHand));
        let mut list = SlotList::default();
        assert!(list.seed(&state(copy).unwrap()).is_empty());
        let seeded: Vec<(&str, Need, Option<u32>)> =
            list.entries.iter().map(|e| (e.family.as_str(), e.need, e.min_tier)).collect();
        assert_eq!(
            seeded,
            [
                ("LocalEvasionRating", Need::Nice, Some(2)),
                ("IncreasedLife", Need::Nice, Some(3)),
                ("LocalEvasionAndStunThreshold", Need::Nice, Some(6)),
                ("Dexterity", Need::Nice, Some(1)),
                ("StunThreshold", Need::Nice, Some(1)),
                ("ChaosResistance", Need::Nice, Some(3)),
            ]
        );
    }

    fn entry(family: &str, need: Need, min_tier: Option<u32>) -> Entry {
        Entry { family: family.into(), need, min_tier }
    }

    fn moves_for(copy: &str, entries: Vec<Entry>) -> Moves {
        let item = engine_item(&parse_item(copy).unwrap()).unwrap();
        moves(&table(), &item, &SlotList { entries, worn: vec![] }).unwrap()
    }

    fn why(m: &Moves, name: &str) -> Option<Why> {
        m.blocked.iter().find(|b| b.item == name).map(|b| b.why)
    }

    #[test]
    fn full_buckler_can_only_lock_or_reroll() {
        let m = moves_for(
            include_str!("trade/fixtures/buckler_doom_bastion.txt"),
            vec![
                // Athlete's is T3: on the item but under this minimum, so neither missing nor lockable.
                entry("IncreasedLife", Need::Must, Some(1)),
                entry("ChaosResistance", Need::Nice, Some(3)),
                entry("Dexterity", Need::Must, None),
            ],
        );
        let helps: Vec<(&str, Group, Vec<&str>)> = m
            .helps
            .iter()
            .map(|h| (h.item.as_str(), h.group, h.hits.iter().map(|x| x.family.as_str()).collect()))
            .collect();
        assert_eq!(helps, [("Fracturing Orb", Group::Random, vec!["ChaosResistance", "Dexterity"])]);
        assert_eq!(m.no_help, ["Chaos Orb", "Greater Chaos Orb", "Perfect Chaos Orb", "Orb of Annulment"]);
        assert_eq!(why(&m, "Exalted Orb"), Some(Why::NoRoom));
        assert_eq!(why(&m, "Regal Orb"), Some(Why::Rarity));
        assert_eq!(why(&m, "Essence of Ruin"), Some(Why::Rarity));
    }

    #[test]
    fn item_level_45_bow_is_under_the_perfect_floor_and_locks_its_crafted_mod() {
        let m = moves_for(
            include_str!("trade/fixtures/bow_torment_thirst.txt"),
            vec![
                entry("LocalIncreasedAttackSpeed", Need::Nice, None),
                entry("LocalIncreasedPhysicalDamagePercentAndAccuracyRating", Need::Must, None),
            ],
        );
        assert_eq!(why(&m, "Perfect Chaos Orb"), Some(Why::BelowFloor));
        assert_eq!(why(&m, "Greater Chaos Orb"), None);
        // Five fracturable: the crafted attack speed counts, the desecrated hybrid does not.
        let fracture = m.helps.iter().find(|h| h.item == "Fracturing Orb").unwrap();
        let locks: Vec<&str> = fracture.hits.iter().map(|h| h.family.as_str()).collect();
        assert_eq!(locks, ["LocalIncreasedAttackSpeed"]);
        assert_eq!(why(&m, "Lesser Essence of Electricity"), Some(Why::Rarity));
    }

    /// Lists with one slot filled in the active profile.
    fn lists_with(slot: Slot, list: SlotList) -> Result<WishLists, String> {
        let mut lists = WishLists::default();
        active_profile(&mut lists).slots.insert(slot, list);
        Ok(lists)
    }

    const BOW: &str = include_str!("trade/fixtures/bow_torment_thirst.txt");
    const PLAIN_BOW: &str = include_str!("trade/fixtures/bow_victory_bane.txt");
    const BUCKLER: &str = include_str!("trade/fixtures/buckler_doom_bastion.txt");

    fn bow_list() -> SlotList {
        SlotList {
            entries: vec![
                entry("LocalIncreasedAttackSpeed", Need::Must, None),
                entry("LocalIncreasedPhysicalDamagePercentAndAccuracyRating", Need::Nice, None),
            ],
            // A plain copy: its mods can't be read, its DPS can.
            worn: vec![PLAIN_BOW.into()],
        }
    }

    #[test]
    fn bow_with_its_must_have_crafted_is_craft_with_the_worn_bow_dps_beside_it() {
        let r = result(Some(&table()), &lists_with(Slot::MainHand, bow_list()), Some(BOW), None);
        assert_eq!(r.status, CraftStatus::Ok);
        let v = r.verdict.unwrap();
        assert_eq!(v.level, "craft");
        let reasons: Vec<(&str, &str)> = v.reasons.iter().map(|x| (x.level, x.text.as_str())).collect();
        assert_eq!(reasons, [("craft", "Every must-have is on it.")]);
        assert_eq!(v.notes, ["Worn piece 1 can't be read: copy it again with Ctrl+Alt+E and set it as worn."]);
        // The crafted "of Ease" T4; item level 45 reaches attack speed T1 (required level 37).
        let speed = &v.rows[0];
        assert_eq!(speed.label, "#% increased Attack Speed");
        let tiers = (speed.on_item, speed.reach, speed.tiers, speed.worn.as_slice());
        assert_eq!(tiers, (Some(4), Some(1), 5, &[None][..]));
        let tenth = |v: Option<f64>| v.map(|d| (d * 10.0).round() / 10.0);
        assert_eq!(tenth(r.dps), Some(235.8));
        assert_eq!(r.worn.len(), 1);
        assert_eq!(tenth(r.worn[0].dps), Some(115.2));
        assert!(!r.is_worn);
    }

    #[test]
    fn the_event_is_camel_case_with_named_levels_slots_and_groups() {
        let r = result(Some(&table()), &lists_with(Slot::MainHand, bow_list()), Some(BOW), None);
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["status"], "ok");
        assert_eq!(json["slot"], "main_hand");
        assert_eq!(json["slotName"], "Main hand");
        assert_eq!(json["gameVersion"], "1.0.0.2.4");
        assert_eq!((json["wornMax"].clone(), json["isWorn"].clone()), (1.into(), false.into()));
        assert_eq!(json["profiles"], json!(["Default"]));
        assert_eq!(json["profile"], "Default");
        let row = &json["verdict"]["rows"][0];
        assert_eq!((&row["need"], &row["minTier"], &row["onItem"]), (&"must".into(), &Value::Null, &4.into()));
        // Item level 45 is under the Perfect Chaos Orb's floor; the bow can still be fractured.
        let moves = &json["moves"];
        assert_eq!(moves["groups"][0]["group"], "random");
        assert_eq!(moves["groups"][0]["moves"][0]["item"], "Fracturing Orb");
        assert_eq!(moves["groups"][0]["moves"][0]["verb"], "can lock");
        let hit = &moves["groups"][0]["moves"][0]["hits"][0];
        assert_eq!(hit, &json!({"label": "#% increased Attack Speed", "must": true}));
        let blocked = moves["blocked"].as_array().unwrap();
        let perfect = blocked.iter().find(|b| b["item"] == "Perfect Chaos Orb").unwrap();
        assert_eq!(perfect["why"], "item level under its minimum modifier level");
        assert!(moves["noHelp"].is_array());
    }

    #[test]
    fn each_status_says_what_to_do() {
        let t = table();
        let lists = Ok(WishLists::default());
        let status = |table: Option<&ModTable>, copy: Option<&str>| {
            let r = result(table, &lists, copy, None);
            (r.status, r.message.is_some(), r.verdict.is_some())
        };
        assert_eq!(status(Some(&t), None), (CraftStatus::Empty, true, false));
        assert_eq!(status(Some(&t), Some("not an item")), (CraftStatus::NoItem, true, false));
        let waystone = include_str!("trade/fixtures/waystone_profane_bearings.txt");
        assert_eq!(status(Some(&t), Some(waystone)), (CraftStatus::NotGear, true, false));
        assert_eq!(status(Some(&t), Some(PLAIN_BOW)), (CraftStatus::NeedsAdvancedCopy, true, false));
        assert_eq!(status(None, Some(BOW)), (CraftStatus::NoModData, true, false));
        // Without mod data the slot and its worn pieces still show.
        let r = result(None, &lists_with(Slot::MainHand, bow_list()), Some(BOW), None);
        assert_eq!((r.slot, r.worn.len(), r.game_version), (Some(Slot::MainHand), 1, None));
        let mut t = t;
        t.classes.remove("Bows");
        let r = result(Some(&t), &lists, Some(BOW), None);
        assert_eq!(r.status, CraftStatus::UnknownItem);
        assert!(r.message.unwrap().starts_with("Bows are not in the mod data for game version 1.0.0.2.4."));
    }

    /// A fresh app data folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("poe2-overlay-craft-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn reasons(r: &CraftResult) -> Vec<String> {
        r.verdict.as_ref().unwrap().reasons.iter().map(|x| x.text.clone()).collect()
    }

    #[test]
    fn setting_the_worn_piece_seeds_the_list_and_a_must_have_changes_the_verdict() {
        let dir = scratch("worn");
        let t = table();
        let craft = CraftState::load(Some(dir.clone()));
        let r = craft.check(Some(&t), BUCKLER.into());
        assert_eq!(reasons(&r), ["The off hand list has no must-haves: mark the mods you need."]);
        let r = craft.set_worn(Some(&t), None);
        assert_eq!((r.notice.as_deref(), r.is_worn, r.worn.len()), (None, true, 1));
        assert_eq!(r.verdict.as_ref().unwrap().rows.len(), 6);
        // Saved: a fresh load reads the seeded list back.
        let again = CraftState::load(Some(dir.clone()));
        let _ = again.check(Some(&t), BUCKLER.into());
        assert_eq!(again.current(Some(&t)).verdict.unwrap().rows.len(), 6);
        assert_eq!(craft.set_worn(Some(&t), None).notice.as_deref(), Some("It is already set as worn."));

        // Mark life a must-have at T1: Athlete's is T3, so it must be rolled again.
        let rows = craft.current(Some(&t)).verdict.unwrap().rows;
        let entries = rows
            .iter()
            .map(|row| EntryIn {
                family: row.family.clone(),
                need: if row.family == "IncreasedLife" { Need::Must } else { row.need },
                min_tier: if row.family == "IncreasedLife" { Some(1) } else { row.min_tier },
            })
            .collect();
        let r = craft.set_entries(Some(&t), entries);
        assert_eq!(r.verdict.as_ref().unwrap().level, "maybe");
        assert_eq!(reasons(&r), ["+# to maximum Life is under T1: it must be removed and rolled again."]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A hand-written advanced copy of a magic Penumbra Ring with one life prefix: the
    /// fixtures have no ring, and the samples' rings roll only life.
    fn ring(name: &str, tier: u32) -> String {
        format!(
            "Item Class: Rings\nRarity: Magic\n{name} Penumbra Ring\n--------\nItem Level: 60\n--------\n\
             {{ Prefix Modifier \"{name}\" (Tier: {tier}) — Life }}\n+50(40-59) to maximum Life\n"
        )
    }

    #[test]
    fn both_rings_are_kept_and_a_third_replaces_the_one_picked() {
        let dir = scratch("rings");
        let t = table();
        let craft = CraftState::load(Some(dir.clone()));
        for (name, tier) in [("Virile", 1), ("Rotund", 2)] {
            let _ = craft.check(Some(&t), ring(name, tier));
            assert_eq!(craft.set_worn(Some(&t), None).notice, None);
        }
        let _ = craft.check(Some(&t), ring("Robust", 3));
        let r = craft.set_worn(Some(&t), None);
        assert_eq!(r.notice.as_deref(), Some("Pick the ring it replaces."));
        let worn: Vec<String> = r.worn.iter().map(|w| w.name.clone()).collect();
        assert_eq!(worn, ["Virile Penumbra Ring", "Rotund Penumbra Ring"]);
        let r = craft.set_worn(Some(&t), Some(0));
        let worn: Vec<String> = r.worn.iter().map(|w| w.name.clone()).collect();
        assert_eq!((worn, r.worn_max), (vec!["Robust Penumbra Ring".into(), "Rotund Penumbra Ring".into()], 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn names(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn profiles_are_created_renamed_and_selected() {
        let dir = scratch("profiles");
        let t = table();
        let craft = CraftState::load(Some(dir.clone()));
        let r = craft.profile(Some(&t), ProfileAction::New, " Witch ");
        assert_eq!((r.profiles, r.profile.as_str()), (names(&["Default", "Witch"]), "Witch"));
        let r = craft.profile(Some(&t), ProfileAction::Rename, "Ranger");
        assert_eq!((r.profiles, r.profile.as_str()), (names(&["Default", "Ranger"]), "Ranger"));
        let r = craft.profile(Some(&t), ProfileAction::New, "Default");
        assert_eq!(r.notice.as_deref(), Some("A profile is already named Default."));
        let r = craft.profile(Some(&t), ProfileAction::Select, "");
        assert_eq!(r.notice.as_deref(), Some("A profile needs a name."));
        let r = craft.profile(Some(&t), ProfileAction::Select, "Default");
        assert_eq!((r.profile.as_str(), r.notice), ("Default", None));
        // Each profile keeps its own lists.
        let _ = craft.check(Some(&t), BUCKLER.into());
        let _ = craft.set_worn(Some(&t), None);
        let r = craft.profile(Some(&t), ProfileAction::Select, "Ranger");
        assert_eq!(r.verdict.unwrap().rows.len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_wish_list_file_is_never_saved_over() {
        let dir = scratch("broken");
        let path = dir.join(wish::FILE_NAME);
        std::fs::write(&path, r#"{"schema": 99}"#).unwrap();
        let t = table();
        let craft = CraftState::load(Some(dir.clone()));
        let r = craft.check(Some(&t), BUCKLER.into());
        assert!(r.list_error.as_deref().is_some_and(|e| e.starts_with("wish-lists.json can't be read")));
        let r = craft.set_worn(Some(&t), None);
        assert_eq!(r.notice, r.list_error);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{"schema": 99}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_lists_the_families_of_the_last_items_slot() {
        let t = table();
        let craft = CraftState::load(None);
        assert!(craft.search(Some(&t), "life").is_empty(), "nothing checked yet");
        let _ = craft.check(Some(&t), BUCKLER.into());
        let hits = craft.search(Some(&t), "chaos");
        let found: Vec<(&str, &str, u32)> = hits.iter().map(|h| (h.family.as_str(), h.side, h.tiers)).collect();
        assert_eq!(found, [("ChaosResistance", "suffix", 6)]);
        // No app data folder: edits are refused with the reason.
        assert_eq!(craft.set_worn(Some(&t), None).notice.as_deref(), Some(NO_DIR));
    }

    #[test]
    fn bow_uses_its_desecrated_and_crafted_slots() {
        let s = state(include_str!("trade/fixtures/bow_torment_thirst.txt")).unwrap();
        assert_eq!(s.base, "Artillery Bow");
        assert!(matched(&s).iter().all(|(_, _, family)| family.is_some()), "{:?}", matched(&s));
        assert_eq!((s.prefixes, s.suffixes), (full(3), full(3)));
        assert_eq!((s.crafted, s.desecrated), (Slots { used: 1, max: 1 }, Slots { used: 1, max: 1 }));
        // Six mods, less the desecrated one.
        assert_eq!(s.fracturable, 5);
        // Item level 45 is below lightning damage T1, so its best is a lower tier.
        let lightning = s.reach["LocalLightningDamage"];
        assert!(lightning.best.is_some_and(|t| t > 1) && lightning.tiers > 7, "{lightning:?}");
    }

    #[test]
    fn sceptre_with_four_base_variants_matches_through_one_pool() {
        let s = state(include_str!("trade/fixtures/sceptre_skull_song.txt")).unwrap();
        assert_eq!(s.base, "Shrine Sceptre");
        assert!(matched(&s).iter().all(|(_, _, family)| family.is_some()), "{:?}", matched(&s));
        assert_eq!((s.prefixes, s.suffixes, s.fracturable), (full(3), full(3), 6));
    }

    #[test]
    fn plain_copy_needs_an_advanced_copy() {
        assert_eq!(state(include_str!("trade/fixtures/bow_victory_bane.txt")), Err(StateError::NeedsAdvancedCopy));
    }

    #[test]
    fn pre_1_0_shield_class_is_unknown() {
        // A unique Hardwood Targe copied before 1.0 split shields into three classes.
        assert_eq!(
            state(include_str!("trade/fixtures/shield_arvils_wheel.txt")),
            Err(StateError::UnknownClass("Shields".into()))
        );
    }

    #[test]
    fn waystone_reports_its_unknown_mod_and_corruption() {
        let s = state(include_str!("trade/fixtures/waystone_profane_bearings.txt")).unwrap();
        // "Flaming" (a 0.5 suffix) is not in 1.0's waystone suffixes: reported, not guessed.
        let unknown: Vec<String> =
            matched(&s).into_iter().filter(|(_, _, f)| f.is_none()).map(|(n, _, _)| n).collect();
        assert_eq!(unknown, ["Flaming"]);
        assert_eq!(s.blocks, [Block::Corrupted]);
        // Waystones are out of the Craft tool's scope: their affix limits are not modelled.
        assert_eq!(s.suffixes.used, 6);
    }
}
