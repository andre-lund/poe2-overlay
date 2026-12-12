//! Item-state rules on hand-built items against the plan 0005 T1 samples (`tests/data/`).
//! The six copied fixtures run through the overlay's parser in `src-tauri/src/craft.rs`.

use item_engine::convert::{build, Sources};
use item_engine::state::{Block, Found, Slots};
use item_engine::{item_state, Affix, Item, ModTable, Rarity, Side, Source, StateError};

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

fn affix(side: Side, source: Source, name: &str, tier: u32) -> Affix {
    Affix { side, source, name: Some(name.into()), tier: Some(tier) }
}

fn item(class: &str, base: &str, rarity: Rarity, item_level: u32, affixes: Vec<Affix>) -> Item {
    Item {
        class: class.into(),
        base: base.into(),
        rarity,
        item_level,
        affixes,
        corrupted: false,
        mirrored: false,
        unidentified: false,
        sanctified: false,
    }
}

fn buckler(rarity: Rarity, item_level: u32, affixes: Vec<Affix>) -> Item {
    item("Bucklers", "Bladeguard Buckler", rarity, item_level, affixes)
}

fn athletes() -> Affix {
    affix(Side::Prefix, Source::Regular, "Athlete's", 3)
}

#[test]
fn magic_item_base_is_found_in_its_name() {
    let s = item_state(&table(), &buckler(Rarity::Magic, 70, vec![athletes()])).unwrap();
    assert_eq!(s.base, "Bladeguard Buckler");
    let named = item("Bucklers", "Athlete's Bladeguard Buckler", Rarity::Magic, 70, vec![athletes()]);
    let s = item_state(&table(), &named).unwrap();
    assert_eq!(s.base, "Bladeguard Buckler");
    assert_eq!((s.prefixes, s.suffixes), (Slots { used: 1, max: 1 }, Slots { used: 0, max: 1 }));
}

#[test]
fn affix_limits_follow_rarity_and_the_base() {
    let t = table();
    let limits = |rarity| {
        let one_prefix = vec![affix(Side::Prefix, Source::Regular, "Hale", 1)];
        let s = item_state(&t, &item("Rings", "Penumbra Ring", rarity, 80, one_prefix)).unwrap();
        (s.prefixes.max, s.suffixes.max)
    };
    // +2 prefixes / -2 suffixes: 5 / 1 on a rare, held to 2 / 0 on a magic ring.
    assert_eq!(limits(Rarity::Rare), (5, 1));
    assert_eq!(limits(Rarity::Magic), (2, 0));
    assert_eq!(limits(Rarity::Normal), (0, 0));
}

#[test]
fn slots_and_fracturable_count_by_source() {
    let unrevealed = Affix { side: Side::Suffix, source: Source::Desecrated, name: None, tier: None };
    let affixes = vec![
        athletes(),
        affix(Side::Prefix, Source::Crafted, "Adroit", 2),
        affix(Side::Prefix, Source::Fractured, "Mosquito's", 6),
        affix(Side::Suffix, Source::Other("Reforged".into()), "of the Phantom", 1),
        unrevealed,
    ];
    let s = item_state(&table(), &buckler(Rarity::Rare, 81, affixes)).unwrap();
    assert_eq!((s.prefixes.used, s.suffixes.used), (3, 2));
    assert_eq!((s.crafted.used, s.desecrated.used), (1, 1));
    // Regular and crafted only: not the fractured, the unknown word or the desecrated.
    assert_eq!(s.fracturable, 2);
    // Matching is on name and tier whatever the source word; no name or tier, no match.
    assert_eq!(s.affixes[3].matches.len(), 1);
    assert!(s.affixes[4].matches.is_empty());
}

#[test]
fn unknown_mod_is_reported_not_guessed() {
    let wrong_tier = affix(Side::Prefix, Source::Regular, "Athlete's", 2);
    let wrong_side = affix(Side::Suffix, Source::Regular, "Athlete's", 3);
    let s = item_state(&table(), &buckler(Rarity::Rare, 81, vec![wrong_tier, wrong_side])).unwrap();
    assert!(s.affixes.iter().all(|a| a.matches.is_empty()));
    assert_eq!(s.prefixes.used, 1, "an unknown mod still takes its slot");
}

#[test]
fn two_families_with_the_name_at_that_tier_are_both_reported() {
    let mut t = table();
    let class = t.classes.get_mut("Bucklers").unwrap();
    let pool = &mut class.pools[class.bases["Bladeguard Buckler"][0].pool];
    let life = pool.prefix["IncreasedLife"].clone();
    pool.prefix.insert("LifeTwin".into(), life.clone());
    let s = item_state(&t, &buckler(Rarity::Rare, 81, vec![athletes()])).unwrap();
    let id = life[2].clone();
    assert_eq!(
        s.affixes[0].matches,
        [
            Found { mod_id: id.clone(), family: "IncreasedLife".into() },
            Found { mod_id: id, family: "LifeTwin".into() }
        ]
    );
}

#[test]
fn reach_follows_the_item_level() {
    let t = table();
    let reach = |level| item_state(&t, &buckler(Rarity::Rare, level, vec![athletes()])).unwrap().reach;
    // Chaos resistance on bucklers: six tiers, T1 at required level 81, T6 at 16.
    assert_eq!((reach(81)["ChaosResistance"].best, reach(81)["ChaosResistance"].tiers), (Some(1), 6));
    assert_eq!(reach(80)["ChaosResistance"].best, Some(2));
    assert_eq!(reach(10)["ChaosResistance"].best, None);
    assert_eq!(reach(81)["ChaosResistance"].side, Side::Suffix);
}

#[test]
fn blocking_states() {
    let mut i = buckler(Rarity::Rare, 81, vec![athletes()]);
    i.corrupted = true;
    i.mirrored = true;
    i.sanctified = true;
    let s = item_state(&table(), &i).unwrap();
    assert_eq!(s.blocks, [Block::Corrupted, Block::Mirrored, Block::Sanctified]);
    let unique = buckler(Rarity::Unique, 81, vec![]);
    let s = item_state(&table(), &unique).unwrap();
    assert_eq!((s.blocks.as_slice(), s.prefixes.max), ([Block::Unique].as_slice(), 0));
}

#[test]
fn no_headers_needs_an_advanced_copy_unless_unidentified() {
    let t = table();
    assert_eq!(item_state(&t, &buckler(Rarity::Rare, 81, vec![])), Err(StateError::NeedsAdvancedCopy));
    assert_eq!(item_state(&t, &buckler(Rarity::Magic, 81, vec![])), Err(StateError::NeedsAdvancedCopy));
    let mut unidentified = buckler(Rarity::Rare, 81, vec![]);
    unidentified.unidentified = true;
    assert_eq!(item_state(&t, &unidentified).unwrap().blocks, [Block::Unidentified]);
    assert!(item_state(&t, &buckler(Rarity::Normal, 81, vec![])).is_ok());
}

#[test]
fn unknown_class_and_base() {
    let t = table();
    let shield = item("Shields", "Hardwood Targe", Rarity::Rare, 81, vec![athletes()]);
    assert_eq!(item_state(&t, &shield), Err(StateError::UnknownClass("Shields".into())));
    let new_base = item("Bucklers", "Gilded Buckler", Rarity::Rare, 81, vec![athletes()]);
    assert_eq!(item_state(&t, &new_base), Err(StateError::UnknownBase("Gilded Buckler".into())));
}
