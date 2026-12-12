//! PoE2 clipboard item-text parser.
//!
//! Direct reimplementation of PathofTrading's `parse_item` (GPLv3, technique
//! reference only — ADR-0001): split the copied text into lines, pull the header
//! fields (class/rarity/ilvl/quality/sockets/gem level), classify bulk vs gear, and
//! collect the modifier lines with their affix metadata. Pure + synchronous so it is
//! unit-testable; magic-item base-type resolution (which needs the trade2 item list)
//! is deferred to the gear path where the cache lives.

use std::sync::LazyLock;

use item_engine::{Affix, Side, Source};
use regex::Regex;

use super::{ItemProps, ItemStat, ParsedItem};

static LEVEL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Level:\s*(\d+)").unwrap());
static QUALITY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\+(\d+)").unwrap());
static TIER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"tier: (\d+)").unwrap());
static RANGE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+)-(\d+)").unwrap());
/// The waystone base-type line, which is where current copies carry the tier.
static WAYSTONE_TIER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Waystone \(Tier (\d+)\)$").unwrap());
/// An advanced copy's affix header: `{ [Source] Prefix|Suffix Modifier "Name" (Tier: N) — tags }`.
/// Name and tier are optional so a header without them (an unrevealed mod, say) still
/// counts as an affix.
static AFFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\{ (?:(\S+) )?(Prefix|Suffix) Modifier(?: "([^"]*)")?(?: \(Tier: (\d+)\))?"#).unwrap()
});

/// Item classes priced in bulk via poe.ninja rather than the trade2 auction.
const BULK_CLASSES: &[&str] = &[
    "Currency",
    "Stackable Currency",
    "Omen",
    "Essence",
    "Fragment",
    "Rune",
    "Idol",
    "Soul Core",
    "Uncut Skill Gem",
    "Uncut Support Gem",
    "Augment",
];

/// Header/section lines that are never modifiers.
const METADATA_KEYWORDS: &[&str] = &[
    "Item Class:",
    "Rarity:",
    "--------",
    "Requirements:",
    "Item Level:",
    "Requires:",
    "Stack Size:",
    "Quality:",
    "Sockets:",
];

/// Whole-line item-state flags: parsed into [`ItemProps`], never collected as modifiers.
const FLAG_LINES: &[&str] = &["Corrupted", "Mirrored", "Unidentified", "Sanctified"];

/// Colon-bearing lines that ARE modifiers and must not be skipped.
const STAT_PREFIX_EXCEPTIONS: &[&str] = &["Grants Skill:", "Bonded:", "Adds"];

