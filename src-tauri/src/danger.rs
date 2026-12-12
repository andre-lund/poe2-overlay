//! Waystone danger-checker (plan T7, ADR-0005).
//!
//! When a price-check copies a **Waystone**, the hotkey path routes here instead of to
//! pricing: this analyzes the waystone's mods against a curated, build-agnostic ruleset
//! and emits a [`DangerReport`] for the overlay (event `price-check-danger`). Pure +
//! synchronous (no network, no GGG quota) so checking many waystones in a row is instant.
//!
//! The ruleset is grounded in the real PoE2 trade2 `data/stats` map-mod phrasings (mined
//! 2026-06-25), NOT PoE1 priors — PoE2 waystones have no reflect / no-regen / -max-res
//! mods; the lethal surface is curses, monster crit/damage/extra-element/projectiles,
//! reduced recovery, and a few status effects. Keyword matching ignores the rolled
//! numbers, so it is robust to value variation. Severities are deliberately simple data
//! to refine; combos escalate to `Deadly`.

use std::collections::HashSet;

use serde::Serialize;

use crate::trade::{display_name, ParsedItem};

/// How dangerous a waystone is overall (and per matched mod). `Ord` runs Safe < Caution
/// < Dangerous < Deadly so the report level is `max` of its flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DangerLevel {
    Safe,
    Caution,
    Dangerous,
    Deadly,
}

/// One matched danger (a mod that hit a rule, or an escalating combination).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DangerFlag {
    pub severity: DangerLevel,
    /// Short danger name, e.g. "Monster crit chance".
    pub label: String,
    /// The mod line that triggered it (empty for combos).
    pub matched: String,
    pub why: String,
}

/// The verdict for a waystone, handed to the overlay (`price-check-danger`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DangerReport {
    pub item: String,
    pub level: DangerLevel,
    pub flags: Vec<DangerFlag>,
    /// Mod lines no rule matched (plan 0004 T9): the overlay lists flagged mods only and
    /// names how many others there are.
    pub unflagged: usize,
}

/// A keyword rule: every keyword (lowercased substring) must be present in a mod line.
struct Rule {
    keywords: &'static [&'static str],
    severity: DangerLevel,
    label: &'static str,
    why: &'static str,
}

use DangerLevel::{Caution, Dangerous, Deadly};

