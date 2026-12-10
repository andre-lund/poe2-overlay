//! GGG's Currency Exchange digest as the second rate source (plan 0003 T6): used when
//! poe.ninja has no rates for the active league, the expected state in a new league's
//! first hours.
//!
//! `GET https://web.poecdn.com/api/currency-exchange/poe2/<hour>` is a documented public
//! API (developer reference, "Currency Exchange"): one digest per completed hour, every
//! market (a pair of currencies) that traded in that hour, per league. A digest is
//! immutable once its hour is over; the current hour returns no markets.
//!
//! Each market's `volume_traded` holds how much of each side changed hands, so one side's
//! volume over the other's is the volume-weighted rate for the hour. Rates are taken
//! through the Divine Orb market first, the way poe.ninja values everything, because the
//! direct exalt markets for cheap orbs are skewed by dumps (Standard, 2026-12-10: regal
//! read 0.29 E against exalts but 3.7 E through divines, poe.ninja 3.8 E).

use std::collections::HashMap;

use serde::Deserialize;

/// Seconds in an hour: digest ids are unix timestamps truncated to the hour.
const HOUR: u64 = 3600;

/// How many completed hours to sum. One hour of a thin market is a handful of trades.
pub(crate) const HOURS: u64 = 3;

const EXALTED: &str = "Metadata/Items/Currency/CurrencyAddModToRare";
const DIVINE: &str = "Metadata/Items/Currency/CurrencyModValues";

/// Rate key (the poe.ninja id the rest of the pricing core keys rates by, which is also
/// the trade2 price currency for the common orbs) → the digest's base item id. Ids
/// checked against RePoE's `base_items` (0.5.5) and present in a live digest, 2026-12-10.
const EXCHANGE_IDS: &[(&str, &str)] = &[
    ("chaos", "Metadata/Items/Currency/CurrencyRerollRare"),
    ("exalted", EXALTED),
    ("divine", DIVINE),
    ("alch", "Metadata/Items/Currency/CurrencyUpgradeToRare"),
    ("transmute", "Metadata/Items/Currency/CurrencyUpgradeToMagic"),
    ("aug", "Metadata/Items/Currency/CurrencyAddModToMagic"),
    ("annul", "Metadata/Items/Currency/CurrencyRemoveMod"),
    ("regal", "Metadata/Items/Currency/CurrencyUpgradeMagicToRare"),
    ("vaal", "Metadata/Items/Currency/CurrencyCorrupt"),
    ("gcp", "Metadata/Items/Currency/CurrencyGemQuality"),
    ("bauble", "Metadata/Items/Currency/CurrencyFlaskQuality"),
    ("whetstone", "Metadata/Items/Currency/CurrencyWeaponQuality"),
    ("scrap", "Metadata/Items/Currency/CurrencyArmourQuality"),
    ("mirror", "Metadata/Items/Currency/CurrencyDuplicate"),
    ("chance", "Metadata/Items/Currency/CurrencyUpgradeRandomly"),
    ("artificers", "Metadata/Items/Currency/CurrencyAddEquipmentSocket"),
    (
        "orb-of-extraction",
        "Metadata/Items/Currency/CurrencyIncursionExtractAllSocketablesCurrency",
    ),
    ("etcher", "Metadata/Items/Currency/CurrencyMagicQuality"),
    ("wisdom", "Metadata/Items/Currency/CurrencyIdentification"),
    ("fracturing-orb", "Metadata/Items/Currency/CurrencyFractureRare"),
    ("hinekoras-lock", "Metadata/Items/Currency/CurrencyHinekorasLock"),
    ("lesser-jewellers-orb", "Metadata/Items/Currency/CurrencyAddSkillGemSocket3"),
    ("greater-jewellers-orb", "Metadata/Items/Currency/CurrencyAddSkillGemSocket4"),
    ("perfect-jewellers-orb", "Metadata/Items/Currency/CurrencyAddSkillGemSocket5"),
    (
        "crystallised-corruption",
        "Metadata/Items/Currency/CurrencyIncursionDoubleCorruptGem",
    ),
];

