//! Base verdict (plan 0005 T6): each level, each Skip reason and the notes, on hand-built
//! items against the plan 0005 T1 samples (`tests/data/`). Bladeguard Buckler tiers, by
//! required level: life T1 70, T2 65, T3 60, T5 46; dexterity T1 74, T2 66, T3 55; chaos
//! resistance T1 81, T2 68, T3 56, T6 16. Penumbra Ring life T1 54. Each family is its own
//! mod group. The fixtures' verdicts are in `src-tauri/src/craft.rs`.

use item_engine::convert::{build, Sources};
use item_engine::state::Block;
use item_engine::verdict::{verdict, Level, Note, Reason, Row, Verdict};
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

fn prefix(name: &str, tier: u32) -> Affix {
    affix(Side::Prefix, Source::Regular, name, tier)
}

fn suffix(name: &str, tier: u32) -> Affix {
    affix(Side::Suffix, Source::Regular, name, tier)
}

fn fractured(mut a: Affix) -> Affix {
    a.source = Source::Fractured;
    a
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

fn ring(rarity: Rarity, item_level: u32, affixes: Vec<Affix>) -> Item {
    item("Rings", "Penumbra Ring", rarity, item_level, affixes)
}

fn entry(family: &str, need: Need, min_tier: Option<u32>) -> Entry {
    Entry { family: family.into(), need, min_tier }
}

fn list(entries: Vec<Entry>) -> SlotList {
    SlotList { entries, worn: vec![] }
}

/// Life (must, T3 or better), chaos resistance (nice, T5 or better), dexterity (must).
fn wishes() -> SlotList {
    list(vec![
        entry("IncreasedLife", Need::Must, Some(3)),
        entry("ChaosResistance", Need::Nice, Some(5)),
        entry("Dexterity", Need::Must, None),
    ])
}

fn judge(t: &ModTable, i: &Item, l: &SlotList) -> Verdict {
    verdict(t, i, l, |_| None).unwrap()
}

/// The verdict with these worn pieces: each stored copy is its index, read back here.
fn against(t: &ModTable, i: &Item, l: &SlotList, worn: &[Item]) -> Verdict {
    let l = SlotList { worn: (0..worn.len()).map(|n| n.to_string()).collect(), ..l.clone() };
    verdict(t, i, &l, |copy| worn.get(copy.parse::<usize>().ok()?).cloned()).unwrap()
}

fn reasons(v: &Verdict) -> (Level, Vec<Reason>) {
    (v.level, v.reasons.clone())
}

fn skip(r: Reason) -> (Level, Vec<Reason>) {
    (Level::Skip, vec![r])
}

fn maybe(r: Reason) -> (Level, Vec<Reason>) {
    (Level::Maybe, vec![r])
}

#[test]
fn craft_when_every_must_have_is_on_the_item_or_fits_in_open_room() {
    let t = table();
    let v = judge(&t, &buckler(Rarity::Magic, 81, vec![suffix("of the Phantom", 1)]), &wishes());
    assert_eq!(reasons(&v), (Level::Craft, vec![Reason::Fits { on_item: 1, to_add: 1 }]));
    assert!(v.notes.is_empty());
    let row = |family: &str, need, min_tier, on_item| Row {
        family: family.into(),
        need,
        min_tier,
        on_item,
        reach: Some(1),
        worn: vec![],
    };
    assert_eq!(
        v.rows,
        [
            row("IncreasedLife", Need::Must, Some(3), None),
            row("ChaosResistance", Need::Nice, Some(5), None),
            row("Dexterity", Need::Must, None, Some(1)),
        ]
    );

    // A full rare with both must-haves on it: nothing to add, still Craft.
    let full = vec![
        prefix("Athlete's", 3),
        prefix("Adroit", 2),
        prefix("Mosquito's", 6),
        suffix("of the Phantom", 1),
        suffix("of Obsidian Skin", 1),
    ];
    let v = judge(&t, &buckler(Rarity::Rare, 81, full), &wishes());
    assert_eq!(reasons(&v), (Level::Craft, vec![Reason::Fits { on_item: 2, to_add: 0 }]));
}

#[test]
fn a_state_that_stops_crafting_is_a_skip() {
    let t = table();
    for flag in [Block::Corrupted, Block::Mirrored, Block::Sanctified] {
        let mut i = buckler(Rarity::Rare, 81, vec![prefix("Athlete's", 3)]);
        match flag {
            Block::Corrupted => i.corrupted = true,
            Block::Mirrored => i.mirrored = true,
            _ => i.sanctified = true,
        }
        assert_eq!(reasons(&judge(&t, &i, &wishes())), skip(Reason::Stopped(flag)));
    }
    let v = judge(&t, &buckler(Rarity::Unique, 81, vec![]), &wishes());
    assert_eq!(reasons(&v), skip(Reason::Stopped(Block::Unique)));
    // The comparison is still filled in.
    assert_eq!(v.rows.len(), 3);
}

#[test]
fn a_must_have_the_base_never_rolls_is_a_skip() {
    let t = table();
    let l = list(vec![entry("LocalIncreasedAttackSpeed", Need::Must, None)]);
    let v = judge(&t, &buckler(Rarity::Normal, 81, vec![]), &l);
    assert_eq!(reasons(&v), skip(Reason::NotOnBase("LocalIncreasedAttackSpeed".into())));
    assert_eq!(v.rows[0].reach, None);
}

#[test]
fn a_must_have_above_the_item_level_is_a_skip() {
    let t = table();
    let v = judge(&t, &buckler(Rarity::Magic, 59, vec![suffix("of the Phantom", 1)]), &wishes());
    assert_eq!(reasons(&v), skip(Reason::ItemLevel { family: "IncreasedLife".into(), needs: 60 }));
    // With no minimum, the lowest tier sets the level: chaos resistance T6 needs 16.
    let l = list(vec![entry("ChaosResistance", Need::Must, None)]);
    let v = judge(&t, &buckler(Rarity::Normal, 15, vec![]), &l);
    assert_eq!(reasons(&v), skip(Reason::ItemLevel { family: "ChaosResistance".into(), needs: 16 }));
    // A must-have already on the item at its minimum counts, whatever the item level.
    let both = vec![prefix("Athlete's", 3), suffix("of the Phantom", 1)];
    let v = judge(&t, &buckler(Rarity::Magic, 59, both), &wishes());
    assert_eq!(v.level, Level::Craft);
}

#[test]
fn a_must_have_fractured_under_its_minimum_is_a_skip() {
    let t = table();
    let v = judge(&t, &buckler(Rarity::Rare, 81, vec![fractured(prefix("Rotund", 5))]), &wishes());
    assert_eq!(reasons(&v), skip(Reason::FracturedUnder("IncreasedLife".into())));
}

#[test]
fn a_side_that_can_never_hold_the_must_haves_is_a_skip() {
    let mut t = table();
    // A buckler that holds two prefixes when rare.
    let bases = &mut t.classes.get_mut("Bucklers").unwrap().bases;
    bases.get_mut("Bladeguard Buckler").unwrap()[0].prefix_limit_change = -1;
    let three = list(vec![
        entry("IncreasedLife", Need::Must, None),
        entry("LocalEvasionRating", Need::Must, None),
        entry("LocalEvasionAndStunThreshold", Need::Must, None),
    ]);
    let v = judge(&t, &buckler(Rarity::Normal, 81, vec![]), &three);
    assert_eq!(reasons(&v), skip(Reason::NoRoom { side: Side::Prefix, wanted: 3, holds: 2 }));
    // A fractured mod that is no must-have takes a prefix for good.
    let two = list(vec![
        entry("IncreasedLife", Need::Must, None),
        entry("LocalEvasionAndStunThreshold", Need::Must, None),
    ]);
    let v = judge(&t, &buckler(Rarity::Rare, 81, vec![fractured(prefix("Adroit", 2))]), &two);
    assert_eq!(reasons(&v), skip(Reason::NoRoom { side: Side::Prefix, wanted: 2, holds: 1 }));
}

#[test]
fn an_item_that_cannot_beat_the_worn_piece_is_a_skip() {
    let t = table();
    let worn = buckler(
        Rarity::Rare,
        81,
        vec![prefix("Vigorous", 1), suffix("of the Phantom", 1), suffix("of Expulsion", 3)],
    );
    // Item level 66 reaches life T2, dexterity T2 and chaos resistance T3: none beats it.
    let v = against(&t, &buckler(Rarity::Normal, 66, vec![]), &wishes(), std::slice::from_ref(&worn));
    assert_eq!(reasons(&v), skip(Reason::WornBetter));
    let compared: Vec<(Option<u32>, Vec<Option<u32>>)> =
        v.rows.iter().map(|r| (r.reach, r.worn.clone())).collect();
    assert_eq!(compared, [(Some(2), vec![Some(1)]), (Some(3), vec![Some(3)]), (Some(2), vec![Some(1)])]);
    // Item level 81 reaches chaos resistance T1, better than the worn T3.
    let v = against(&t, &buckler(Rarity::Normal, 81, vec![]), &wishes(), &[worn]);
    assert_eq!(v.level, Level::Craft);
}

#[test]
fn a_ring_is_skipped_only_when_both_worn_rings_are_as_good() {
    let t = table();
    let l = list(vec![entry("IncreasedLife", Need::Must, None)]);
    let new = ring(Rarity::Normal, 54, vec![]);
    let virile = ring(Rarity::Magic, 60, vec![prefix("Virile", 1)]);
    let plain = ring(Rarity::Normal, 60, vec![]);
    assert_eq!(against(&t, &new, &l, &[virile.clone(), plain]).level, Level::Craft);
    // Reaching T1 only matches the worn T1s.
    assert_eq!(reasons(&against(&t, &new, &l, &[virile.clone(), virile])), skip(Reason::WornBetter));
}

#[test]
fn a_must_have_that_needs_a_mod_removed_is_a_maybe() {
    let mut t = table();
    // On the item under its minimum.
    let under = vec![prefix("Rotund", 5), suffix("of the Phantom", 1)];
    let v = judge(&t, &buckler(Rarity::Rare, 81, under), &wishes());
    assert_eq!(reasons(&v), maybe(Reason::UnderMinimum("IncreasedLife".into())));

    // No open prefix: a prefix the table does not know still takes its slot.
    let unknown = prefix("Unknown", 1);
    let full = vec![prefix("Adroit", 2), prefix("Mosquito's", 6), unknown, suffix("of the Phantom", 1)];
    let v = judge(&t, &buckler(Rarity::Rare, 81, full), &wishes());
    assert_eq!(reasons(&v), maybe(Reason::Crowded { side: Side::Prefix, missing: 1, open: 0 }));
    assert_eq!(v.notes, [Note::UnknownMods(1)]);

    // A mod group shared with a mod on the item.
    for id in t.classes["Bucklers"].pools[0].suffix["ChaosResistance"].clone() {
        t.mods.get_mut(&id).unwrap().groups = vec!["IncreasedLife".into()];
    }
    let l = list(vec![entry("ChaosResistance", Need::Must, None)]);
    let v = judge(&t, &buckler(Rarity::Rare, 81, vec![prefix("Athlete's", 3)]), &l);
    assert_eq!(reasons(&v), maybe(Reason::GroupClash("ChaosResistance".into())));
}

#[test]
fn an_unidentified_item_or_a_list_with_no_must_haves_is_a_maybe() {
    let t = table();
    let mut hidden = buckler(Rarity::Magic, 81, vec![]);
    hidden.unidentified = true;
    assert_eq!(reasons(&judge(&t, &hidden, &wishes())), maybe(Reason::Unidentified));
    // What the base and item level rule out still applies.
    hidden.item_level = 50;
    let v = judge(&t, &hidden, &wishes());
    assert_eq!(
        reasons(&v),
        (
            Level::Skip,
            vec![Reason::ItemLevel { family: "IncreasedLife".into(), needs: 60 }, Reason::Unidentified]
        )
    );

    let nice = list(vec![entry("IncreasedLife", Need::Nice, Some(3))]);
    assert_eq!(reasons(&judge(&t, &buckler(Rarity::Normal, 81, vec![]), &nice)), maybe(Reason::NoMustHaves));
    let empty = list(vec![]);
    assert_eq!(reasons(&judge(&t, &buckler(Rarity::Normal, 81, vec![]), &empty)), maybe(Reason::NoMustHaves));
}

#[test]
fn worn_copies_that_cannot_be_read_and_shared_names_are_noted() {
    let mut t = table();
    // Chaos resistance T1 renamed to dexterity T1's name: that header is now either.
    let id = t.classes["Bucklers"].pools[0].suffix["ChaosResistance"][0].clone();
    t.mods.get_mut(&id).unwrap().name = "of the Phantom".into();
    let unknown_base = item("Bucklers", "Unheard-of Buckler", Rarity::Rare, 81, vec![]);
    let l = SlotList { worn: vec!["not an item".into(), "0".into()], ..wishes() };
    let v = verdict(&t, &buckler(Rarity::Magic, 81, vec![suffix("of the Phantom", 1)]), &l, |copy| {
        (copy == "0").then(|| unknown_base.clone())
    })
    .unwrap();
    assert_eq!(v.notes, [Note::AmbiguousMods(1), Note::WornUnread(0), Note::WornUnread(1)]);
    assert!(v.rows.iter().all(|r| r.worn == [None, None]));
    // With no worn piece read there is nothing to beat; the shared name counts as both.
    assert_eq!(reasons(&v), (Level::Craft, vec![Reason::Fits { on_item: 1, to_add: 1 }]));
    assert_eq!(v.rows[1].on_item, Some(1));
}
