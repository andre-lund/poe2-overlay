//! GGG trade2 gear pricing — search + fetch.
//!
//! Reimplements PathofTrading's `fetch_real_price` gear path (GPLv3, technique
//! reference only — ADR-0001): turn the parsed item into trade2 stat + base-property
//! filters, POST `/api/trade2/search/poe2/<league>`, then GET `/api/trade2/fetch/`
//! for the cheapest listings — recording the `X-Rate-Limit` headers on both calls so
//! the next check self-throttles before GGG IP-bans us.

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::stats::{base_name, StatMapper, StatMatch};
use super::{
    display_name, BaseProp, CacheSnapshot, ItemStat, Listing, ParsedItem, ParsedStat, PriceResult,
    PriceStatus, RateLimit,
};

const SEARCH_BASE: &str = "https://www.pathofexile.com/api/trade2/search/poe2/";
const FETCH_BASE: &str = "https://www.pathofexile.com/api/trade2/fetch/";

/// Map a PoE2 item class to its trade2 category id (`""` → no mapping).
fn category_for(class: &str) -> Option<&'static str> {
    Some(match class {
        "Gloves" => "armour.gloves",
        "Body Armours" => "armour.chest",
        "Helmets" => "armour.helmet",
        "Boots" => "armour.boots",
        "Amulets" => "accessory.amulet",
        "Rings" => "accessory.ring",
        "Belts" => "accessory.belt",
        "Quivers" => "armour.quiver",
        "Shields" => "armour.shield",
        "Foci" | "Focus" => "armour.focus",
        "Bucklers" | "Buckler" => "armour.buckler",
        "Bows" => "weapon.bow",
        "Crossbows" => "weapon.crossbow",
        "Wands" => "weapon.wand",
        "Sceptres" => "weapon.sceptre",
        "Staves" => "weapon.staff",
        "Two Hand Maces" => "weapon.twomace",
        "Two Hand Swords" => "weapon.twosword",
        "Two Hand Axes" => "weapon.twoaxe",
        "One Hand Maces" => "weapon.onemace",
        "One Hand Swords" => "weapon.onesword",
        "One Hand Axes" => "weapon.oneaxe",
        "Claws" => "weapon.claw",
        "Daggers" => "weapon.dagger",
        "Spears" => "weapon.spear",
        "Flails" => "weapon.flail",
        "Quarterstaves" => "weapon.warstaff",
        "Talismans" | "Talisman" => "weapon.talisman",
        "Fishing Rods" => "weapon.rod",
        "Life Flasks" => "flask.life",
        "Mana Flasks" => "flask.mana",
        "Charms" | "Charm" => "flask.charm",
        "Jewels" => "jewel",
        "Skill Gems" => "gem.activegem",
        "Support Gems" => "gem.supportgem",
        "Meta Gems" => "gem.metagem",
        "Waystones" => "map.waystone",
        "Tablet" | "Tablets" => "map.tablet",
        "Map Fragments" => "map.fragment",
        "Expedition Logbooks" => "map.logbook",
        "Breachstones" => "map.breachstone",
        "Trial Coins" => "map.barya",
        "Pinnacle Keys" => "map.bosskey",
        "Inscribed Ultimatum" => "map.ultimatum",
        "Relics" => "sanctum.relic",
        _ => return None,
    })
}

/// Price gear/waystones via the trade2 auction. Builds the stat + base-property
/// filters from the parsed item, then runs the query. Always returns a renderable
/// result; network/quota failures become an `Empty`/`Error`/`RateLimited` status.
pub async fn price_gear(
    client: &reqwest::Client,
    league: &str,
    item: &ParsedItem,
    snapshot: &CacheSnapshot,
    rate: &Mutex<RateLimit>,
) -> PriceResult {
    let cat_id = category_for(&item.item_class).unwrap_or("");
    let is_equip = cat_id.starts_with("armour.") || cat_id.starts_with("weapon.");

    // Base type for non-Unique/non-Rare items was deferred from the parser (it needs
    // the item-type list). Covers Magic affixes AND the Normal-rarity "Superior "
    // quality prefix — faithful to the reference's else branch. base_name falls back to
    // the verbatim name line when nothing matches, so plain white items are unaffected.
    let base_type = if item.rarity == "Unique" || item.rarity == "Rare" {
        item.base_type.clone()
    } else {
        base_name(&snapshot.items, &item.name)
    };

    let mapper = StatMapper::new(&snapshot.stats);
    let parsed_stats = build_parsed_stats(&mapper, item, is_equip);
    let base_properties = build_base_properties(item, &base_type);

    run_gear_query(
        client,
        league,
        display_name(item),
        parsed_stats,
        base_properties,
        snapshot,
        rate,
    )
    .await
}

