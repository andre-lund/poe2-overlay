//! The Craft tool's input (plan 0005 T3): a parsed copy mapped to the item engine's own
//! item type, which the engine reads against the mod table.

use crate::trade::ParsedItem;
use item_engine::{Item, Rarity};

/// The engine's view of a parsed copy; `None` for anything but a normal, magic, rare or
/// unique item with an item level (currency, gems and the like).
#[allow(dead_code)] // first called by the Craft tool (T7)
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