/// Parse PoE2 clipboard item text into a [`ParsedItem`], or `None` if the text is
/// empty. Accepts both basic (Ctrl+C) and advanced (Ctrl+Alt+C, with `{ … Modifier
/// … (Tier: N) }` annotations) copies; tier/source default to explicit when absent.
pub fn parse_item(text: &str) -> Option<ParsedItem> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }

    // A real PoE2 item copy always begins with an "Item Class:" header line. When
    // Ctrl+Alt+D fires with no item under the cursor the synthesized Ctrl+C copies
    // nothing, leaving whatever arbitrary text was already on the clipboard — reject it
    // here so the caller shows "No item" instead of feeding random text to the pricer
    // (an empty rarity would otherwise route it through bulk → gear and 400 the search).
    if !lines.iter().any(|l| l.starts_with("Item Class:")) {
        return None;
    }

    let mut item = ParsedItem {
        item_class: String::new(),
        rarity: String::new(),
        name: String::new(),
        base_type: String::new(),
        is_bulk: false,
        ilvl: None,
        quality: None,
        sockets: None,
        gem_level: None,
        stack_size: None,
        stats: Vec::new(),
        affixes: Vec::new(),
        props: ItemProps::default(),
    };

    for line in &lines {
        if let Some(v) = line.strip_prefix("Item Class:") {
            item.item_class = v.trim().to_string();
        }
        if let Some(v) = line.strip_prefix("Rarity:") {
            item.rarity = v.trim().to_string();
        }
        if let Some(v) = line.strip_prefix("Item Level:") {
            item.ilvl = v.trim().parse().ok();
        }
        // Gem level (and, faithfully to the reference, any bare `Level:` requirement
        // line). Guarded off `Item Level:` by the `starts_with` above not matching.
        if line.starts_with("Level:") {
            if let Some(c) = LEVEL_RE.captures(line) {
                item.gem_level = c[1].parse().ok();
            }
        }
        if line.starts_with("Quality:") {
            if let Some(c) = QUALITY_RE.captures(line) {
                item.quality = c[1].parse().ok();
            }
        }
        if let Some(v) = line.strip_prefix("Stack Size:") {
            let count: String = v.split('/').next().unwrap_or("").chars().filter(char::is_ascii_digit).collect();
            item.stack_size = count.parse().ok();
        }
        if let Some(v) = line.strip_prefix("Sockets:") {
            item.sockets = Some(v.chars().filter(char::is_ascii_alphabetic).count() as u32);
        }
        parse_property(line, &mut item.props);
    }

    if BULK_CLASSES.contains(&item.item_class.as_str()) || item.rarity.is_empty() {
        // Bulk/stackable: name is the first colon-free line (the currency name).
        item.is_bulk = true;
        item.name = lines
            .iter()
            .find(|l| !l.contains(':'))
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Unknown".to_string());
        item.base_type = item.name.clone();
        return Some(item);
    }

    // Gear: the name line follows the Rarity line; rares/uniques carry a separate
    // base-type line, magic items embed the base in the name (resolved later).
    match lines.iter().position(|l| l.starts_with("Rarity:")) {
        Some(ridx) => match lines.get(ridx + 1) {
            Some(&name_line) => {
                let rare_or_unique = item.rarity == "Unique" || item.rarity == "Rare";
                if rare_or_unique && lines.get(ridx + 2).is_none() {
                    // Truncated Rare/Unique with no base-type line: fall back to the
                    // name line for both. (The reference's `except` branch used
                    // lines[0], but that is the "Item Class:" header — garbage as a
                    // display name.)
                    item.name = name_line.to_string();
                    item.base_type = name_line.to_string();
                } else {
                    item.name = name_line.to_string();
                    item.base_type = if rare_or_unique {
                        lines[ridx + 2].to_string()
                    } else {
                        // Magic (or anything else): base type = name placeholder, refined
                        // by `stats::base_name` in the gear path.
                        name_line.to_string()
                    };
                }
            }
            None => {
                item.name = lines[0].to_string();
                item.base_type = lines[0].to_string();
            }
        },
        None => {
            item.name = lines[0].to_string();
            item.base_type = lines[0].to_string();
        }
    }

    collect_stats(&lines, &mut item);
    Some(item)
}

/// Read one property-block or state-flag line into `props`. Keys match the whole text
/// before the colon, so modifier lines ("+197 to Evasion Rating", "Adds 4 to 51
/// Lightning Damage") never collide with properties.
fn parse_property(line: &str, p: &mut ItemProps) {
    match line {
        "Corrupted" => p.corrupted = true,
        "Mirrored" => p.mirrored = true,
        "Unidentified" => p.unidentified = true,
        "Sanctified" => p.sanctified = true,
        _ => {}
    }
    if let Some(c) = WAYSTONE_TIER_RE.captures(line) {
        p.waystone_tier = c[1].parse().ok();
    }
    let Some((key, value)) = line.split_once(':') else {
        return;
    };
    let int = || leading_number(value).map(|v| v as u32);
    match key {
        "Physical Damage" => p.phys_avg += average_hit(value),
        "Fire Damage" | "Cold Damage" | "Lightning Damage" => p.ele_avg += average_hit(value),
        "Chaos Damage" => p.chaos_avg += average_hit(value),
        "Attacks per Second" => p.aps = leading_number(value),
        "Critical Hit Chance" => p.crit = leading_number(value),
        "Armour" => p.armour = int(),
        "Evasion Rating" => p.evasion = int(),
        "Energy Shield" => p.energy_shield = int(),
        "Block chance" => p.block = int(),
        "Spirit" => p.spirit = int(),
        "Waystone Tier" => p.waystone_tier = int(),
        _ => {}
    }
}