/// Run a trade2 search+fetch from already-built stat + base-property filters — the
/// shared core of `price_gear` and the T5 requery command (which supplies the user's
/// edited filters). Records the `X-Rate-Limit` headers on both calls.
#[allow(clippy::too_many_arguments)]
pub async fn run_gear_query(
    client: &reqwest::Client,
    league: &str,
    name: String,
    parsed_stats: Vec<ParsedStat>,
    base_properties: Vec<BaseProp>,
    snapshot: &CacheSnapshot,
    rate: &Mutex<RateLimit>,
) -> PriceResult {
    let query = build_query(&parsed_stats, &base_properties);

    // --- search ---
    let search_url = format!("{SEARCH_BASE}{}", urlencoding::encode(league));
    let resp = match client.post(&search_url).json(&query).send().await {
        Ok(r) => r,
        Err(e) => {
            return result(
                &name,
                league,
                PriceStatus::Error,
                Some(format!("Search failed: {e}")),
                Vec::new(),
                parsed_stats,
                base_properties,
                snapshot,
            )
        }
    };
    rate.lock().unwrap_or_else(|e| e.into_inner()).apply_headers(resp.headers());

    let status = resp.status();
    if status.as_u16() == 429 {
        // Arm the lockout to GGG's actual Retry-After penalty, not just the
        // window/limit estimate, so the next check waits it out (ADR-0004 IP-ban safety).
        let retry = retry_after_secs(&resp);
        rate.lock().unwrap_or_else(|e| e.into_inner()).arm_secs(retry);
        return result(
            &name,
            league,
            PriceStatus::RateLimited,
            Some(format!("Rate limit exceeded — try again in {retry}s")),
            Vec::new(),
            parsed_stats,
            base_properties,
            snapshot,
        );
    }
    if status.as_u16() == 400 {
        return result(
            &name,
            league,
            PriceStatus::Error,
            Some("Invalid search (check base type)".into()),
            Vec::new(),
            parsed_stats,
            base_properties,
            snapshot,
        );
    }
    if !status.is_success() {
        return result(
            &name,
            league,
            PriceStatus::Error,
            Some(format!("Search error {}", status.as_u16())),
            Vec::new(),
            parsed_stats,
            base_properties,
            snapshot,
        );
    }

    let data: Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => {
            return result(
                &name,
                league,
                PriceStatus::Error,
                Some(format!("Bad search response: {e}")),
                Vec::new(),
                parsed_stats,
                base_properties,
                snapshot,
            )
        }
    };

    let result_ids: Vec<String> = data
        .get("result")
        .and_then(|r| r.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let query_id = data.get("id").and_then(|v| v.as_str()).unwrap_or_default();
    let total = data.get("total").and_then(|v| v.as_u64());

    if result_ids.is_empty() {
        return result(
            &name,
            league,
            PriceStatus::Empty,
            Some("No matching listings".into()),
            Vec::new(),
            parsed_stats,
            base_properties,
            snapshot,
        );
    }

    // --- fetch (cheapest 10) ---
    let batch = result_ids[..result_ids.len().min(10)].join(",");
    let fetch_url = format!("{FETCH_BASE}{batch}");
    let resp = match client
        .get(&fetch_url)
        .query(&[("query", query_id)])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return result(
                &name,
                league,
                PriceStatus::Error,
                Some(format!("Fetch failed: {e}")),
                Vec::new(),
                parsed_stats,
                base_properties,
                snapshot,
            )
        }
    };
    rate.lock().unwrap_or_else(|e| e.into_inner()).apply_headers(resp.headers());

    if resp.status().as_u16() == 429 {
        let retry = retry_after_secs(&resp);
        rate.lock().unwrap_or_else(|e| e.into_inner()).arm_secs(retry);
        return result(
            &name,
            league,
            PriceStatus::RateLimited,
            Some(format!("Fetch limit exceeded — wait {retry}s")),
            Vec::new(),
            parsed_stats,
            base_properties,
            snapshot,
        );
    }

    let listings = match resp.json::<Value>().await {
        Ok(body) => normalize_listings(&body, &snapshot.rates),
        Err(_) => Vec::new(),
    };

    let status = if listings.is_empty() {
        PriceStatus::Empty
    } else {
        PriceStatus::Success
    };
    let message = listings.is_empty().then(|| "No priced listings".to_string());
    let verdict = super::verdict::verdict(&listings, snapshot.divine());
    let mut res = result(
        &name,
        league,
        status,
        message,
        listings,
        parsed_stats,
        base_properties,
        snapshot,
    );
    res.total = total;
    res.verdict = verdict;
    res
}

/// Map every modifier line to its trade2 stat filter, preferring pseudo aggregates.
///
/// Each resistance stays per-element: a "+38% to Lightning Resistance" line maps to
/// `pseudo.pseudo_total_lightning_resistance`, not a combined "total Elemental
/// Resistance". The reference collapses fire/cold/lightning into one elemental-total
/// pseudo, but that hides the item's actual mods and searches a far broader, cheaper
/// pool (dragging the shown price down to a near-worthless lower bound). Per-element
/// filters match items genuinely like the copied one, so both the display and the
/// price are accurate. `find_trade_id(allow_pseudo = true)` already resolves each
/// resistance (single, or "to all Elemental Resistances") to its own pseudo id.
fn build_parsed_stats(mapper: &StatMapper, item: &ParsedItem, is_equip: bool) -> Vec<ParsedStat> {
    // A weapon's total DPS filter already prices its local damage mods: their rows
    // stay, toggled off, so the search does not count them twice.
    let dps_covers = item.props.dps().is_some();
    let mut out: Vec<ParsedStat> = Vec::new();
    for stat in &item.stats {
        let source = Some(stat.source.as_str());
        if let Some(res) = mapper.find_trade_id(&stat.text, is_equip, source, true) {
            let mut ps = parsed_stat(stat, res);
            ps.active = !(dps_covers && is_local_damage(&stat.text));
            out.push(ps);
        }
    }
    out
}

