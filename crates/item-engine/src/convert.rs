//! Builds the mod table from the downloaded sources (plan 0005 T2): RePoE's PoE2 export
//! for mods, pools and bases, Path of Building's `Essence.lua` for what each essence adds.
//! The only code that knows either format.

use crate::essence;
use crate::table::{Base, Essence, ItemClass, Mod, ModTable, Pool, Side, SCHEMA};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The downloaded files, as text.
pub struct Sources {
    /// RePoE `version.txt`: the game version of the export.
    pub version: String,
    /// RePoE `mods.min.json`.
    pub mods: String,
    /// RePoE `mods_by_base.min.json`.
    pub mods_by_base: String,
    /// RePoE `base_items.min.json`.
    pub base_items: String,
    /// RePoE `item_classes.min.json`.
    pub item_classes: String,
    /// Path of Building PoE2 `src/Data/Essence.lua`.
    pub essences: String,
}

#[derive(Deserialize)]
struct RawMod {
    name: String,
    generation_type: String,
    #[serde(rename = "type")]
    family: String,
    groups: Vec<String>,
    required_level: u32,
    text: Option<String>,
    #[serde(default)]
    stats: Vec<RawStat>,
}

#[derive(Deserialize)]
struct RawStat {
    id: String,
    min: i32,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct RawBase {
    name: String,
    #[serde(default)]
    implicits: Vec<String>,
}

const PREFIXES_ALLOWED: &str = "local_maximum_prefixes_allowed_+";
const SUFFIXES_ALLOWED: &str = "local_maximum_suffixes_allowed_+";

/// One tag-set entry of `mods_by_base`: its base ids, and per pool (`prefix`, `suffix`,
/// `corrupted`, ...) per mod family, mod id → required level. `conditional_mods` is not
/// read.
#[derive(Deserialize)]
struct RawEntry {
    bases: Vec<String>,
    mods: HashMap<String, BTreeMap<String, HashMap<String, u32>>>,
}

/// Build the table. Nothing is guessed: a pool family naming a mod `mods.json` lacks is
/// left out whole (its tiers could not be trusted), an essence's mod RePoE lacks, or a
/// class key it does not know, is left out of that essence, and an essence of no known
/// kind is left out.
pub fn build(src: &Sources, fetched_at: u64) -> Result<ModTable, String> {
    let game_version = src.version.trim().to_string();
    if game_version.is_empty() || !game_version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err(format!("unexpected RePoE version text {:.40?}", src.version));
    }
    let raw_mods: HashMap<String, RawMod> = parse("mods", &src.mods)?;
    let by_base: BTreeMap<String, BTreeMap<String, RawEntry>> = parse("mods_by_base", &src.mods_by_base)?;
    let raw_bases: HashMap<String, RawBase> = parse("base_items", &src.base_items)?;
    let class_names: HashMap<String, Named> = parse("item_classes", &src.item_classes)?;

    let mut keep = BTreeSet::new();
    let mut classes = BTreeMap::new();
    for (class, entries) in by_base.iter().filter(|(c, _)| !c.is_empty()) {
        let mut item_class = ItemClass { bases: BTreeMap::new(), pools: Vec::new() };
        for entry in entries.values() {
            let pool = Pool {
                prefix: families(entry.mods.get("prefix"), &raw_mods),
                suffix: families(entry.mods.get("suffix"), &raw_mods),
            };
            if pool.prefix.is_empty() && pool.suffix.is_empty() {
                continue;
            }
            let index = match item_class.pools.iter().position(|p| *p == pool) {
                Some(i) => i,
                None => {
                    for ids in pool.prefix.values().chain(pool.suffix.values()) {
                        keep.extend(ids.iter().cloned());
                    }
                    item_class.pools.push(pool);
                    item_class.pools.len() - 1
                }
            };
            for raw in entry.bases.iter().filter_map(|id| raw_bases.get(id)) {
                let stat = |id: &str| -> i32 {
                    raw.implicits
                        .iter()
                        .filter_map(|m| raw_mods.get(m))
                        .flat_map(|m| &m.stats)
                        .filter(|s| s.id == id)
                        .map(|s| s.min)
                        .sum()
                };
                let base = Base {
                    pool: index,
                    prefix_limit_change: stat(PREFIXES_ALLOWED),
                    suffix_limit_change: stat(SUFFIXES_ALLOWED),
                };
                let variants = item_class.bases.entry(raw.name.clone()).or_default();
                if !variants.contains(&base) {
                    variants.push(base);
                }
            }
        }
        if !item_class.pools.is_empty() {
            classes.insert(class.clone(), item_class);
        }
    }
    if classes.is_empty() {
        return Err("mods_by_base has no prefix or suffix pools".into());
    }

    let mut essences = BTreeMap::new();
    for raw in essence::parse(&src.essences)? {
        let Some(kind) = raw.kind else { continue };
        let mods: BTreeMap<String, String> = raw
            .mods
            .into_iter()
            .filter(|(_, id)| raw_mods.contains_key(id))
            .filter_map(|(key, id)| {
                let class = class_names.get(&key).filter(|c| !c.name.is_empty())?;
                Some((class.name.clone(), id))
            })
            .collect();
        if !mods.is_empty() {
            keep.extend(mods.values().cloned());
            essences.insert(raw.name, Essence { kind, mods });
        }
    }
    if essences.is_empty() {
        return Err("no essence names a mod RePoE has".into());
    }

    let mods = keep
        .into_iter()
        .map(|id| {
            let m = &raw_mods[&id];
            let side = match m.generation_type.as_str() {
                "prefix" => Some(Side::Prefix),
                "suffix" => Some(Side::Suffix),
                _ => None,
            };
            let entry = Mod {
                name: m.name.clone(),
                side,
                family: m.family.clone(),
                groups: m.groups.clone(),
                required_level: m.required_level,
                text: m.text.clone(),
            };
            (id, entry)
        })
        .collect();

    Ok(ModTable { schema: SCHEMA, game_version, fetched_at, classes, mods, essences })
}

fn parse<T: serde::de::DeserializeOwned>(file: &str, text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("RePoE {file}: {e}"))
}

/// A pool's families with each family's mod ids in tier order: highest required level
/// first, ties by id so the order is stable (ties occur only outside gear, T1).
fn families(
    pool: Option<&BTreeMap<String, HashMap<String, u32>>>,
    mods: &HashMap<String, RawMod>,
) -> BTreeMap<String, Vec<String>> {
    let Some(pool) = pool else { return BTreeMap::new() };
    pool.iter()
        .filter(|(_, tiers)| tiers.keys().all(|id| mods.contains_key(id)))
        .map(|(family, tiers)| {
            let mut ids: Vec<(&String, &u32)> = tiers.iter().collect();
            ids.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            (family.clone(), ids.into_iter().map(|(id, _)| id.clone()).collect())
        })
        .collect()
}
