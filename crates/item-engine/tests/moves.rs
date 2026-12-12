//! Crafting rules and moves (plan 0005 T5): one test per rule on hand-built items against
//! the plan 0005 T1 samples (`tests/data/`). Bladeguard Buckler tiers, by required level:
//! life T1 70, T3 60, T5 46, T9 16; chaos resistance T1 81, T2 68, T5 30; dexterity T1 74.
//! The fixtures' move lists are in `src-tauri/src/craft.rs`.

use item_engine::convert::{build, Sources};
use item_engine::moves::{moves, Blocked, Group, Hit, Moves, Why};
use item_engine::state::Block;
use item_engine::wish::{Entry, Need, SlotList};
use item_engine::{Affix, Item, ModTable, Rarity, Side, Source};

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

fn life(tier_name: &str, tier: u32) -> Affix {
    affix(Side::Prefix, Source::Regular, tier_name, tier)
}

/// Prefixes and suffixes that are not on any wish list below.
fn evasion() -> Affix {
    affix(Side::Prefix, Source::Regular, "Adroit", 2)
}
fn hybrid() -> Affix {
    affix(Side::Prefix, Source::Regular, "Mosquito's", 6)
}
fn stun() -> Affix {
    affix(Side::Suffix, Source::Regular, "of Obsidian Skin", 1)
}
fn dexterity() -> Affix {
    affix(Side::Suffix, Source::Regular, "of the Phantom", 1)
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

fn entry(family: &str, need: Need, min_tier: Option<u32>) -> Entry {
    Entry { family: family.into(), need, min_tier }
}

/// Life (must, T3 or better), chaos resistance (nice, T5 or better), dexterity (must).
fn wishes() -> SlotList {
    SlotList {
        entries: vec![
            entry("IncreasedLife", Need::Must, Some(3)),
            entry("ChaosResistance", Need::Nice, Some(5)),
            entry("Dexterity", Need::Must, None),
        ],
        worn: vec![],
    }
}

fn run(t: &ModTable, i: &Item, list: &SlotList) -> Moves {
    moves(t, i, list).unwrap()
}

/// The families a named move can add, or `Err` with why it is blocked, or `Ok(None)`
/// when it is legal but no help.
fn hits(m: &Moves, name: &str) -> Result<Option<Vec<String>>, Why> {
    if let Some(b) = m.blocked.iter().find(|b| b.item == name) {
        return Err(b.why);
    }
    if m.no_help.iter().any(|n| n == name) {
        return Ok(None);
    }
    let found = m.helps.iter().find(|h| h.item == name).unwrap_or_else(|| panic!("{name} not listed"));
    Ok(Some(found.hits.iter().map(|h| h.family.clone()).collect()))
}

fn group(m: &Moves, name: &str) -> Group {
    m.helps.iter().find(|h| h.item == name).unwrap().group
}

fn families(names: &[&str]) -> Result<Option<Vec<String>>, Why> {
    Ok(Some(names.iter().map(|s| s.to_string()).collect()))
}

#[test]
fn transmutation_turns_a_normal_item_magic_within_its_level_floor() {
    let t = table();
    let m = run(&t, &buckler(Rarity::Normal, 81, vec![]), &wishes());
    let all = families(&["IncreasedLife", "ChaosResistance", "Dexterity"]);
    assert_eq!(hits(&m, "Orb of Transmutation"), all);
    assert_eq!(group(&m, "Orb of Transmutation"), Group::Random);
    assert_eq!(group(&m, "Greater Orb of Transmutation"), Group::Narrowing);
    // Floor 70 at item level 72: life T1 (70) rolls; chaos T1 needs 81 and T2 (68) is
    // under the floor; dexterity T1 needs 74.
    let m = run(&t, &buckler(Rarity::Normal, 72, vec![]), &wishes());
    assert_eq!(hits(&m, "Perfect Orb of Transmutation"), families(&["IncreasedLife"]));
    let m = run(&t, &buckler(Rarity::Normal, 65, vec![]), &wishes());
    assert_eq!(hits(&m, "Perfect Orb of Transmutation"), Err(Why::BelowFloor));
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![dexterity()]), &wishes());
    assert_eq!(hits(&m, "Orb of Transmutation"), Err(Why::Rarity));
}