/// A weapon mod that feeds the weapon's DPS: flat added damage, increased Physical
/// Damage, increased Attack Speed. A trailing source tag such as `(rune)` is ignored;
/// `... Damage to Attacks` (the non-weapon form) does not match.
fn is_local_damage(text: &str) -> bool {
    let t = text.trim_end();
    let t = match t.rsplit_once(" (") {
        Some((head, tag))
            if tag
                .strip_suffix(')')
                .is_some_and(|w| w.chars().all(|c| c.is_ascii_alphabetic())) =>
        {
            head
        }
        _ => t,
    };
    (t.starts_with("Adds ") && t.ends_with(" Damage"))
        || t.ends_with("% increased Physical Damage")
        || t.ends_with("% increased Attack Speed")
}

/// Build a [`ParsedStat`] from a resolved [`StatMatch`]: seed the search bound (80% of the
/// roll, or the full value for flat/granted lines) on the min side — or the max side when
/// the value is negative (a reduced/less mod).
fn parsed_stat(stat: &ItemStat, res: StatMatch) -> ParsedStat {
    let is_neg = res.is_negative || res.value.is_some_and(|v| v < 0.0);
    let cval = weighted_bound(&stat.text, res.value);
    ParsedStat {
        id: res.id,
        text: stat.text.clone(),
        tier: stat.tier,
        value: res.value,
        min: if is_neg { String::new() } else { cval.clone() },
        max: if is_neg { cval } else { String::new() },
        active: true,
    }
}

/// Seed bound for a stat filter: 80% of the rolled value, but the full value for
/// granted-skill / flat-added lines. Empty when the line carries no number.
fn weighted_bound(line: &str, value: Option<f64>) -> String {
    match value {
        None => String::new(),
        Some(v) => {
            let full = line.contains("Grants Skill:")
                || line.contains("Bonded:")
                || line.contains("Adds");
            let mult = if full { 1.0 } else { 0.8 };
            format!("{}", (v * mult).round() as i64)
        }
    }
}

/// Build the toggleable base-property list with the reference's default active flags.
fn build_base_properties(item: &ParsedItem, base_type: &str) -> Vec<BaseProp> {
    let is_magic_rare = item.rarity == "Magic" || item.rarity == "Rare";
    // Only emit a base-property filter when it carries a real value. A blank class/
    // rarity/base (the parser couldn't resolve it) would otherwise show as an unlabeled
    // checkbox — and a blank *active* base type makes the trade2 search 400 ("Invalid
    // search (check base type)"), so an empty value must never default to active.
    let mut props: Vec<BaseProp> = Vec::new();
    if !item.item_class.trim().is_empty() {
        props.push(option_prop("class", &item.item_class, &item.item_class, is_magic_rare));
    }
    if !item.rarity.trim().is_empty() {
        props.push(option_prop("rarity", &item.rarity, &item.rarity, false));
    }
    if !base_type.trim().is_empty() {
        // On for everything but Magic (the reference kept Rares off, but searching
        // all bases of a class drags the price floor far below same-base listings).
        props.push(option_prop("base", base_type, base_type, item.rarity != "Magic"));
    }
    if item.rarity == "Unique" && !item.name.trim().is_empty() {
        props.push(option_prop("name", &item.name, &item.name, true));
    }
    if let Some(ilvl) = item.ilvl {
        props.push(min_prop("ilvl", format!("iLvl {ilvl}"), ilvl, false));
    }
    if let Some(gl) = item.gem_level {
        props.push(min_prop("gemLevel", format!("Level {gl}"), gl, true));
    }
    if let Some(q) = item.quality {
        props.push(min_prop("quality", format!("+{q}% Quality"), q, false));
    }
    if let Some(s) = item.sockets {
        let is_gem = item.item_class == "Skill Gems" || item.item_class == "Support Gems";
        let id = if is_gem { "gem_sockets" } else { "sockets" };
        props.push(min_prop(id, format!("{s} Sockets"), s, false));
    }
    props.extend(property_filters(item));
    props
}

/// Seed bound for a property filter: 90% of the item's (normalized) value.
const PROP_BOUND: f64 = 0.9;

