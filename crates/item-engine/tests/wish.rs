//! Wish lists (plan 0005 T4): the saved shape, the file, the slot map, seeding and search,
//! against the plan 0005 T1 samples (`tests/data/`).

use item_engine::convert::{build, Sources};
use item_engine::wish::{self, Entry, Need, Profile, Slot, SlotList, WishLists, FILE_NAME, SCHEMA};
use item_engine::{item_state, Affix, Item, ItemState, ModTable, Rarity, Side, Source};
use serde_json::json;
use std::collections::BTreeMap;

fn sample(path: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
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

fn affix(side: Side, name: &str, tier: u32) -> Affix {
    Affix { side, source: Source::Regular, name: Some(name.into()), tier: Some(tier) }
}

fn buckler_state(t: &ModTable, affixes: Vec<Affix>) -> ItemState {
    let item = Item {
        class: "Bucklers".into(),
        base: "Bladeguard Buckler".into(),
        rarity: Rarity::Rare,
        item_level: 81,
        affixes,
        corrupted: false,
        mirrored: false,
        unidentified: false,
        sanctified: false,
    };
    item_state(t, &item).unwrap()
}

fn entry(family: &str, need: Need, min_tier: Option<u32>) -> Entry {
    Entry { family: family.into(), need, min_tier }
}

fn ranger() -> WishLists {
    let ring = SlotList {
        entries: vec![
            entry("ChaosResistance", Need::Must, Some(2)),
            entry("IncreasedLife", Need::Nice, None),
        ],
        worn: vec!["Item Class: Rings\n...left".into(), "Item Class: Rings\n...right".into()],
    };
    let bow = SlotList {
        entries: vec![entry("LocalPhysicalDamagePercent", Need::Must, Some(1))],
        worn: vec![],
    };
    let profile = Profile { slots: BTreeMap::from([(Slot::Ring, ring), (Slot::MainHand, bow)]) };
    WishLists {
        schema: SCHEMA,
        active: "Ranger".into(),
        profiles: BTreeMap::from([("Ranger".into(), profile), ("Witch".into(), Profile::default())]),
    }
}

/// A fresh folder under the system temp dir, removed first if a past run left it.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("item-engine-wish-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn saved_shape_is_stable() {
    // Saved player data (ADR-0008, H1): a change to this shape needs a new SCHEMA.
    assert_eq!(
        serde_json::to_value(ranger()).unwrap(),
        json!({
            "schema": 1,
            "active": "Ranger",
            "profiles": {
                "Ranger": {
                    "slots": {
                        "ring": {
                            "entries": [
                                {"family": "ChaosResistance", "need": "must", "min_tier": 2},
                                {"family": "IncreasedLife", "need": "nice", "min_tier": null}
                            ],
                            "worn": ["Item Class: Rings\n...left", "Item Class: Rings\n...right"]
                        },
                        "main_hand": {
                            "entries": [
                                {"family": "LocalPhysicalDamagePercent", "need": "must", "min_tier": 1}
                            ],
                            "worn": []
                        }
                    }
                },
                "Witch": {"slots": {}}
            }
        })
    );
}

