//! The converter on the plan 0005 T1 samples (`tests/data/`): the buckler and bow
//! fixtures' copied tiers come out of the table, and essences keep only what resolves.

use item_engine::convert::{build, Sources};
use item_engine::table::{EssenceKind, ModTable, Pool, SCHEMA};
use item_engine::Side;

fn sample(path: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn sources() -> Sources {
    Sources {
        version: "1.0.0.2.4\n".into(),
        mods: sample("repoe/mods.sample.json"),
        mods_by_base: sample("repoe/mods_by_base.sample.json"),
        base_items: sample("repoe/base_items.sample.json"),
        item_classes: sample("repoe/item_classes.sample.json"),
        essences: sample("pob/Essence.sample.lua"),
    }
}

fn table() -> ModTable {
    build(&sources(), 1_765_508_311).unwrap()
}

fn pool<'a>(t: &'a ModTable, class: &str, base: &str) -> &'a Pool {
    let class = &t.classes[class];
    let variants = &class.bases[base];
    assert_eq!(variants.len(), 1, "{base} is one variant");
    &class.pools[variants[0].pool]
}

/// The affix name at `tier` in the family of `side` that holds `name` at that tier.
fn tier_holds(t: &ModTable, pool: &Pool, side: Side, name: &str, tier: usize) -> bool {
    let families = match side {
        Side::Prefix => &pool.prefix,
        Side::Suffix => &pool.suffix,
    };
    families.values().any(|ids| {
        ids.get(tier - 1)
            .map(|id| &t.mods[id])
            .is_some_and(|m| m.name == name && m.side == Some(side))
    })
}

#[test]
fn records_the_version_and_schema() {
    let t = table();
    assert_eq!((t.schema, t.game_version.as_str(), t.fetched_at), (SCHEMA, "1.0.0.2.4", 1_765_508_311));
}

#[test]
fn reproduces_the_buckler_fixture_tiers() {
    // src-tauri/src/trade/fixtures/buckler_doom_bastion.txt (Bladeguard Buckler).
    let t = table();
    let p = pool(&t, "Bucklers", "Bladeguard Buckler");
    for (side, name, tier) in [
        (Side::Prefix, "Adroit", 2),
        (Side::Prefix, "Athlete's", 3),
        (Side::Prefix, "Mosquito's", 6),
        (Side::Suffix, "of the Phantom", 1),
        (Side::Suffix, "of Obsidian Skin", 1),
        (Side::Suffix, "of Expulsion", 3),
    ] {
        assert!(tier_holds(&t, p, side, name, tier), "{name} T{tier}");
    }
}

#[test]
fn reproduces_the_bow_fixture_tiers() {
    // src-tauri/src/trade/fixtures/bow_torment_thirst.txt (Artillery Bow). "Mercenary's"
    // is the copy's Desecrated prefix and "of Ease" its Crafted suffix: both are regular
    // pool mods (T1).
    let t = table();
    let p = pool(&t, "Bows", "Artillery Bow");
    for (side, name, tier) in [
        (Side::Prefix, "Crackling", 7),
        (Side::Prefix, "Mercenary's", 5),
        (Side::Prefix, "Wicked", 6),
        (Side::Suffix, "of the Sharpshooter", 3),
        (Side::Suffix, "of the Remora", 3),
        (Side::Suffix, "of Ease", 4),
    ] {
        assert!(tier_holds(&t, p, side, name, tier), "{name} T{tier}");
    }
}

#[test]
fn keeps_only_prefix_and_suffix_pools_and_named_bases() {
    let t = table();
    assert_eq!(t.classes.keys().collect::<Vec<_>>(), ["Bows", "Bucklers", "Rings", "Sceptres", "Waystones"]);
    // The sample's base list names many bucklers; base_items has only the fixture's.
    assert_eq!(t.classes["Bucklers"].bases.keys().collect::<Vec<_>>(), ["Bladeguard Buckler"]);
    // The corrupted family is not a prefix or suffix pool.
    assert!(!t.mods.contains_key("CorruptionLocalIncreasedEvasionRatingPercent1"));
    let life = &pool(&t, "Bucklers", "Bladeguard Buckler").prefix["IncreasedLife"];
    let levels: Vec<u32> = life.iter().map(|id| t.mods[id].required_level).collect();
    assert!(levels.windows(2).all(|w| w[0] > w[1]), "tier 1 first: {levels:?}");
}

#[test]
fn essences_keep_only_mods_and_classes_that_resolve() {
    let t = table();
    let names: Vec<&String> = t.essences.keys().collect();
    // Abrasion's bow mod is not in the sample's mods, and the Abyss names none.
    assert_eq!(
        names,
        [
            "Essence of Hysteria",
            "Essence of Ruin",
            "Lesser Essence of Electricity",
            "Lesser Essence of Enhancement",
            "Lesser Essence of the Body"
        ]
    );
    // Body names twelve class keys; only Buckler and Ring are in the sample's item classes.
    assert_eq!(
        t.essences["Lesser Essence of the Body"].mods.iter().collect::<Vec<_>>(),
        [
            (&"Bucklers".to_string(), &"IncreasedLife3".to_string()),
            (&"Rings".to_string(), &"IncreasedLife2".to_string())
        ]
    );
    assert_eq!(t.essences["Lesser Essence of Electricity"].mods["Bows"], "LocalAddedLightningDamage2");
    // An essence-only display mod is kept, as neither prefix nor suffix.
    let display = &t.mods[&t.essences["Lesser Essence of Enhancement"].mods["Bucklers"]];
    assert_eq!((display.family.as_str(), display.side), ("EssenceDisplayDefences", None));
    // Hysteria's buckler mod is not in the sample's mods; its ring mod is.
    let hysteria = &t.essences["Essence of Hysteria"];
    assert_eq!(hysteria.mods.keys().collect::<Vec<_>>(), ["Rings"]);
    let kinds = |name: &str| t.essences[name].kind;
    assert_eq!(
        [kinds("Lesser Essence of the Body"), kinds("Essence of Ruin"), kinds("Essence of Hysteria")],
        [EssenceKind::Lesser, EssenceKind::Normal, EssenceKind::Corrupted]
    );
}

#[test]
fn bases_carry_their_affix_limit_changes_and_merge_same_name_variants() {
    let t = table();
    // Penumbra Ring's implicit: "+2 Prefix Modifiers allowed", "-2 Suffix Modifiers allowed".
    let ring = &t.classes["Rings"].bases["Penumbra Ring"];
    assert_eq!(
        ring.iter().map(|b| (b.prefix_limit_change, b.suffix_limit_change)).collect::<Vec<_>>(),
        [(2, -2)]
    );
    // Shrine Sceptre is four base ids in four tag sets with one pool: one variant.
    let sceptres = &t.classes["Sceptres"];
    assert_eq!((sceptres.bases["Shrine Sceptre"].len(), sceptres.pools.len()), (1, 1));
    assert_eq!(sceptres.bases["Shrine Sceptre"][0].prefix_limit_change, 0);
}

#[test]
fn rejects_a_version_that_is_not_one() {
    let mut s = sources();
    s.version = "<!DOCTYPE html>".into();
    assert!(build(&s, 0).is_err());
}

#[test]
fn rejects_a_source_that_does_not_parse() {
    let mut s = sources();
    s.mods_by_base = "<html>".into();
    assert!(build(&s, 0).is_err());
    let mut s = sources();
    s.essences = "return {\n}".into();
    assert!(build(&s, 0).is_err());
}