/// Property filters (plan 0003 T4): weapon DPS, defences, block, spirit, waystone
/// tier and item-state flags. Defaults: total DPS on (its local damage mods go off in
/// `build_parsed_stats`), the DPS split and defences off since the stat rows already
/// price defence mods, a corrupted item compared only with corrupted ones, the
/// waystone tier pinned.
fn property_filters(item: &ParsedItem) -> Vec<BaseProp> {
    let p = &item.props;
    let q20 = quality20_factor(item);
    let note = |scaled: bool| if scaled { " (at 20% quality)" } else { "" };
    let mut out = Vec::new();

    if let Some(dps) = p.dps() {
        let pdps = p.pdps().unwrap_or(0.0);
        let scaled = q20 != 1.0 && pdps > 0.0;
        let total = dps + pdps * (q20 - 1.0);
        out.push(range_prop("dps", format!("Total DPS {total:.0}{}", note(scaled)), total, true));
        if pdps > 0.0 {
            let v = pdps * q20;
            out.push(range_prop("pdps", format!("Physical DPS {v:.0}{}", note(scaled)), v, false));
        }
        if let Some(edps) = p.edps() {
            out.push(range_prop("edps", format!("Elemental DPS {edps:.0}"), edps, false));
        }
    }
    for (id, label, v) in [
        ("ar", "Armour", p.armour),
        ("ev", "Evasion", p.evasion),
        ("es", "Energy Shield", p.energy_shield),
    ] {
        if let Some(v) = v {
            let v = f64::from(v) * q20;
            out.push(range_prop(id, format!("{label} {v:.0}{}", note(q20 != 1.0)), v, false));
        }
    }
    if let Some(b) = p.block {
        out.push(range_prop("block", format!("Block chance {b}%"), f64::from(b), false));
    }
    if let Some(s) = p.spirit {
        out.push(range_prop("spirit", format!("Spirit {s}"), f64::from(s), false));
    }
    if let Some(t) = p.waystone_tier {
        // The base type (`Waystone (Tier N)`) pins the tier too, but a Magic item
        // searches without its base.
        let mut tier = min_prop("map_tier", format!("Tier {t}"), t, true);
        tier.max = t.to_string();
        out.push(tier);
    }
    for (on, id, text, value, active) in [
        (p.corrupted, "corrupted", "Corrupted", "true", true),
        (p.mirrored, "mirrored", "Mirrored", "true", false),
        (p.sanctified, "sanctified", "Sanctified", "true", false),
        (p.unidentified, "identified", "Unidentified", "false", false),
    ] {
        if on {
            out.push(option_prop(id, text, value, active));
        }
    }
    out
}

/// trade2 indexes pDPS, armour, evasion and energy shield as if an uncorrupted item
/// were at 20% quality: displayed x 1.2 / (1 + q/100), a multiplier separate from
/// local increased mods (live check, 2026-12-09). Corrupted items are indexed as
/// displayed. Elemental damage, block and spirit are not scaled.
fn quality20_factor(item: &ParsedItem) -> f64 {
    let q = f64::from(item.quality.unwrap_or(0));
    if item.props.corrupted || q >= 20.0 {
        1.0
    } else {
        120.0 / (100.0 + q)
    }
}

/// A type or flag prop: the query sends `value` as the option, no range.
fn option_prop(id: &str, text: &str, value: &str, active: bool) -> BaseProp {
    BaseProp {
        id: id.into(),
        text: text.into(),
        value: value.into(),
        min: String::new(),
        max: String::new(),
        active,
    }
}

/// A whole-number prop whose min is seeded with the item's own value (ilvl, quality,
/// gem level, sockets, waystone tier).
fn min_prop(id: &str, text: String, value: u32, active: bool) -> BaseProp {
    BaseProp {
        id: id.into(),
        text,
        value: value.to_string(),
        min: value.to_string(),
        max: String::new(),
        active,
    }
}

/// A measured prop (DPS, defences, block, spirit) seeded at [`PROP_BOUND`] of its value.
fn range_prop(id: &str, text: String, value: f64, active: bool) -> BaseProp {
    BaseProp {
        id: id.into(),
        text,
        value: super::round2(value).to_string(),
        min: ((value * PROP_BOUND).round() as i64).to_string(),
        max: String::new(),
        active,
    }
}

/// trade2 filter group + key for a numeric base property.
fn range_filter(id: &str) -> Option<(&'static str, &'static str)> {
    Some(match id {
        "ilvl" => ("type_filters", "ilvl"),
        "quality" => ("type_filters", "quality"),
        "gemLevel" => ("misc_filters", "gem_level"),
        "gem_sockets" => ("misc_filters", "gem_sockets"),
        "sockets" => ("equipment_filters", "rune_sockets"),
        "dps" => ("equipment_filters", "dps"),
        "pdps" => ("equipment_filters", "pdps"),
        "edps" => ("equipment_filters", "edps"),
        "ar" => ("equipment_filters", "ar"),
        "ev" => ("equipment_filters", "ev"),
        "es" => ("equipment_filters", "es"),
        "block" => ("equipment_filters", "block"),
        "spirit" => ("equipment_filters", "spirit"),
        "map_tier" => ("map_filters", "map_tier"),
        _ => return None,
    })
}

/// `{min, max}` from edited bounds, skipping blanks; `None` when neither is set.
fn range(min: &str, max: &str) -> Option<Value> {
    let mut v = serde_json::Map::new();
    for (key, s) in [("min", min), ("max", max)] {
        if let Some(n) = number(s) {
            v.insert(key.into(), n);
        }
    }
    (!v.is_empty()).then_some(Value::Object(v))
}

/// A bound as JSON: integers stay integers, decimals pass through.
fn number(s: &str) -> Option<Value> {
    let s = s.trim();
    s.parse::<i64>().map(Value::from).ok().or_else(|| {
        s.parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(Value::from)
    })
}