#[test]
fn saves_and_loads_the_same_lists() {
    let dir = scratch("roundtrip");
    assert_eq!(wish::load(&dir), Ok(None), "no file yet");
    wish::save(&dir, &ranger()).unwrap();
    assert_eq!(wish::load(&dir), Ok(Some(ranger())));
    assert!(!dir.join(format!("{FILE_NAME}.tmp")).exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unreadable_file_is_an_error_and_left_as_it_is() {
    let dir = scratch("refuse");
    let mut newer = ranger();
    newer.schema = SCHEMA + 1;
    wish::save(&dir, &newer).unwrap();
    let written = std::fs::read(dir.join(FILE_NAME)).unwrap();
    assert!(wish::load(&dir).unwrap_err().contains("schema 2"));
    assert_eq!(std::fs::read(dir.join(FILE_NAME)).unwrap(), written);
    std::fs::write(dir.join(FILE_NAME), b"{\"schema\": 1, \"profiles\": []}").unwrap();
    assert!(wish::load(&dir).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn starts_with_one_empty_active_profile() {
    let lists = WishLists::default();
    assert_eq!(lists.active, "Default");
    assert_eq!(lists.profiles.get("Default"), Some(&Profile::default()));
}

#[test]
fn classes_map_to_one_slot_each() {
    assert_eq!(Slot::for_class("Body Armours"), Some(Slot::Body));
    assert_eq!(Slot::for_class("Rings"), Some(Slot::Ring));
    assert_eq!(Slot::for_class("Sceptres"), Some(Slot::MainHand));
    // Dual wielding: a one-handed weapon is judged as main hand.
    assert_eq!(Slot::for_class("One Hand Swords"), Some(Slot::MainHand));
    assert_eq!(Slot::for_class("Bucklers"), Some(Slot::OffHand));
    assert_eq!(Slot::for_class("Waystones"), None);
    assert_eq!(Slot::for_class("Jewels"), None);
    let all: Vec<&str> = Slot::ALL.iter().flat_map(|s| s.classes().iter().copied()).collect();
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(all.len(), unique.len(), "a class in two slots");
    assert_eq!((Slot::Ring.worn_max(), Slot::Helmet.worn_max()), (2, 1));
}

#[test]
fn seeding_lists_each_matched_mod_as_nice_to_have_at_its_tier() {
    let t = table();
    let wrong_tier = affix(Side::Prefix, "Adroit", 9);
    let state = buckler_state(
        &t,
        vec![
            affix(Side::Prefix, "Athlete's", 3),
            wrong_tier.clone(),
            affix(Side::Suffix, "of Expulsion", 3),
        ],
    );
    let mut list = SlotList::default();
    assert_eq!(list.seed(&state), [wrong_tier], "unknown: reported, not guessed");
    assert_eq!(
        list.entries,
        [entry("IncreasedLife", Need::Nice, Some(3)), entry("ChaosResistance", Need::Nice, Some(3))]
    );
    assert!(list.worn.is_empty(), "seeding leaves the worn pieces to the caller");
}

#[test]
fn seeding_again_keeps_the_entries_already_listed() {
    let t = table();
    let mut list = SlotList { entries: vec![entry("IncreasedLife", Need::Must, Some(1))], worn: vec![] };
    let worn = vec![affix(Side::Prefix, "Athlete's", 3), affix(Side::Suffix, "of the Phantom", 1)];
    assert!(list.seed(&buckler_state(&t, worn)).is_empty());
    assert_eq!(
        list.entries,
        [entry("IncreasedLife", Need::Must, Some(1)), entry("Dexterity", Need::Nice, Some(1))]
    );
}

#[test]
fn seeding_skips_a_header_two_families_share() {
    let mut t = table();
    let class = t.classes.get_mut("Bucklers").unwrap();
    let pool = &mut class.pools[class.bases["Bladeguard Buckler"][0].pool];
    let life = pool.prefix["IncreasedLife"].clone();
    pool.prefix.insert("LifeTwin".into(), life);
    let athletes = affix(Side::Prefix, "Athlete's", 3);
    let mut list = SlotList::default();
    assert_eq!(list.seed(&buckler_state(&t, vec![athletes.clone()])), [athletes]);
    assert!(list.entries.is_empty());
}

#[test]
fn search_finds_families_of_the_slot_by_label_words() {
    let t = table();
    let hits = wish::search(&t, Slot::OffHand, "chaos RES");
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].family.as_str(), hits[0].side, hits[0].label.as_str(), hits[0].tiers),
        ("ChaosResistance", Side::Suffix, "+#% to Chaos Resistance", 6)
    );
    // Bows and sceptres are both main hand; prefixes first, then by label.
    let hits = wish::search(&t, Slot::MainHand, "physical damage");
    let labels: Vec<&str> = hits.iter().map(|h| h.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "#% increased Physical Damage",
            "#% increased Physical Damage / +# to Accuracy Rating",
            "Leeches #% of Physical Damage as Life"
        ]
    );
    let all = wish::search(&t, Slot::OffHand, "");
    assert_eq!(all.len(), 6);
    assert_eq!(all.iter().filter(|h| h.side == Side::Prefix).count(), 3);
    assert_eq!(all[2].side, Side::Prefix);
    assert!(wish::search(&t, Slot::Helmet, "").is_empty(), "no helmets in the samples");
}

#[test]
fn a_family_label_matches_the_search_label() {
    let t = table();
    assert_eq!(wish::family_label(&t, "ChaosResistance"), "+#% to Chaos Resistance");
    assert_eq!(
        wish::family_label(&t, "LocalIncreasedPhysicalDamagePercentAndAccuracyRating"),
        "#% increased Physical Damage / +# to Accuracy Rating"
    );
    assert_eq!(wish::family_label(&t, "NoSuchFamily"), "NoSuchFamily");
}

#[test]
fn search_counts_the_most_tiers_on_any_base_of_the_slot() {
    let mut t = table();
    let bows = &mut t.classes.get_mut("Bows").unwrap().pools[0];
    let full = bows.prefix["LocalPhysicalDamagePercent"].clone();
    bows.prefix.insert("LocalPhysicalDamagePercent".into(), full[..3].to_vec());
    let sceptres = &mut t.classes.get_mut("Sceptres").unwrap().pools[0];
    sceptres.prefix.insert("LocalPhysicalDamagePercent".into(), full.clone());
    let hits = wish::search(&t, Slot::MainHand, "increased physical damage");
    let hit = hits.iter().find(|h| h.family == "LocalPhysicalDamagePercent").unwrap();
    assert_eq!(hit.tiers, full.len() as u32);
}