#[test]
fn augmentation_adds_to_an_open_side_of_a_magic_item() {
    let t = table();
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![life("Athlete's", 3)]), &wishes());
    // Life is on the item and the one magic prefix is used: only suffixes.
    assert_eq!(hits(&m, "Orb of Augmentation"), families(&["ChaosResistance", "Dexterity"]));
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![life("Athlete's", 3), stun()]), &wishes());
    assert_eq!(hits(&m, "Orb of Augmentation"), Err(Why::NoRoom));
}

#[test]
fn regal_makes_a_magic_item_rare_with_rare_room() {
    let t = table();
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![evasion(), stun()]), &wishes());
    assert_eq!(hits(&m, "Regal Orb"), families(&["IncreasedLife", "ChaosResistance", "Dexterity"]));
    let m = run(&t, &buckler(Rarity::Rare, 81, vec![evasion()]), &wishes());
    assert_eq!(hits(&m, "Regal Orb"), Err(Why::Rarity));
}

#[test]
fn alchemy_replaces_the_mods_it_finds() {
    let t = table();
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![life("Athlete's", 3)]), &wishes());
    assert_eq!(hits(&m, "Orb of Alchemy"), families(&["ChaosResistance", "Dexterity"]));
    let alchemy = m.helps.iter().find(|h| h.item == "Orb of Alchemy").unwrap();
    assert_eq!(alchemy.at_risk, ["IncreasedLife"], "current modifiers are not retained");
    let m = run(&t, &buckler(Rarity::Rare, 81, vec![evasion()]), &wishes());
    assert_eq!(hits(&m, "Orb of Alchemy"), Err(Why::Rarity));
}

#[test]
fn exalted_orbs_need_a_rare_with_an_open_side() {
    let t = table();
    let three_prefixes = vec![evasion(), hybrid(), life("Athlete's", 3), stun()];
    let m = run(&t, &buckler(Rarity::Rare, 81, three_prefixes), &wishes());
    assert_eq!(hits(&m, "Exalted Orb"), families(&["ChaosResistance", "Dexterity"]));
    // Floor 50: chaos T2 and better, dexterity T3 and better; both reach.
    assert_eq!(hits(&m, "Perfect Exalted Orb"), families(&["ChaosResistance", "Dexterity"]));
    let full = vec![evasion(), hybrid(), life("Athlete's", 3), stun(), dexterity(), chaos("of Expulsion", 3)];
    let m = run(&t, &buckler(Rarity::Rare, 81, full), &wishes());
    assert_eq!(hits(&m, "Exalted Orb"), Err(Why::NoRoom));
    let m = run(&t, &buckler(Rarity::Rare, 40, vec![evasion()]), &wishes());
    assert_eq!(hits(&m, "Perfect Exalted Orb"), Err(Why::BelowFloor));
}

fn chaos(name: &str, tier: u32) -> Affix {
    affix(Side::Suffix, Source::Regular, name, tier)
}

#[test]
fn chaos_orbs_reach_a_full_side_by_removing_and_put_wish_mods_at_risk() {
    let t = table();
    // Full 3 / 3; a mod the table does not know still takes its slot.
    let unknown = |side, source| affix(side, source, "Unknown", 1);
    let full = |dex: Affix| {
        vec![
            evasion(),
            hybrid(),
            unknown(Side::Prefix, Source::Regular),
            stun(),
            dex,
            unknown(Side::Suffix, Source::Fractured),
        ]
    };
    let m = run(&t, &buckler(Rarity::Rare, 81, full(dexterity())), &wishes());
    assert_eq!(hits(&m, "Exalted Orb"), Err(Why::NoRoom));
    assert_eq!(hits(&m, "Chaos Orb"), families(&["IncreasedLife", "ChaosResistance"]));
    let at_risk = |m: &Moves| m.helps.iter().find(|h| h.item == "Chaos Orb").unwrap().at_risk.clone();
    assert_eq!(at_risk(&m), ["Dexterity"]);
    let fractured_dex = affix(Side::Suffix, Source::Fractured, "of the Phantom", 1);
    let m = run(&t, &buckler(Rarity::Rare, 81, full(fractured_dex)), &wishes());
    assert!(at_risk(&m).is_empty(), "a fractured mod is locked in place");
    let locked = vec![affix(Side::Prefix, Source::Fractured, "Adroit", 2)];
    let m = run(&t, &buckler(Rarity::Rare, 81, locked), &wishes());
    assert_eq!(hits(&m, "Chaos Orb"), Err(Why::NothingToRemove));
}