/// Build-agnostic danger rules, keyed on real PoE2 waystone mod phrasings. Beneficial
/// mods ("Players have … more Recovery", "Monsters take increased Damage") match nothing.
const RULES: &[Rule] = &[
    // --- incoming damage amplifiers ---
    Rule { keywords: &["as extra chaos"], severity: Deadly, label: "Extra Chaos damage",
        why: "Monsters add Chaos to every hit — it bypasses Energy Shield and is hard to resist" },
    Rule { keywords: &["as extra fire"], severity: Dangerous, label: "Extra Fire damage",
        why: "Monsters add Fire damage to every hit" },
    Rule { keywords: &["as extra cold"], severity: Dangerous, label: "Extra Cold damage",
        why: "Monsters add Cold damage to every hit" },
    Rule { keywords: &["as extra lightning"], severity: Dangerous, label: "Extra Lightning damage",
        why: "Monsters add Lightning damage to every hit" },
    Rule { keywords: &["monsters deal", "increased damage"], severity: Dangerous, label: "Monsters deal more damage",
        why: "Higher incoming damage across the board" },
    Rule { keywords: &["increased monster damage"], severity: Dangerous, label: "Monsters deal more damage",
        why: "Higher incoming damage across the board" },
    Rule { keywords: &["monster damage penetrates"], severity: Dangerous, label: "Resistance penetration",
        why: "Monster hits ignore part of your elemental resistances" },
    Rule { keywords: &["maximum player resistances"], severity: Dangerous, label: "Lowered maximum resistances",
        why: "Your resistance cap drops — every elemental hit lands harder" },
    Rule { keywords: &["additional projectiles"], severity: Dangerous, label: "Extra projectiles",
        why: "Overlapping projectile hits can burst you down" },
    Rule { keywords: &["increased critical hit chance"], severity: Dangerous, label: "Monster crit chance",
        why: "Monsters crit far more often — sudden spikes" },
    Rule { keywords: &["critical damage bonus"], severity: Dangerous, label: "Monster crit damage",
        why: "Monster crits hit much harder" },
    Rule { keywords: &["attack, cast and movement speed"], severity: Dangerous, label: "Monster speed",
        why: "Faster attacks, casts and movement — harder to avoid" },
    Rule { keywords: &["increased monster attack speed"], severity: Caution, label: "Monster attack speed",
        why: "Monsters attack faster" },
    Rule { keywords: &["increased monster cast speed"], severity: Caution, label: "Monster cast speed",
        why: "Monsters cast faster" },
    Rule { keywords: &["increased monster movement speed"], severity: Caution, label: "Monster movement speed",
        why: "Monsters close distance faster — harder to kite" },
    // --- defensive/sustain debuffs on the player ---
    Rule { keywords: &["less recovery rate"], severity: Dangerous, label: "Reduced recovery",
        why: "Your Life/ES recovery is cut — sustain fails against spike damage" },
    Rule { keywords: &["cursed with elemental weakness"], severity: Dangerous, label: "Elemental Weakness curse",
        why: "Lowers your elemental resistances" },
    Rule { keywords: &["marked for death"], severity: Dangerous, label: "Mark for Death",
        why: "Amplified damage taken after killing a Rare/Unique — can chain-kill you" },
    Rule { keywords: &["delirious"], severity: Dangerous, label: "Delirium",
        why: "Tougher, deadlier Delirium monsters in the area" },
    Rule { keywords: &["deal no damage"], severity: Dangerous, label: "Periodic no-damage",
        why: "You deal no damage 3 of every 10 seconds — you take hits unable to fight back" },
    Rule { keywords: &["cursed with temporal chains"], severity: Caution, label: "Temporal Chains curse",
        why: "Slows your actions, recovery and flask effects" },
    Rule { keywords: &["cursed with enfeeble"], severity: Caution, label: "Enfeeble curse",
        why: "Reduces your damage and accuracy" },
    Rule { keywords: &["reduced flask charges"], severity: Caution, label: "Reduced flask charges",
        why: "Less flask sustain through the map" },
    Rule { keywords: &["less maximum life"], severity: Dangerous, label: "Less maximum Life and Energy Shield",
        why: "Your Life and Energy Shield pools shrink — every hit takes a larger share" },
    Rule { keywords: &["less armour, evasion and energy shield"], severity: Dangerous, label: "Less defences",
        why: "Your Armour, Evasion and Energy Shield are cut" },
    Rule { keywords: &["less cooldown recovery"], severity: Caution, label: "Slower cooldowns",
        why: "Your skills and defensive cooldowns come back slower" },
    Rule { keywords: &["less movement and skill speed"], severity: Caution, label: "Slowed by using skills",
        why: "Each skill you use slows your movement and skills for a while" },
    // --- empowered rares and bosses ---
    Rule { keywords: &["eat the souls"], severity: Dangerous, label: "Soul-eating rares",
        why: "Rare monsters grow faster and stronger with every monster that dies near them" },
    Rule { keywords: &["additional modifier"], severity: Caution, label: "Extra monster modifiers",
        why: "Rares or bosses carry more modifiers — less predictable fights" },
    Rule { keywords: &["additional rare modifier"], severity: Caution, label: "Extra monster modifiers",
        why: "Rares or bosses carry more modifiers — less predictable fights" },
    // --- status effects / control ---
    Rule { keywords: &["poison on hit"], severity: Caution, label: "Poison on hit",
        why: "Stacking Chaos damage-over-time" },
    Rule { keywords: &["bleeding on hit"], severity: Caution, label: "Bleed on hit",
        why: "Physical damage-over-time, worse while moving" },
    Rule { keywords: &["steal", "charges"], severity: Caution, label: "Charge steal",
        why: "Strips your Power/Frenzy/Endurance charges mid-fight" },
    Rule { keywords: &["break armour"], severity: Caution, label: "Armour break",
        why: "Armour builds lose mitigation as the fight goes on" },
    Rule { keywords: &["grasping vine"], severity: Caution, label: "Grasping Vines",
        why: "Roots/slows you in melee range" },
    Rule { keywords: &["flammability"], severity: Caution, label: "Flammability",
        why: "Increases the Fire damage you take" },
    Rule { keywords: &["shock chance"], severity: Caution, label: "Shock",
        why: "Shock increases the damage you take" },
    Rule { keywords: &["freeze buildup"], severity: Caution, label: "Freeze",
        why: "Freeze can lock you in place" },
    Rule { keywords: &["stun buildup"], severity: Caution, label: "Stun",
        why: "Raises stun-lock risk" },
    Rule { keywords: &["elemental ailment application"], severity: Caution, label: "Monster ailments",
        why: "Monsters ignite, chill, freeze and shock you more easily" },
    // --- ground effects ---
    Rule { keywords: &["shocked ground"], severity: Dangerous, label: "Shocked ground",
        why: "Standing on it increases the damage you take" },
    Rule { keywords: &["ignited ground"], severity: Caution, label: "Ignited ground",
        why: "Burning patches deal Fire damage over time" },
    Rule { keywords: &["chilled ground"], severity: Caution, label: "Chilled ground",
        why: "Slows you while you stand on it" },
    Rule { keywords: &["mana siphoning ground"], severity: Caution, label: "Mana siphoning ground",
        why: "Drains your Mana while you stand on it" },
    Rule { keywords: &["increased accuracy"], severity: Caution, label: "Monster accuracy",
        why: "Monsters miss you less often" },
    Rule { keywords: &["increased area of effect"], severity: Caution, label: "Monster AoE",
        why: "Larger monster hit areas — harder to dodge" },
];