/// `"120-222 (augmented)"` → 171.0: the mean of every `min-max` range on the line.
fn average_hit(value: &str) -> f64 {
    RANGE_RE
        .captures_iter(value)
        .filter_map(|c| Some((c[1].parse::<f64>().ok()? + c[2].parse::<f64>().ok()?) / 2.0))
        .sum()
}

/// `" 15.95% (augmented)"` → 15.95: the first token, `%` stripped.
fn leading_number(value: &str) -> Option<f64> {
    value.split_whitespace().next()?.trim_end_matches('%').parse().ok()
}

/// Walk the lines a second time collecting modifier lines, tracking the current
/// affix source/tier from any `{ … Modifier … }` annotation block.
fn collect_stats(lines: &[&str], item: &mut ParsedItem) {
    let mut current_tier: Option<u32> = None;
    let mut current_source = String::from("explicit");

    for line in lines {
        if METADATA_KEYWORDS.iter().any(|k| line.starts_with(k)) {
            continue;
        }
        if FLAG_LINES.contains(line) {
            continue;
        }
        if line.to_lowercase().contains("uses remaining") {
            continue;
        }
        if line.starts_with('{') && line.contains("Modifier") {
            let tag = line.to_lowercase();
            if tag.contains("implicit") {
                current_source = "implicit".into();
            } else if tag.contains("prefix")
                || tag.contains("suffix")
                || tag.contains("unique")
                || tag.contains("rune")
            {
                current_source = "explicit".into();
            } else if tag.contains("fractured") {
                current_source = "fractured".into();
            } else if tag.contains("enchant") {
                current_source = "enchant".into();
            }
            if let Some(c) = TIER_RE.captures(&tag) {
                current_tier = c[1].parse().ok();
            }
            item.affixes.extend(affix_header(line));
            continue;
        }
        // Skip remaining metadata-style `key: value` lines unless they are one of the
        // colon-bearing modifier forms (Grants Skill / Bonded / Adds).
        if line.contains(':') && !STAT_PREFIX_EXCEPTIONS.iter().any(|k| line.starts_with(k)) {
            continue;
        }
        item.stats.push(ItemStat {
            text: line.to_string(),
            tier: current_tier,
            source: current_source.clone(),
        });
        current_tier = None;
    }
}