#[test]
fn annulment_removes_and_never_adds() {
    let t = table();
    let m = run(&t, &buckler(Rarity::Rare, 81, vec![evasion()]), &wishes());
    assert_eq!(hits(&m, "Orb of Annulment"), Ok(None));
    let m = run(&t, &buckler(Rarity::Normal, 81, vec![]), &wishes());
    assert_eq!(hits(&m, "Orb of Annulment"), Err(Why::Rarity));
}

#[test]
fn fracturing_needs_four_fracturable_mods_and_no_fractured_one() {
    let t = table();
    let desecrated = affix(Side::Suffix, Source::Desecrated, "of the Phantom", 1);
    let three = vec![evasion(), life("Athlete's", 3), stun(), desecrated];
    let m = run(&t, &buckler(Rarity::Rare, 81, three), &wishes());
    assert_eq!(hits(&m, "Fracturing Orb"), Err(Why::TooFewFracturable));
    // Life T3 meets its minimum; dexterity (no minimum) is there too.
    let four = vec![evasion(), life("Athlete's", 3), stun(), dexterity()];
    let m = run(&t, &buckler(Rarity::Rare, 81, four), &wishes());
    assert_eq!(hits(&m, "Fracturing Orb"), families(&["IncreasedLife", "Dexterity"]));
    assert_eq!(group(&m, "Fracturing Orb"), Group::Random);
    let fractured_evasion = affix(Side::Prefix, Source::Fractured, "Adroit", 2);
    let fractured = vec![fractured_evasion, life("Athlete's", 3), stun(), dexterity(), hybrid()];
    let m = run(&t, &buckler(Rarity::Rare, 81, fractured), &wishes());
    assert_eq!(hits(&m, "Fracturing Orb"), Err(Why::Fractured));
}

#[test]
fn an_essence_adds_its_mod_for_certain_at_its_own_tier() {
    let t = table();
    let magic = buckler(Rarity::Magic, 81, vec![dexterity()]);
    // Essence of Ruin adds chaos resistance T5 on bucklers: at the T5 minimum, certain.
    let m = run(&t, &magic, &wishes());
    assert_eq!(hits(&m, "Essence of Ruin"), families(&["ChaosResistance"]));
    assert_eq!(group(&m, "Essence of Ruin"), Group::Certain);
    // Lesser Essence of the Body adds life T9, under the T3 minimum.
    assert_eq!(hits(&m, "Lesser Essence of the Body"), Ok(None));
    let mut stricter = wishes();
    stricter.entries[1].min_tier = Some(4);
    assert_eq!(hits(&run(&t, &magic, &stricter), "Essence of Ruin"), Ok(None));
    let m = run(&t, &buckler(Rarity::Rare, 81, vec![dexterity()]), &wishes());
    assert_eq!(hits(&m, "Essence of Ruin"), Err(Why::Rarity));
}

#[test]
fn an_essence_needs_the_crafted_slot_free_and_a_mod_type_the_item_lacks() {
    let t = table();
    let crafted = affix(Side::Suffix, Source::Crafted, "of the Phantom", 1);
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![crafted]), &wishes());
    assert_eq!(hits(&m, "Essence of Ruin"), Err(Why::CraftedSlotUsed));
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![chaos("of Expulsion", 3)]), &wishes());
    assert_eq!(hits(&m, "Essence of Ruin"), Err(Why::HasModType));
}