/// True if the item is a Waystone (the only class the danger-checker handles; tablets and
/// other map devices are out of scope for T7).
pub fn is_waystone(item: &ParsedItem) -> bool {
    item.item_class == "Waystones"
}

/// Analyze a waystone's mods into a [`DangerReport`]. Each mod is matched against every
/// rule; then a couple of combinations escalate to `Deadly`. A waystone with no matching
/// mods is `Safe`.
pub fn analyze(item: &ParsedItem) -> DangerReport {
    let mut flags: Vec<DangerFlag> = Vec::new();
    let mut unflagged = 0;
    // The parser's stat list also holds the name and base-type lines and the copy's
    // description ("Can be used in a Map Device …"); they are not mods.
    let mods = item.stats.iter().filter(|s| {
        s.text != item.name && s.text != item.base_type && !s.text.starts_with("Can be used in")
    });
    for stat in mods {
        let lower = stat.text.to_lowercase();
        let before = flags.len();
        for rule in RULES {
            if rule.keywords.iter().all(|k| lower.contains(k)) {
                flags.push(DangerFlag {
                    severity: rule.severity,
                    label: rule.label.to_string(),
                    matched: stat.text.clone(),
                    why: rule.why.to_string(),
                });
            }
        }
        if flags.len() == before {
            unflagged += 1;
        }
    }

    // Combinations that are worse than their parts. Evaluate against the matched labels
    // in a scope so the immutable borrow ends before we push the combo flags.
    let (crit_combo, sustain_combo) = {
        let labels: HashSet<&str> = flags.iter().map(|f| f.label.as_str()).collect();
        // Only the incoming-damage-amplifier flags ("Extra <Element> damage") count here —
        // NOT "Extra projectiles" (more hits, not a damage multiplier), which would otherwise
        // false-escalate reduced-recovery + extra-projectiles to Deadly.
        let has_extra_element = flags
            .iter()
            .any(|f| f.label.starts_with("Extra ") && f.label.ends_with(" damage"));
        (
            labels.contains("Monster crit chance") && labels.contains("Monster crit damage"),
            labels.contains("Reduced recovery")
                && (labels.contains("Monsters deal more damage") || has_extra_element),
        )
    };
    if crit_combo {
        flags.push(DangerFlag {
            severity: Deadly,
            label: "Combo: crit chance + crit damage".to_string(),
            matched: String::new(),
            why: "Monsters crit often AND hit hard — strong one-shot potential".to_string(),
        });
    }
    if sustain_combo {
        flags.push(DangerFlag {
            severity: Deadly,
            label: "Combo: no sustain + amplified damage".to_string(),
            matched: String::new(),
            why: "Your recovery is cut while incoming damage is amplified".to_string(),
        });
    }

    let level = flags
        .iter()
        .map(|f| f.severity)
        .max()
        .unwrap_or(DangerLevel::Safe);

    DangerReport {
        item: display_name(item),
        level,
        flags,
        unflagged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trade::parse_item;

    fn waystone(mods: &str) -> ParsedItem {
        parse_item(&format!(
            "Item Class: Waystones\nRarity: Rare\nDread Core\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nItem Quantity: +40% (augmented)\n--------\n{mods}"
        ))
        .unwrap()
    }

    #[test]
    fn a_real_waystone_counts_only_its_mod_lines() {
        // The copy's description line ("Can be used in a Map Device …") is not a mod.
        let item = parse_item(include_str!("trade/fixtures/waystone_profane_bearings.txt")).unwrap();
        let r = analyze(&item);
        let flagged: HashSet<&str> = r
            .flags
            .iter()
            .filter(|f| !f.matched.is_empty())
            .map(|f| f.matched.as_str())
            .collect();
        assert_eq!(flagged.len() + r.unflagged, 7);
    }

    #[test]
    fn counts_the_mods_no_rule_flagged() {
        // Plan 0004 T9: the overlay lists flagged mods only, with a count of the rest.
        let r = analyze(&waystone(
            "Monsters have 260% increased Critical Hit Chance\n\
             32% increased Rarity of Items found in this Area\n\
             Area contains 2 additional packs of Undead",
        ));
        assert_eq!((r.flags.len(), r.unflagged), (1, 2));

        let safe = analyze(&waystone(
            "32% increased Rarity of Items found in this Area\n\
             Area contains 2 additional packs of Undead",
        ));
        assert_eq!((safe.level, safe.flags.len(), safe.unflagged), (DangerLevel::Safe, 0, 2));
    }

    #[test]
    fn flags_alternate_damage_penetration_and_ground_phrasings() {
        let r = analyze(&waystone(
            "25% increased Monster Damage\n\
             Monster Damage Penetrates 15% Elemental Resistances\n\
             -5% maximum Player Resistances\n\
             Area has patches of Shocked Ground\n\
             20% increased Monster Movement Speed",
        ));
        let labels: Vec<&str> = r.flags.iter().map(|f| f.label.as_str()).collect();
        for want in [
            "Monsters deal more damage",
            "Resistance penetration",
            "Lowered maximum resistances",
            "Shocked ground",
            "Monster movement speed",
        ] {
            assert!(labels.contains(&want), "missing {want}: {labels:?}");
        }
        assert_eq!(r.level, DangerLevel::Dangerous);
    }

    #[test]
    fn flags_player_penalties_and_empowered_rares() {
        // 1.0 stat data lists these as "Players have #% more …"; a waystone rolls them
        // negative, which the game shows as "less".
        let r = analyze(&waystone(
            "Players have 12% less maximum Life and Energy Shield\n\
             Players have 20% less Armour, Evasion and Energy Shield\n\
             Players have 30% less Cooldown Recovery Rate\n\
             Players have 3% less Movement and Skill Speed for each time they've used a Skill Recently\n\
             Natural Rare Monsters in Area Eat the Souls of slain Monsters in their Presence\n\
             Rare Monsters have 1 additional Modifier\n\
             Unique Monsters have 1 additional Rare Modifier\n\
             Players have 20% more Cooldown Recovery Rate",
        ));
        assert_eq!((r.flags.len(), r.unflagged), (7, 1));
        assert_eq!(r.level, DangerLevel::Dangerous);
    }

    /// Ruleset coverage report against the live trade2 stat data. Run after a patch:
    /// `cargo test rule_coverage -- --ignored --nocapture`. Prints every area/monster/
    /// player stat phrasing no rule matches, so new hostile waystone mods stand out.
    /// Most unmatched lines are harmless (rewards, league content); read, don't assert.
    #[test]
    #[ignore = "hits the live GGG trade2 data/stats endpoint"]
    fn rule_coverage_against_live_stats() {
        let body: serde_json::Value = tauri::async_runtime::block_on(async {
            reqwest::Client::builder()
                .user_agent("Mozilla/5.0 (X11; Linux x86_64) poe2-overlay/0.1")
                .build()
                .unwrap()
                .get("https://www.pathofexile.com/api/trade2/data/stats")
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap()
        });
        let mut unmatched: Vec<String> = body["result"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["id"] == "explicit")
            .flat_map(|g| g["entries"].as_array().unwrap().iter())
            .filter_map(|e| e["text"].as_str())
            .map(|t| t.replace('\n', " / "))
            .filter(|t| {
                let l = t.to_lowercase();
                ["monster", "player", "area has", "area is"].iter().any(|k| l.contains(k))
                    && !RULES.iter().any(|r| r.keywords.iter().all(|k| l.contains(k)))
            })
            .collect();
        unmatched.sort();
        unmatched.dedup();
        assert!(!unmatched.is_empty(), "stat data came back empty");
        eprintln!("{} phrasings match no danger rule:", unmatched.len());
        for t in &unmatched {
            eprintln!("  {t}");
        }
    }

    #[test]
    fn detects_waystone() {
        assert!(is_waystone(&waystone("Monsters deal 30% increased Damage")));
    }

    #[test]
    fn clean_waystone_is_safe() {
        // Beneficial / neutral mods must not flag.
        let r = analyze(&waystone(
            "Players have 20% more Recovery Rate of Life, Mana and Energy Shield\nMonsters take 40% increased Damage",
        ));
        assert_eq!(r.level, DangerLevel::Safe);
        assert!(r.flags.is_empty());
    }

    #[test]
    fn flags_extra_chaos_as_deadly() {
        let r = analyze(&waystone("Monsters deal 15% of Damage as Extra Chaos"));
        assert_eq!(r.level, DangerLevel::Deadly);
        assert!(r.flags.iter().any(|f| f.label == "Extra Chaos damage"));
    }

    #[test]
    fn crit_combo_escalates_to_deadly() {
        let r = analyze(&waystone(
            "Monsters have 200% increased Critical Hit Chance\nMonsters have 30% Critical Damage Bonus",
        ));
        assert_eq!(r.level, DangerLevel::Deadly);
        assert!(r.flags.iter().any(|f| f.label.starts_with("Combo:")));
    }

    #[test]
    fn recovery_plus_projectiles_stays_dangerous() {
        // Extra projectiles is more hits, not a damage amplifier — it must NOT trigger the
        // "no sustain + amplified damage" Deadly combo (label-prefix collision regression).
        let r = analyze(&waystone(
            "Players have 30% less Recovery Rate of Life and Energy Shield\nMonsters fire 2 additional Projectiles",
        ));
        assert_eq!(r.level, DangerLevel::Dangerous);
        assert!(!r.flags.iter().any(|f| f.label.starts_with("Combo:")));
    }

    #[test]
    fn recovery_plus_extra_cold_still_deadly() {
        // The legitimate combo must still escalate.
        let r = analyze(&waystone(
            "Players have 30% less Recovery Rate of Life and Energy Shield\nMonsters deal 12% of Damage as Extra Cold",
        ));
        assert_eq!(r.level, DangerLevel::Deadly);
        assert!(r.flags.iter().any(|f| f.label.starts_with("Combo:")));
    }

    #[test]
    fn curses_and_recovery_flag_at_expected_severity() {
        let r = analyze(&waystone(
            "Players are periodically Cursed with Temporal Chains\nPlayers have 19% less Recovery Rate of Life and Energy Shield",
        ));
        // Temporal Chains is Caution, reduced recovery is Dangerous -> overall Dangerous.
        assert_eq!(r.level, DangerLevel::Dangerous);
        assert!(r.flags.iter().any(|f| f.label == "Reduced recovery"));
        assert!(r.flags.iter().any(|f| f.label == "Temporal Chains curse"));
    }
}