/// The affix a prefix or suffix header describes (plan 0005 T3); `None` for implicit,
/// rune, unique and other headers.
fn affix_header(line: &str) -> Option<Affix> {
    let c = AFFIX_RE.captures(line)?;
    let source = match c.get(1).map(|m| m.as_str()) {
        None => Source::Regular,
        Some("Crafted") => Source::Crafted,
        Some("Desecrated") => Source::Desecrated,
        Some("Fractured") => Source::Fractured,
        Some(other) => Source::Other(other.to_string()),
    };
    Some(Affix {
        side: if &c[2] == "Prefix" { Side::Prefix } else { Side::Suffix },
        source,
        name: c.get(3).map(|m| m.as_str().to_string()),
        tier: c.get(4).and_then(|m| m.as_str().parse().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_currency_as_bulk() {
        let text = "Item Class: Stackable Currency\nRarity: Currency\nChaos Orb\n--------\nStack Size: 12/10\n--------\nReroll a Rare item's modifiers";
        let item = parse_item(text).expect("parses");
        assert!(item.is_bulk);
        assert_eq!(item.name, "Chaos Orb");
        assert_eq!(item.base_type, "Chaos Orb");
        assert_eq!(item.rarity, "Currency");
    }

    #[test]
    fn parses_rare_gear_with_base_and_stats() {
        let text = "Item Class: Body Armours\n\
            Rarity: Rare\n\
            Doom Shell\n\
            Vaal Regalia\n\
            --------\n\
            Energy Shield: 200\n\
            --------\n\
            Requirements:\n\
            Int: 159\n\
            --------\n\
            Item Level: 82\n\
            --------\n\
            +25 to maximum Life\n\
            +30% to Fire Resistance";
        let item = parse_item(text).expect("parses");
        assert!(!item.is_bulk);
        assert_eq!(item.rarity, "Rare");
        assert_eq!(item.name, "Doom Shell");
        assert_eq!(item.base_type, "Vaal Regalia");
        assert_eq!(item.ilvl, Some(82));
        let stat_texts: Vec<&str> = item.stats.iter().map(|s| s.text.as_str()).collect();
        assert!(stat_texts.contains(&"+25 to maximum Life"));
        assert!(stat_texts.contains(&"+30% to Fire Resistance"));
        // Energy Shield / Int / Requirements lines are metadata, not stats.
        assert!(!stat_texts.iter().any(|t| t.contains("Energy Shield")));
        assert!(!stat_texts.iter().any(|t| t.contains("Int:")));
    }

    #[test]
    fn empty_text_is_none() {
        assert!(parse_item("   \n  \n").is_none());
    }

    #[test]
    fn arbitrary_clipboard_text_is_none() {
        // Non-item text (e.g. a note left on the clipboard when no item was under the
        // cursor) has no "Item Class:" header — must be rejected, not priced.
        assert!(parse_item("lets do some research into this before any decisions").is_none());
        assert!(parse_item("https://example.com/foo?bar=baz").is_none());
    }

    // `fixtures/` holds real PoE2 clipboard copies, posted verbatim in public
    // Exiled-Exchange-2 bug reports (2024-12 to 2026-06). Expected DPS values are
    // average hit (min+max)/2 per damage line times attacks per second.

    fn approx(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-6)
    }

    #[test]
    fn weapon_properties_and_dps() {
        // Physical 120-222 + Lightning 2-49 at 1.20 APS.
        let p = parse_item(include_str!("fixtures/bow_torment_thirst.txt")).unwrap().props;
        assert!(approx(p.aps, 1.2));
        assert!(approx(p.crit, 5.0));
        assert!(approx(p.pdps(), 205.2));
        assert!(approx(p.edps(), 30.6));
        assert!(approx(p.dps(), 235.8));
        assert_eq!(p.armour, None);
    }

    #[test]
    fn total_dps_includes_chaos() {
        // Physical 12-15, Lightning 4-51, Chaos 41-69 at 1.20 APS.
        let p = parse_item(include_str!("fixtures/bow_victory_bane.txt")).unwrap().props;
        assert!(approx(p.pdps(), 16.2));
        assert!(approx(p.edps(), 33.0));
        assert!(approx(p.dps(), 115.2));
    }

    #[test]
    fn hybrid_shield_defences_and_block() {
        let p = parse_item(include_str!("fixtures/shield_arvils_wheel.txt")).unwrap().props;
        assert_eq!(
            (p.armour, p.evasion, p.energy_shield, p.block),
            (Some(16), Some(11), None, Some(36))
        );
        assert_eq!(p.dps(), None);
    }

    #[test]
    fn buckler_block_and_evasion() {
        let i = parse_item(include_str!("fixtures/buckler_doom_bastion.txt")).unwrap();
        assert_eq!((i.props.block, i.props.evasion, i.quality), (Some(20), Some(496), Some(20)));
    }

    #[test]
    fn sceptre_spirit() {
        let p = parse_item(include_str!("fixtures/sceptre_skull_song.txt")).unwrap().props;
        assert_eq!(p.spirit, Some(152));
    }

    #[test]
    fn corrupted_waystone_with_tier_from_base_line() {
        let i = parse_item(include_str!("fixtures/waystone_profane_bearings.txt")).unwrap();
        assert!(i.props.corrupted);
        assert!(!i.props.mirrored && !i.props.unidentified && !i.props.sanctified);
        assert_eq!(i.props.waystone_tier, Some(15));
        // The flag line is item state, not a modifier.
        assert!(!i.stats.iter().any(|s| s.text == "Corrupted"));
    }

    #[test]
    fn older_waystone_tier_property_line() {
        // Pre-0.3 copies carried the tier as a property line.
        let i = parse_item("Item Class: Waystones\nRarity: Normal\nWaystone\n--------\nWaystone Tier: 12")
            .unwrap();
        assert_eq!(i.props.waystone_tier, Some(12));
    }

    #[test]
    fn mirrored_unidentified_sanctified_flags() {
        // No real copy with these flags on hand: synthetic, in the clipboard's shape.
        let i = parse_item(
            "Item Class: Rings\nRarity: Rare\nDoom Coil\nGold Ring\n--------\nItem Level: 80\n\
             --------\nUnidentified\n--------\nMirrored\n--------\nSanctified",
        )
        .unwrap();
        assert!(i.props.unidentified && i.props.mirrored && i.props.sanctified);
        assert!(!i.props.corrupted);
        assert!(!i.stats.iter().any(|s| FLAG_LINES.contains(&s.text.as_str())));
    }

    #[test]
    fn affix_headers_keep_side_source_name_and_tier() {
        let i = parse_item(include_str!("fixtures/bow_torment_thirst.txt")).unwrap();
        let got: Vec<(Side, Source, Option<&str>, Option<u32>)> = i
            .affixes
            .iter()
            .map(|a| (a.side, a.source.clone(), a.name.as_deref(), a.tier))
            .collect();
        assert_eq!(
            got,
            [
                (Side::Prefix, Source::Regular, Some("Crackling"), Some(7)),
                (Side::Prefix, Source::Desecrated, Some("Mercenary's"), Some(5)),
                (Side::Prefix, Source::Regular, Some("Wicked"), Some(6)),
                (Side::Suffix, Source::Regular, Some("of the Sharpshooter"), Some(3)),
                (Side::Suffix, Source::Regular, Some("of the Remora"), Some(3)),
                (Side::Suffix, Source::Crafted, Some("of Ease"), Some(4)),
            ]
        );
    }

    #[test]
    fn affix_header_without_name_or_tier_and_with_an_unknown_word() {
        // No real copy of either on hand (plan 0005 T3 clarification): synthetic.
        let unrevealed = affix_header("{ Desecrated Suffix Modifier }").unwrap();
        assert_eq!(
            (unrevealed.side, unrevealed.source, unrevealed.name, unrevealed.tier),
            (Side::Suffix, Source::Desecrated, None, None)
        );
        let other = affix_header("{ Reforged Prefix Modifier \"Hale\" (Tier: 2) }").unwrap();
        assert_eq!(other.source, Source::Other("Reforged".into()));
        assert_eq!(affix_header("{ Implicit Modifier }"), None);
        assert_eq!(affix_header("{ Unique Modifier — Life }"), None);
    }

    #[test]
    fn plain_copy_has_no_affixes() {
        let i = parse_item(include_str!("fixtures/bow_victory_bane.txt")).unwrap();
        assert!(i.affixes.is_empty());
    }

    #[test]
    fn truncated_rare_falls_back_to_name_line() {
        // A Rare with no base-type line: name and base both fall back to the name
        // line (NOT lines[0], the "Item Class:" header the reference used).
        let item = parse_item("Item Class: Rings\nRarity: Rare\nDoom Coil").expect("parses");
        assert_eq!(item.name, "Doom Coil");
        assert_eq!(item.base_type, "Doom Coil");
    }
}