/// Assemble the trade2 search payload from the active stats + base properties,
/// pruning any filter group left empty.
fn build_query(parsed_stats: &[ParsedStat], base_properties: &[BaseProp]) -> Value {
    let mut query = json!({
        "query": {
            "status": {"option": "securable"},
            "filters": {
                "trade_filters": {"filters": {"sale_type": {"option": "any"}}},
                "type_filters": {"filters": {}},
                "misc_filters": {"filters": {}},
                "equipment_filters": {"filters": {}},
                "map_filters": {"filters": {}}
            }
        },
        "sort": {"price": "asc"}
    });

    for bp in base_properties.iter().filter(|b| b.active) {
        if let Some((group, key)) = range_filter(&bp.id) {
            if let Some(r) = range(&bp.min, &bp.max) {
                query["query"]["filters"][group]["filters"][key] = r;
            }
            continue;
        }
        match bp.id.as_str() {
            "rarity" => {
                query["query"]["filters"]["type_filters"]["filters"]["rarity"] =
                    json!({"option": bp.value.to_lowercase()});
            }
            "class" => {
                if let Some(cat) = category_for(&bp.value) {
                    query["query"]["filters"]["type_filters"]["filters"]["category"] =
                        json!({"option": cat});
                }
            }
            "base" => query["query"]["type"] = json!(bp.value),
            "name" => query["query"]["name"] = json!(bp.value),
            "corrupted" | "mirrored" | "sanctified" | "identified" => {
                query["query"]["filters"]["misc_filters"]["filters"][bp.id.as_str()] =
                    json!({"option": bp.value});
            }
            _ => {}
        }
    }

    let stat_filters: Vec<Value> = parsed_stats
        .iter()
        .filter(|s| s.active)
        .map(|s| match range(&s.min, &s.max) {
            Some(value) => json!({"id": s.id, "value": value}),
            None => json!({"id": s.id}),
        })
        .collect();
    if !stat_filters.is_empty() {
        query["query"]["stats"] = json!([{"type": "and", "filters": stat_filters}]);
    }

    // Drop filter groups that ended up empty (the API rejects empty filter objects).
    if let Some(filters) = query["query"]["filters"].as_object_mut() {
        for group in ["type_filters", "misc_filters", "equipment_filters", "map_filters"] {
            let empty = filters
                .get(group)
                .and_then(|g| g.get("filters"))
                .and_then(|f| f.as_object())
                .is_some_and(|f| f.is_empty());
            if empty {
                filters.remove(group);
            }
        }
    }
    query
}

/// Currency code → short display symbol; the reference's normalization table.
fn currency_symbol(cur: &str) -> String {
    match cur {
        "chaos" => "C",
        "divine" => "D",
        "alch" | "orb-of-alchemy" => "A",
        "annul" => "An",
        "exalt" | "exalty" | "exalted" => "E",
        "regal" => "R",
        "vaal" => "V",
        _ => return cur.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
    }
    .to_string()
}

/// Turn the fetch response into sorted, exalt-normalized listings (cheapest first).
fn normalize_listings(body: &Value, rates: &std::collections::HashMap<String, f64>) -> Vec<Listing> {
    let Some(results) = body.get("result").and_then(|r| r.as_array()) else {
        return Vec::new();
    };
    let now = unix_now();
    let mut prices: Vec<Listing> = Vec::new();
    for res in results {
        let Some(listing) = res.get("listing") else {
            continue;
        };
        let Some(price) = listing.get("price") else {
            continue;
        };
        let amount = price.get("amount").and_then(|a| a.as_f64());
        let currency = price
            .get("currency")
            .and_then(|c| c.as_str())
            .map(str::to_lowercase);
        let (Some(amt), Some(cur)) = (amount, currency) else {
            continue;
        };
        let exalt_val = amt * rates.get(&cur).copied().unwrap_or(0.0);
        let sym = currency_symbol(&cur);
        let mut display = format!("{} {sym}", trim_num(amt));
        if sym != "E" && sym != "D" {
            display = format!("{display} ({} E)", super::round2(exalt_val));
        }
        let indexed = listing.get("indexed").and_then(|i| i.as_str());
        let age = indexed.map(format_age).unwrap_or_default();
        let age_hours = indexed.and_then(|i| age_hours(i, now));
        prices.push(Listing {
            display,
            exalt_val,
            age,
            age_hours,
        });
    }
    prices.sort_by(|a, b| a.exalt_val.total_cmp(&b.exalt_val));
    prices.truncate(10);
    prices
}

/// Display an amount without a trailing `.0` for whole numbers (`5`, not `5.0`).
fn trim_num(amt: f64) -> String {
    if amt.fract() == 0.0 {
        format!("{}", amt as i64)
    } else {
        format!("{}", super::round2(amt))
    }
}

/// Parse the `Retry-After` seconds from a 429 (default 60s if absent/garbage).
fn retry_after_secs(resp: &reqwest::Response) -> u64 {
    resp.headers()
        .get("Retry-After")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(60)
}