/// One hourly digest.
#[derive(Debug, Deserialize)]
pub(crate) struct Digest {
    pub next_change_id: u64,
    #[serde(default)]
    pub markets: Vec<ExchangeMarket>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ExchangeMarket {
    pub league: String,
    pub market_pair: Vec<String>,
    #[serde(default)]
    pub volume_traded: HashMap<String, f64>,
}

/// The ids of the last `HOURS` completed hours at `now` (unix seconds), newest first.
/// The current hour is never complete, so it is not asked for.
pub(crate) fn recent_hours(now: u64) -> Vec<u64> {
    let current = now / HOUR * HOUR;
    (1..=HOURS).map(|i| current - i * HOUR).collect()
}

/// Fetch the digest for `hour`; `None` on any failure. A digest whose
/// `next_change_id` is its own id is the end of the stream (not yet published).
pub(crate) async fn fetch_digest(client: &reqwest::Client, hour: u64) -> Option<Digest> {
    let resp = client
        .get(format!(
            "https://web.poecdn.com/api/currency-exchange/poe2/{hour}"
        ))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let digest: Digest = resp.json().await.ok()?;
    (digest.next_change_id > hour).then_some(digest)
}

/// Exalt-equivalent rates for `league` from the summed digests, keyed like poe.ninja's
/// (with the `exalt` alias). `None` without a traded Divine/Exalted market for
/// the league, since every other rate is converted through it.
pub(crate) fn rates_from_digests(digests: &[&Digest], league: &str) -> Option<HashMap<String, f64>> {
    // Summed volume per unordered pair: (a, b) → (volume of a, volume of b).
    let mut pairs: HashMap<(&str, &str), (f64, f64)> = HashMap::new();
    for m in digests.iter().flat_map(|d| &d.markets) {
        let [a, b] = m.market_pair.as_slice() else {
            continue;
        };
        if m.league != league {
            continue;
        }
        let va = m.volume_traded.get(a).copied().unwrap_or(0.0);
        let vb = m.volume_traded.get(b).copied().unwrap_or(0.0);
        let (key, vols) = if a <= b {
            ((a.as_str(), b.as_str()), (va, vb))
        } else {
            ((b.as_str(), a.as_str()), (vb, va))
        };
        let e = pairs.entry(key).or_default();
        e.0 += vols.0;
        e.1 += vols.1;
    }
    // How many of `quote` one `base` traded for, over the summed hours.
    let rate = |base: &str, quote: &str| -> Option<f64> {
        let (vb, vq) = if base <= quote {
            *pairs.get(&(base, quote))?
        } else {
            let (q, b) = *pairs.get(&(quote, base))?;
            (b, q)
        };
        (vb > 0.0 && vq > 0.0).then(|| vq / vb)
    };

    let divine = rate(DIVINE, EXALTED)?;
    let mut rates = HashMap::new();
    for (key, id) in EXCHANGE_IDS {
        let ev = match *id {
            EXALTED => Some(1.0),
            DIVINE => Some(divine),
            _ => rate(id, DIVINE)
                .map(|d| d * divine)
                .or_else(|| rate(id, EXALTED)),
        };
        let Some(ev) = ev else {
            continue;
        };
        rates.insert(key.to_string(), ev);
        if *key == "exalted" {
            rates.insert("exalt".into(), ev);
        }
    }
    Some(rates)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Digest {
        serde_json::from_str(include_str!("fixtures/exchange_digest_1796896800.json")).unwrap()
    }

    fn market(league: &str, a: &str, va: f64, b: &str, vb: f64) -> ExchangeMarket {
        ExchangeMarket {
            league: league.into(),
            market_pair: vec![a.into(), b.into()],
            volume_traded: HashMap::from([(a.into(), va), (b.into(), vb)]),
        }
    }

    fn digest(markets: Vec<ExchangeMarket>) -> Digest {
        Digest { next_change_id: 1, markets }
    }

    const REGAL: &str = "Metadata/Items/Currency/CurrencyUpgradeMagicToRare";

    #[test]
    fn recorded_digest_gives_divine_and_chaos() {
        let d = fixture();
        let r = rates_from_digests(&[&d], "Standard").unwrap();
        // Standard, 09:00-10:00 UTC on 2026-12-10: the Divine/Exalted market traded
        // 1091 exalts per divine; chaos ~0.2 divine through its divine market.
        assert!((1085.0..1100.0).contains(&r["divine"]), "{}", r["divine"]);
        assert!((200.0..260.0).contains(&r["chaos"]), "{}", r["chaos"]);
        assert_eq!(r["exalted"], 1.0);
        assert_eq!(r["exalt"], 1.0);
        // Through divines, not the dumped direct exalt market (~0.4 E per regal there).
        assert!(r["regal"] > 2.0, "{}", r["regal"]);
    }

    #[test]
    fn other_leagues_are_ignored() {
        let d = fixture();
        assert!(rates_from_digests(&[&d], "Conquerors of Wraeclast").is_none());
    }

    #[test]
    fn prefers_the_divine_market_over_the_exalt_market() {
        let d = digest(vec![
            market("L", DIVINE, 10.0, EXALTED, 10_000.0),
            market("L", REGAL, 100.0, EXALTED, 10.0), // dumped: 0.1 E each
            market("L", DIVINE, 1.0, REGAL, 250.0),   // 4 E each
        ]);
        let r = rates_from_digests(&[&d], "L").unwrap();
        assert_eq!(r["divine"], 1000.0);
        assert_eq!(r["regal"], 4.0);
    }

    #[test]
    fn falls_back_to_the_exalt_market() {
        let d = digest(vec![
            market("L", EXALTED, 10_000.0, DIVINE, 10.0), // either side order
            market("L", EXALTED, 30.0, REGAL, 10.0),
        ]);
        let r = rates_from_digests(&[&d], "L").unwrap();
        assert_eq!(r["divine"], 1000.0);
        assert_eq!(r["regal"], 3.0);
    }

    #[test]
    fn hours_are_summed_by_volume() {
        let a = digest(vec![market("L", DIVINE, 1.0, EXALTED, 1_000.0)]);
        let b = digest(vec![market("L", DIVINE, 3.0, EXALTED, 5_000.0)]);
        let r = rates_from_digests(&[&a, &b], "L").unwrap();
        assert_eq!(r["divine"], 1_500.0);
    }

    #[test]
    fn no_divine_market_means_no_rates() {
        let d = digest(vec![market("L", EXALTED, 30.0, REGAL, 10.0)]);
        assert!(rates_from_digests(&[&d], "L").is_none());
        let zero = digest(vec![market("L", DIVINE, 0.0, EXALTED, 0.0)]);
        assert!(rates_from_digests(&[&zero], "L").is_none());
    }

    #[test]
    #[ignore = "hits the live GGG Currency Exchange API"]
    fn live_digests_give_standard_rates() {
        let client = reqwest::Client::new();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let digests: Vec<Digest> = tauri::async_runtime::block_on(async {
            let mut v = Vec::new();
            for h in recent_hours(now) {
                if let Some(d) = fetch_digest(&client, h).await {
                    v.push(d);
                }
            }
            v
        });
        assert!(!digests.is_empty(), "no completed digest");
        let refs: Vec<&Digest> = digests.iter().collect();
        let r = rates_from_digests(&refs, "Standard").expect("Standard rates");
        println!("divine {:.0} E, chaos {:.1} E, regal {:.2} E", r["divine"], r["chaos"], r["regal"]);
        assert!(r["divine"] > r["chaos"] && r["chaos"] > 1.0);
    }

    #[test]
    fn recent_hours_skip_the_current_hour() {
        // 2026-12-10 11:08:50 CET.
        assert_eq!(
            recent_hours(1_796_900_930),
            vec![1_796_896_800, 1_796_893_200, 1_796_889_600]
        );
    }
}