#[test]
fn perfect_and_corrupted_essences_remove_a_mod_from_a_rare() {
    let t = table();
    // Penumbra Ring: rare limits 5 prefixes, 1 suffix. Essence of Hysteria adds mana
    // regeneration (a suffix) to rings.
    let ring = |rarity, affixes| item("Rings", "Penumbra Ring", rarity, 80, affixes);
    let hale = affix(Side::Prefix, Source::Regular, "Hale", 8);
    let any = |family: &str| SlotList { entries: vec![entry(family, Need::Nice, None)], worn: vec![] };
    let m = run(&t, &ring(Rarity::Rare, vec![hale.clone()]), &any("ManaRegeneration"));
    assert_eq!(hits(&m, "Essence of Hysteria"), families(&["ManaRegeneration"]));
    assert_eq!(group(&m, "Essence of Hysteria"), Group::Certain);
    let m = run(&t, &ring(Rarity::Magic, vec![hale.clone()]), &any("ManaRegeneration"));
    assert_eq!(hits(&m, "Essence of Hysteria"), Err(Why::Rarity));
    // The one suffix is fractured: nothing removable on that side and no room.
    let locked = affix(Side::Suffix, Source::Fractured, "of the Lost", 6);
    let m = run(&t, &ring(Rarity::Rare, vec![hale, locked]), &any("ManaRegeneration"));
    assert_eq!(hits(&m, "Essence of Hysteria"), Err(Why::NoRoom));
}

#[test]
fn a_blocking_state_stops_every_move() {
    let t = table();
    for flag in [Block::Corrupted, Block::Mirrored, Block::Sanctified, Block::Unidentified] {
        let mut i = buckler(Rarity::Rare, 81, vec![evasion()]);
        match flag {
            Block::Corrupted => i.corrupted = true,
            Block::Mirrored => i.mirrored = true,
            Block::Sanctified => i.sanctified = true,
            _ => i.unidentified = true,
        }
        let m = run(&t, &i, &wishes());
        assert_eq!(m.stopped_by, [flag]);
        assert!(m.helps.is_empty() && m.no_help.is_empty() && m.blocked.is_empty());
    }
    let m = run(&t, &buckler(Rarity::Unique, 81, vec![]), &wishes());
    assert_eq!(m.stopped_by, [Block::Unique]);
}

#[test]
fn a_family_sharing_a_group_with_a_mod_on_the_item_cannot_roll() {
    let mut t = table();
    for id in t.classes["Bucklers"].pools[0].suffix["ChaosResistance"].clone() {
        t.mods.get_mut(&id).unwrap().groups = vec!["IncreasedLife".into()];
    }
    let m = run(&t, &buckler(Rarity::Rare, 81, vec![life("Athlete's", 3)]), &wishes());
    assert_eq!(hits(&m, "Exalted Orb"), families(&["Dexterity"]));
}

#[test]
fn helps_come_certain_then_narrowing_then_random_must_haves_first() {
    let t = table();
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![dexterity()]), &wishes());
    let order: Vec<(&str, Group)> = m.helps.iter().map(|h| (h.item.as_str(), h.group)).collect();
    assert_eq!(
        order,
        [
            ("Essence of Ruin", Group::Certain),
            ("Greater Orb of Augmentation", Group::Narrowing),
            ("Perfect Orb of Augmentation", Group::Narrowing),
            ("Greater Regal Orb", Group::Narrowing),
            ("Perfect Regal Orb", Group::Narrowing),
            ("Orb of Augmentation", Group::Random),
            ("Regal Orb", Group::Random),
            ("Orb of Alchemy", Group::Random),
        ]
    );
    let regal = m.helps.iter().find(|h| h.item == "Regal Orb").unwrap();
    assert_eq!(
        regal.hits,
        [
            Hit { family: "IncreasedLife".into(), need: Need::Must },
            Hit { family: "ChaosResistance".into(), need: Need::Nice }
        ]
    );
    assert!(regal.source.starts_with("game text (1.0)"));
    // Life nice, chaos resistance must: the moves that can add chaos resistance lead
    // their group, Augmentation (prefixes only here) falls behind.
    let mut swapped = wishes();
    swapped.entries[0].need = Need::Nice;
    swapped.entries[1].need = Need::Must;
    let m = run(&t, &buckler(Rarity::Magic, 81, vec![dexterity()]), &swapped);
    let order: Vec<&str> = m.helps.iter().map(|h| h.item.as_str()).collect();
    assert_eq!(
        order,
        [
            "Essence of Ruin",
            "Greater Regal Orb",
            "Perfect Regal Orb",
            "Greater Orb of Augmentation",
            "Perfect Orb of Augmentation",
            "Regal Orb",
            "Orb of Alchemy",
            "Orb of Augmentation",
        ]
    );
    let blocked: Vec<&Blocked> = m.blocked.iter().filter(|b| b.why != Why::Rarity).collect();
    assert!(blocked.is_empty(), "{blocked:?}");
}