/// Relative age of an ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`) timestamp: `3s` / `4m` /
/// `2h` / `5d`. Empty string if the timestamp can't be parsed.
fn format_age(indexed: &str) -> String {
    let Some(then) = parse_iso_to_unix(indexed) else {
        return String::new();
    };
    let diff = (unix_now() - then).max(0);
    if diff < 60 {
        format!("{diff}s")
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86400 {
        format!("{}h", diff / 3600)
    } else {
        format!("{}d", diff / 86400)
    }
}

/// Hours from an ISO-8601 timestamp to `now` (Unix seconds), for the price axis's
/// fresh/stale marks (plan 0004 T1). `None` if the timestamp can't be parsed.
fn age_hours(indexed: &str, now: i64) -> Option<f64> {
    parse_iso_to_unix(indexed).map(|then| (now - then).max(0) as f64 / 3600.0)
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Parse `YYYY-MM-DDTHH:MM:SSZ` (UTC) to a Unix timestamp without a date crate.
fn parse_iso_to_unix(s: &str) -> Option<i64> {
    if s.len() < 19 {
        return None;
    }
    let y: i64 = s.get(0..4)?.parse().ok()?;
    let mo: i64 = s.get(5..7)?.parse().ok()?;
    let d: i64 = s.get(8..10)?.parse().ok()?;
    let h: i64 = s.get(11..13)?.parse().ok()?;
    let mi: i64 = s.get(14..16)?.parse().ok()?;
    let se: i64 = s.get(17..19)?.parse().ok()?;
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + se)
}

/// Days since the Unix epoch for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

#[allow(clippy::too_many_arguments)]
fn result(
    name: &str,
    league: &str,
    status: PriceStatus,
    message: Option<String>,
    listings: Vec<Listing>,
    parsed_stats: Vec<ParsedStat>,
    base_properties: Vec<BaseProp>,
    snapshot: &CacheSnapshot,
) -> PriceResult {
    PriceResult {
        status,
        item: name.to_string(),
        message,
        listings,
        parsed_stats,
        base_properties,
        league: league.to_string(),
        leagues: snapshot.leagues.clone(),
        total: None,
        verdict: None,
        market: Some(snapshot.market()),
        stack_value: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trade::StatEntry;

    /// The three single-element resistance stat ids, so a copied resistance line resolves
    /// to its own per-element pseudo.
    fn res_stats() -> Vec<StatEntry> {
        vec![
            StatEntry {
                id: "explicit.stat_3372524247".into(),
                text: "#% to Fire Resistance".into(),
            },
            StatEntry {
                id: "explicit.stat_4220027924".into(),
                text: "#% to Cold Resistance".into(),
            },
            StatEntry {
                id: "explicit.stat_1671376347".into(),
                text: "#% to Lightning Resistance".into(),
            },
        ]
    }

    fn gloves_with(mods: &[&str]) -> ParsedItem {
        ParsedItem {
            item_class: "Gloves".into(),
            rarity: "Rare".into(),
            name: "Test Gloves".into(),
            base_type: "Test Gloves".into(),
            is_bulk: false,
            ilvl: None,
            quality: None,
            sockets: None,
            gem_level: None,
            stack_size: None,
            stats: mods
                .iter()
                .map(|t| ItemStat {
                    text: (*t).into(),
                    tier: None,
                    source: "explicit".into(),
                })
                .collect(),
            affixes: Vec::new(),
            props: Default::default(),
        }
    }

    #[test]
    fn single_resistance_keeps_its_specific_stat() {
        let entries = res_stats();
        let mapper = StatMapper::new(&entries);
        let item = gloves_with(&["+38% to Cold Resistance"]);
        let out = build_parsed_stats(&mapper, &item, true);
        // A lone resistance must NOT collapse into the (mislabeled, too-broad) elemental total.
        assert!(!out
            .iter()
            .any(|s| s.id == "pseudo.pseudo_total_elemental_resistance"));
        let cold = out
            .iter()
            .find(|s| s.id == "pseudo.pseudo_total_cold_resistance")
            .expect("maps to the cold-resistance pseudo");
        assert_eq!(cold.text, "+38% to Cold Resistance");
        assert_eq!(cold.min, "30"); // 0.8 * 38 = 30.4 → 30
    }

    #[test]
    fn multiple_resistances_stay_per_element() {
        let entries = res_stats();
        let mapper = StatMapper::new(&entries);
        let item = gloves_with(&["+45% to Fire Resistance", "+30% to Cold Resistance"]);
        let out = build_parsed_stats(&mapper, &item, true);
        // Each resistance keeps its own per-element pseudo — no combined "total Elemental
        // Resistance" (that hid the real mods and searched a far broader, cheaper pool).
        assert!(!out
            .iter()
            .any(|s| s.id == "pseudo.pseudo_total_elemental_resistance"));
        let fire = out
            .iter()
            .find(|s| s.id == "pseudo.pseudo_total_fire_resistance")
            .expect("fire pseudo emitted");
        assert_eq!(fire.min, "36"); // 0.8 * 45 = 36
        let cold = out
            .iter()
            .find(|s| s.id == "pseudo.pseudo_total_cold_resistance")
            .expect("cold pseudo emitted");
        assert_eq!(cold.min, "24"); // 0.8 * 30 = 24
    }

    fn fixture(text: &str) -> ParsedItem {
        crate::trade::parse_item(text).expect("fixture parses")
    }

    fn prop<'a>(props: &'a [BaseProp], id: &str) -> &'a BaseProp {
        props
            .iter()
            .find(|b| b.id == id)
            .unwrap_or_else(|| panic!("{id} prop emitted"))
    }

    fn bp(id: &str, value: &str, min: &str, max: &str, active: bool) -> BaseProp {
        BaseProp {
            id: id.into(),
            text: id.into(),
            value: value.into(),
            min: min.into(),
            max: max.into(),
            active,
        }
    }

    #[test]
    fn weapon_dps_seeds_at_90_percent_and_only_total_is_on() {
        // Torment Thirst is at 20% quality, so trade2 indexes it as displayed.
        let item = fixture(include_str!("fixtures/bow_torment_thirst.txt"));
        let props = build_base_properties(&item, &item.base_type);
        let dps = prop(&props, "dps");
        assert!(dps.active);
        assert_eq!(dps.value, "235.8");
        assert_eq!((dps.min.as_str(), dps.max.as_str()), ("212", "")); // 0.9 * 235.8
        let pdps = prop(&props, "pdps");
        assert!(!pdps.active);
        assert_eq!(pdps.min, "185"); // 0.9 * 205.2 = 184.7
        let edps = prop(&props, "edps");
        assert!(!edps.active);
        assert_eq!(edps.min, "28"); // 0.9 * 30.6 = 27.5
        // Pre-existing numeric props now seed min from their value.
        assert_eq!(prop(&props, "ilvl").min, "45");
    }

    #[test]
    fn uncorrupted_low_quality_pdps_is_scaled_to_20_quality() {
        // Victory Bane has no quality and is not corrupted: trade2 indexes pDPS as if at
        // 20% quality, a separate x1.2 multiplier on top of local increased Physical.
        let item = fixture(include_str!("fixtures/bow_victory_bane.txt"));
        let props = build_base_properties(&item, &item.base_type);
        assert_eq!(prop(&props, "pdps").value, "19.44"); // 16.2 * 1.2
        assert_eq!(prop(&props, "edps").value, "33"); // elemental is not scaled
        // Total = scaled pDPS + eDPS + chaos DPS (55 * 1.2 = 66).
        let dps = prop(&props, "dps");
        assert_eq!(dps.value, "118.44");
        assert_eq!(dps.min, "107"); // 0.9 * 118.44 = 106.6
        assert!(dps.text.contains("20% quality"));
    }

    #[test]
    fn corrupted_items_are_not_scaled_and_filter_on_corruption() {
        let mut item = fixture(include_str!("fixtures/bow_victory_bane.txt"));
        item.props.corrupted = true;
        let props = build_base_properties(&item, &item.base_type);
        assert_eq!(prop(&props, "pdps").value, "16.2");
        assert_eq!(prop(&props, "dps").value, "115.2");
        let c = prop(&props, "corrupted");
        assert!(c.active);
        assert_eq!(c.value, "true");
    }

    #[test]
    fn defences_and_block_are_offered_but_off() {
        // Arvil's Wheel: unique shield, no quality, not corrupted.
        let item = fixture(include_str!("fixtures/shield_arvils_wheel.txt"));
        let props = build_base_properties(&item, &item.base_type);
        let ar = prop(&props, "ar");
        assert!(!ar.active);
        assert_eq!(ar.value, "19.2"); // 16 * 1.2
        assert_eq!(ar.min, "17"); // 0.9 * 19.2 = 17.3
        let ev = prop(&props, "ev");
        assert!(!ev.active);
        assert_eq!(ev.min, "12"); // 0.9 * 13.2 = 11.9
        assert!(!props.iter().any(|b| b.id == "es"));
        let block = prop(&props, "block");
        assert!(!block.active);
        assert_eq!(block.value, "36"); // block is not scaled by quality
        assert_eq!(block.min, "32"); // 0.9 * 36 = 32.4
        assert!(!props.iter().any(|b| b.id == "dps"));
        assert!(!props.iter().any(|b| b.id == "corrupted"));
    }

    #[test]
    fn spirit_is_offered_off_and_not_scaled() {
        let item = fixture(include_str!("fixtures/sceptre_skull_song.txt"));
        let props = build_base_properties(&item, &item.base_type);
        let spirit = prop(&props, "spirit");
        assert!(!spirit.active);
        assert_eq!(spirit.value, "152");
        assert_eq!(spirit.min, "137"); // 0.9 * 152 = 136.8
    }

    #[test]
    fn waystone_tier_is_pinned_and_corruption_kept() {
        let item = fixture(include_str!("fixtures/waystone_profane_bearings.txt"));
        let props = build_base_properties(&item, &item.base_type);
        let tier = prop(&props, "map_tier");
        assert!(tier.active);
        assert_eq!((tier.min.as_str(), tier.max.as_str()), ("15", "15"));
        assert!(prop(&props, "corrupted").active);
    }

    #[test]
    fn mirrored_sanctified_unidentified_are_offered_off() {
        let mut item = gloves_with(&[]);
        item.props.mirrored = true;
        item.props.sanctified = true;
        item.props.unidentified = true;
        let props = build_base_properties(&item, &item.base_type);
        let m = prop(&props, "mirrored");
        assert_eq!((m.value.as_str(), m.active), ("true", false));
        let s = prop(&props, "sanctified");
        assert_eq!((s.value.as_str(), s.active), ("true", false));
        let u = prop(&props, "identified");
        assert_eq!((u.value.as_str(), u.active), ("false", false));
    }

    #[test]
    fn gear_result_carries_the_market() {
        // Plan 0004 T2: the status line reads league and rates off every result.
        let snap = CacheSnapshot {
            stats: Default::default(),
            items: Default::default(),
            rates: [("divine".to_string(), 945.7), ("chaos".to_string(), 158.88)].into(),
            leagues: vec!["Standard".into()],
            league: "Standard".into(),
            rates_age: Some(std::time::Duration::from_secs(60)),
            rates_source: Some(crate::trade::RateSource::Ninja),
        };
        let r = result("x", "Standard", PriceStatus::Empty, None, Vec::new(), Vec::new(), Vec::new(), &snap);
        assert_eq!(r.market, Some(snap.market()));
        assert_eq!(r.market.unwrap().divine, Some(945.7));
    }

    #[test]
    fn listing_age_in_hours() {
        let now = parse_iso_to_unix("2026-12-09T13:30:00Z").unwrap();
        assert_eq!(age_hours("2026-12-09T10:00:00Z", now), Some(3.5));
        assert_eq!(age_hours("2026-12-06T13:30:00Z", now), Some(72.0));
        // A clock skewed past `now` is fresh, not negative.
        assert_eq!(age_hours("2026-12-09T14:00:00Z", now), Some(0.0));
        assert_eq!(age_hours("yesterday", now), None);
    }

    #[test]
    fn local_damage_mods_are_off_on_weapons() {
        let entries = vec![
            StatEntry {
                id: "explicit.stat_1509134228".into(),
                text: "#% increased Physical Damage".into(),
            },
            StatEntry {
                id: "explicit.stat_1940865751".into(),
                text: "Adds # to # Physical Damage".into(),
            },
            StatEntry {
                id: "explicit.stat_3336890334".into(),
                text: "Adds # to # Lightning Damage".into(),
            },
            StatEntry {
                id: "explicit.test_accuracy".into(),
                text: "+# to Accuracy Rating".into(),
            },
        ];
        let mapper = StatMapper::new(&entries);
        let item = fixture(include_str!("fixtures/bow_victory_bane.txt"));
        let out = build_parsed_stats(&mapper, &item, true);
        let active = |text: &str| {
            out.iter()
                .find(|s| s.text == text)
                .unwrap_or_else(|| panic!("{text} mapped"))
                .active
        };
        // DPS already prices these; the rows stay, toggled off.
        assert!(!active("35% increased Physical Damage"));
        assert!(!active("Adds 9 to 11 Physical Damage"));
        assert!(!active("Adds 4 to 51 Lightning Damage"));
        assert!(active("+78 to Accuracy Rating"));
    }

    #[test]
    fn damage_mods_stay_on_off_weapons() {
        let entries = vec![StatEntry {
            id: "explicit.test_adds_phys_attacks".into(),
            text: "Adds # to # Physical Damage to Attacks".into(),
        }];
        let mapper = StatMapper::new(&entries);
        let item = gloves_with(&["Adds 3 to 5 Physical Damage to Attacks"]);
        let out = build_parsed_stats(&mapper, &item, true);
        assert!(out[0].active);
    }

    #[test]
    fn query_maps_property_filters_to_their_groups() {
        let props = vec![
            bp("dps", "235.8", "212", "", true),
            bp("pdps", "205.2", "185", "", false),
            bp("ar", "19.2", "17.5", "", true),
            bp("block", "36", "", "40", true),
            bp("map_tier", "15", "15", "15", true),
            bp("corrupted", "true", "", "", true),
            bp("identified", "false", "", "", true),
            bp("ilvl", "82", "82", "", true),
        ];
        let q = build_query(&[], &props);
        let f = &q["query"]["filters"];
        assert_eq!(f["equipment_filters"]["filters"]["dps"], json!({"min": 212}));
        assert!(f["equipment_filters"]["filters"].get("pdps").is_none());
        assert_eq!(f["equipment_filters"]["filters"]["ar"], json!({"min": 17.5}));
        assert_eq!(f["equipment_filters"]["filters"]["block"], json!({"max": 40}));
        assert_eq!(
            f["map_filters"]["filters"]["map_tier"],
            json!({"min": 15, "max": 15})
        );
        assert_eq!(f["misc_filters"]["filters"]["corrupted"], json!({"option": "true"}));
        assert_eq!(f["misc_filters"]["filters"]["identified"], json!({"option": "false"}));
        assert_eq!(f["type_filters"]["filters"]["ilvl"], json!({"min": 82}));
    }

    #[test]
    fn unbounded_range_prop_is_skipped_and_empty_groups_pruned() {
        let q = build_query(&[], &[bp("dps", "235.8", "", "", true)]);
        let f = q["query"]["filters"].as_object().unwrap();
        assert!(!f.contains_key("equipment_filters"));
        assert!(!f.contains_key("map_filters"));
    }
}
