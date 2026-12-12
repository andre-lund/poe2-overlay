//! Pricing core (plan T4, ADR-0004).
//!
//! Parses PoE2 clipboard item text, then prices it: bulk/stackables via poe.ninja
//! (zero GGG quota) and gear/waystones via the official GGG trade2 API
//! (`/api/trade2/search` + `/fetch`), honoring the `X-Rate-Limit` headers to avoid
//! IP lockouts. Unlike the per-keypress Python reference (PathofTrading, GPLv3 —
//! technique reference only, ADR-0001), this lives in the persistent app so the
//! HTTP client + DNS connection pool stay warm between checks.
//!
//! Layout: [`parse`] turns clipboard text into a [`ParsedItem`]; [`stats`] maps stat
//! lines to trade2 stat ids ([`stats::StatMapper`]) and item names to base types
//! ([`stats::ItemMapper`]); [`ninja`] does the bulk path; [`gear`] builds and runs
//! the trade2 search+fetch. [`Pricing`] is the warm-client + cache state held in
//! Tauri state and drives [`Pricing::price`].

mod exchange;
mod gear;
mod ninja;
mod parse;
mod stats;
mod verdict;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::async_runtime::Mutex as AsyncMutex;

pub use ninja::SheetEntry;
pub use parse::parse_item;

/// Offline fallback league, used only when the live league list can't be fetched.
/// The active league is normally resolved to the current challenge league from the
/// fetched list. GGG trade2 rejects a league that no longer exists, so the last
/// resort is the permanent league, never a challenge league name that will expire.
pub const DEFAULT_LEAGUE: &str = "Standard";

/// Exalts per Divine Orb when no live rate is available (poe.ninja Standard,
/// 2026-12-09). Only a degraded-mode seed; live rates replace it on first fetch.
pub(crate) const SEED_DIVINE_EXALTS: f64 = 1144.0;

/// Browser-ish UA matching the validated reference's shape but identifying this
/// app. The trade2 API serves search/fetch to this without a session cookie.
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) poe2-overlay/0.1";

/// trade2 `data/stats` / `data/items` and the league list change at most on a
/// patch; refresh daily. Exchange rates move within a league, so refresh often.
const TRADE_DATA_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const RATES_TTL: Duration = Duration::from_secs(15 * 60);
/// While the league list has no challenge league (between leagues, or a source
/// lagging on launch day), re-check often so a warm overlay picks the new league up
/// without a restart.
const LEAGUES_RECHECK_TTL: Duration = Duration::from_secs(10 * 60);

// --- Parsed item -----------------------------------------------------------

/// A single modifier line parsed off the item text, with the affix metadata the
/// query builder needs (tier for display, source = explicit/implicit/… ).
#[derive(Debug, Clone)]
pub struct ItemStat {
    pub text: String,
    pub tier: Option<u32>,
    pub source: String,
}

/// A PoE2 item parsed from clipboard text. `is_bulk` routes currency/stackables to
/// poe.ninja; everything else goes to the trade2 gear path.
#[derive(Debug, Clone)]
pub struct ParsedItem {
    pub item_class: String,
    pub rarity: String,
    pub name: String,
    pub base_type: String,
    pub is_bulk: bool,
    pub ilvl: Option<u32>,
    pub quality: Option<u32>,
    pub sockets: Option<u32>,
    pub gem_level: Option<u32>,
    /// Count from the `Stack Size: n/m` line (plan 0004 T3); `None` when absent.
    pub stack_size: Option<u32>,
    pub stats: Vec<ItemStat>,
    /// The advanced copy's prefix and suffix headers, for the Craft tool (plan 0005 T3);
    /// empty for a plain copy.
    pub affixes: Vec<item_engine::Affix>,
    pub props: ItemProps,
}

/// The item's property block (damage, defences, block, spirit, waystone tier) and its
/// state flags, as the copy displays them: values already include quality and local
/// mods, which is also how trade2 indexes its equipment filters.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemProps {
    /// Average damage per hit: physical, elemental (fire + cold + lightning), chaos.
    pub phys_avg: f64,
    pub ele_avg: f64,
    pub chaos_avg: f64,
    pub aps: Option<f64>,
    /// Critical hit chance in percent.
    pub crit: Option<f64>,
    pub armour: Option<u32>,
    pub evasion: Option<u32>,
    pub energy_shield: Option<u32>,
    /// Block chance in percent.
    pub block: Option<u32>,
    pub spirit: Option<u32>,
    pub waystone_tier: Option<u32>,
    pub corrupted: bool,
    pub mirrored: bool,
    pub unidentified: bool,
    pub sanctified: bool,
}

impl ItemProps {
    /// Physical damage per second; `None` for non-weapons.
    pub fn pdps(&self) -> Option<f64> {
        self.per_second(self.phys_avg)
    }

    /// Elemental damage per second; `None` for non-weapons.
    pub fn edps(&self) -> Option<f64> {
        self.per_second(self.ele_avg)
    }

    /// Total damage per second: physical + elemental + chaos.
    pub fn dps(&self) -> Option<f64> {
        self.per_second(self.phys_avg + self.ele_avg + self.chaos_avg)
    }

    fn per_second(&self, avg: f64) -> Option<f64> {
        self.aps.filter(|_| avg > 0.0).map(|aps| avg * aps)
    }
}

// --- Result types (serialized to the overlay; see ADR-0004 event contract) ---

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PriceStatus {
    Success,
    Empty,
    RateLimited,
    Error,
}

/// One market listing, normalized to an exalt-equivalent value for sorting.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    /// Human display, e.g. `"5 D"` or `"12 C (1.55 E)"`.
    pub display: String,
    pub exalt_val: f64,
    /// Relative age of the listing, e.g. `"3h"`, or `"poe.ninja avg"` for bulk.
    pub age: String,
    /// Hours since the listing was indexed; `None` for bulk and unparsed timestamps.
    pub age_hours: Option<f64>,
}

/// A parsed stat line resolved to a trade2 stat id, with the value used to seed the
/// search filter. Sent to the overlay so T5 can render per-stat toggles + requery
/// (round-trips back into the `requery` command, hence `Deserialize`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedStat {
    pub id: String,
    pub text: String,
    pub tier: Option<u32>,
    pub value: Option<f64>,
    /// Lower bound seeded into the query (empty string = unset).
    pub min: String,
    pub max: String,
    pub active: bool,
}

/// A base property (class / rarity / base type / name / ilvl / DPS / defences / flags
/// …) that can be toggled into the trade2 query. `active` mirrors the reference's
/// defaults, plus the plan 0003 T4 property defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseProp {
    pub id: String,
    pub text: String,
    /// The item's own value as a string: the option for type/flag filters, the
    /// (quality-normalized) number for range filters.
    pub value: String,
    /// Range bounds sent for numeric props, edited like a stat row (empty = unset).
    pub min: String,
    pub max: String,
    pub active: bool,
}

/// The pricing outcome handed to the overlay (`price-check-result`). `parsed_stats`
/// + `base_properties` carry the toggle state forward to the T5 requery UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceResult {
    pub status: PriceStatus,
    pub item: String,
    /// Status / error text shown when there are no listings.
    pub message: Option<String>,
    pub listings: Vec<Listing>,
    /// Total matches the trade2 search reported — the listings above are only the
    /// cheapest few, so this is what turns "ten rows of 1 E" into a readable spread.
    pub total: Option<u64>,
    pub parsed_stats: Vec<ParsedStat>,
    pub base_properties: Vec<BaseProp>,
    pub league: String,
    pub leagues: Vec<String>,
    /// The gear price verdict (plan 0004 T1); `None` for bulk and listing-less results.
    pub verdict: Option<verdict::Verdict>,
    /// League and rates for the status line (plan 0004 T2); `None` only when no cache
    /// snapshot was taken (the clipboard held no item).
    pub market: Option<Market>,
    /// The copied stack's value on a poe.ninja (bulk) result (plan 0004 T3); `None` on
    /// gear results.
    pub stack_value: Option<StackValue>,
}

/// League and currency reference rates for the overlay's status line (plan 0004 T2),
/// sent on every price result and sheet, and by the `get_market` command.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Market {
    pub league: String,
    pub leagues: Vec<String>,
    /// Exalts per Divine Orb and per Chaos Orb for this league; `None` while only the
    /// built-in seed rates are loaded (no rate source has answered).
    pub divine: Option<f64>,
    pub chaos: Option<f64>,
    /// Whole minutes since the rates were fetched.
    pub rates_age_mins: Option<u64>,
    /// Where the rates came from; `None` with the seeds.
    pub rates_source: Option<RateSource>,
}

/// Where the live exchange rates came from (plan 0003 T6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RateSource {
    /// poe.ninja's Currency exchange overview, refreshed every 15 minutes.
    Ninja,
    /// GGG's hourly Currency Exchange digest, used when poe.ninja has no rates for the
    /// league (a new league's first hours).
    Exchange,
}

/// What the copied stack of a bulk item is worth (plan 0004 T3).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StackValue {
    /// Count from the copy's `Stack Size` line; 1 when the copy has none.
    pub count: u32,
    /// Stack value in exalt-equivalents, and as display text.
    pub total: f64,
    pub total_display: String,
}

impl PriceResult {
    /// Result for clipboard text that did not parse as a PoE2 item.
    pub fn invalid() -> Self {
        PriceResult::message(
            "No item",
            PriceStatus::Error,
            "No PoE2 item under the cursor — hover an item, then press Ctrl+Alt+D.",
            None,
        )
    }

    fn message(
        item: &str,
        status: PriceStatus,
        message: impl Into<String>,
        snapshot: Option<&CacheSnapshot>,
    ) -> Self {
        PriceResult {
            status,
            item: item.to_string(),
            message: Some(message.into()),
            listings: Vec::new(),
            total: None,
            parsed_stats: Vec::new(),
            base_properties: Vec::new(),
            league: snapshot.map_or(DEFAULT_LEAGUE, |s| &s.league).to_string(),
            leagues: snapshot.map(|s| s.leagues.clone()).unwrap_or_default(),
            verdict: None,
            market: snapshot.map(CacheSnapshot::market),
            stack_value: None,
        }
    }
}

/// The category price sheet payload (T9) — one poe.ninja overview for the active
/// league, rendered by the overlay's sheet panel (Ctrl+Alt+F). `groups` carries the
/// full group→category catalogue so the UI's tabs stay Rust-owned.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceSheet {
    pub league: String,
    pub category: String,
    pub groups: Vec<SheetGroupInfo>,
    pub entries: Vec<SheetEntry>,
    /// "1 D = N E · N C · 1 C = N E" on the Currency sheet, else `None`.
    pub rates: Option<String>,
    /// League and rates for the status line (plan 0004 T2).
    pub market: Market,
}

/// One tab group on the sheet panel: a group name and its category labels.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetGroupInfo {
    pub name: String,
    pub categories: Vec<String>,
}

/// Display name for the result header: rares show `Name (Base Type)`.
pub fn display_name(item: &ParsedItem) -> String {
    if item.rarity == "Rare" && item.name != item.base_type && !item.base_type.is_empty() {
        format!("{} ({})", item.name, item.base_type)
    } else {
        item.name.clone()
    }
}

/// A successful bulk (poe.ninja) result — one listing, no toggleable filters, and the
/// value of the copied stack. A Divine Orb stack is valued in exalts, like its unit
/// price: "3 Divine Orbs are worth 3 D" says nothing.
fn bulk_result(item: &ParsedItem, snapshot: &CacheSnapshot, listing: Listing) -> PriceResult {
    let count = item.stack_size.unwrap_or(1).max(1);
    let total = round2(listing.exalt_val * f64::from(count));
    let total_display = if item.name == "Divine Orb" {
        format!("{total} E")
    } else {
        ninja::display_value(total, snapshot.divine())
    };
    PriceResult {
        status: PriceStatus::Success,
        item: display_name(item),
        message: None,
        listings: vec![listing],
        total: None,
        parsed_stats: Vec::new(),
        base_properties: Vec::new(),
        league: snapshot.league.clone(),
        leagues: snapshot.leagues.clone(),
        verdict: None,
        market: Some(snapshot.market()),
        stack_value: Some(StackValue { count, total, total_display }),
    }
}

// --- Rate-limit lockout ----------------------------------------------------

/// IP rate-limit guard. The trade2 API returns `X-Rate-Limit-Ip[-State]` headers;
/// when a window is one request from its cap we self-impose a wait so we never trip
/// GGG's IP ban (the one un-recoverable failure mode — ADR-0004).
#[derive(Default)]
struct RateLimit {
    until: Option<Instant>,
}

/// Never lock out longer than an hour, no matter what a (possibly hostile) header says.
const MAX_LOCKOUT: Duration = Duration::from_secs(3600);

impl RateLimit {
    /// Remaining lockout in whole seconds, or `None` if clear.
    fn wait_secs(&self) -> Option<u64> {
        let until = self.until?;
        let now = Instant::now();
        if until > now {
            Some(until.saturating_duration_since(now).as_secs().max(1))
        } else {
            None
        }
    }

    /// Extend the lockout to at least `when` (never shortens an existing, longer one).
    fn extend_to(&mut self, when: Instant) {
        if self.until.is_none_or(|u| when > u) {
            self.until = Some(when);
        }
    }

    /// Arm the lockout to at least `secs` from now — used for a 429 `Retry-After`,
    /// which is GGG's real penalty (commonly 60s+), far longer than the `window/limit`
    /// estimate `apply_headers` derives. Without this a 429 would only self-throttle
    /// ~1s and the next check could fire straight back into an active penalty, the IP-
    /// ban path ADR-0004 exists to prevent.
    fn arm_secs(&mut self, secs: u64) {
        let secs = secs.min(MAX_LOCKOUT.as_secs());
        if let Some(when) = Instant::now().checked_add(Duration::from_secs(secs.max(1))) {
            self.extend_to(when);
        }
    }

    /// Parse the IP rate-limit headers and arm a lockout if any window is within one
    /// request of its limit, or if GGG reports an already-active restriction. Header
    /// shape: `X-Rate-Limit-Ip: limit:window:penalty,…` paired positionally with
    /// `X-Rate-Limit-Ip-State: count:window:active,…` (field 2 = seconds of a
    /// restriction already in force). Hostile/garbage values can never panic here.
    fn apply_headers(&mut self, headers: &reqwest::header::HeaderMap) {
        let state = headers
            .get("X-Rate-Limit-Ip-State")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let rules = headers
            .get("X-Rate-Limit-Ip")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if state.is_empty() || rules.is_empty() {
            return;
        }
        let mut max_wait = 0.0_f64;
        for (s_part, r_part) in state.split(',').zip(rules.split(',')) {
            let mut s = s_part.split(':');
            let count: f64 = match s.next().and_then(|n| n.trim().parse().ok()) {
                Some(n) => n,
                None => continue,
            };
            // Field 2 of the state part: seconds of a restriction already imposed.
            let _state_window = s.next();
            if let Some(active) = s.next().and_then(|n| n.trim().parse::<f64>().ok()) {
                if active.is_finite() && active > max_wait {
                    max_wait = active;
                }
            }
            let mut r = r_part.split(':');
            let limit: f64 = match r.next().and_then(|n| n.trim().parse().ok()) {
                Some(n) => n,
                None => continue,
            };
            let window: f64 = match r.next().and_then(|n| n.trim().parse().ok()) {
                Some(n) => n,
                None => continue,
            };
            if limit - count <= 1.0 && limit > 0.0 {
                let wait = window / limit;
                if wait.is_finite() && wait > max_wait {
                    max_wait = wait;
                }
            }
        }
        if max_wait > 0.0 {
            let max_wait = max_wait.min(MAX_LOCKOUT.as_secs_f64());
            if let Some(when) = Instant::now().checked_add(Duration::from_secs_f64(max_wait)) {
                self.extend_to(when);
            }
        }
    }
}

// --- Caches ----------------------------------------------------------------

/// trade2 `data/stats` entry — only id + display text are used for mapping.
#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct StatEntry {
    pub id: String,
    #[serde(default)]
    pub text: String,
}

#[derive(serde::Deserialize)]
struct StatCategory {
    #[serde(default)]
    entries: Vec<StatEntry>,
}

#[derive(serde::Deserialize)]
struct StatsResponse {
    #[serde(default)]
    result: Vec<StatCategory>,
}

#[derive(serde::Deserialize)]
struct ItemEntry {
    #[serde(default)]
    #[serde(rename = "type")]
    type_: Option<String>,
}

#[derive(serde::Deserialize)]
struct ItemCategory {
    #[serde(default)]
    entries: Vec<ItemEntry>,
}

#[derive(serde::Deserialize)]
struct ItemsResponse {
    #[serde(default)]
    result: Vec<ItemCategory>,
}

/// Lazily-fetched, daily-stale trade2 reference data + exchange rates. Held behind a
/// single async mutex; price checks are serialized by the hotkey so contention is nil.
struct Caches {
    stats: Option<(Instant, Arc<Vec<StatEntry>>)>,
    items: Option<(Instant, Arc<Vec<String>>)>,
    leagues: Option<(Instant, Vec<String>)>,
    rates: HashMap<String, f64>,
    rates_at: Option<Instant>,
    /// League the cached `rates` were fetched for — exchange rates are league-specific,
    /// so switching league (T5 selector) must refetch even within the TTL.
    rates_league: Option<String>,
    /// Where `rates` came from; `None` while they are the seeds.
    rates_source: Option<RateSource>,
    /// GGG Currency Exchange digests by hour. A completed hour never changes, so each is
    /// fetched once and kept while it is among the recent hours.
    digests: HashMap<u64, exchange::Digest>,
}

/// League-agnostic fallback exchange rates (exalt-equivalents) — used at startup and
/// when a league-switch refetch fails (so we never serve another league's ratios).
fn seeded_rates() -> HashMap<String, f64> {
    HashMap::from([
        ("whetstone".into(), 6.31),
        ("exalted".into(), 1.0),
        ("exalt".into(), 1.0),
        ("divine".into(), SEED_DIVINE_EXALTS),
        ("vaal".into(), 19.89),
        ("chaos".into(), 188.1),
        ("alch".into(), 1.8),
        ("regal".into(), 2.81),
        ("mirror".into(), 13_565_217.0),
    ])
}

impl Default for Caches {
    fn default() -> Self {
        Caches {
            stats: None,
            items: None,
            leagues: None,
            // Seed with the reference's static fallback so bulk pricing degrades
            // gracefully when poe.ninja is unreachable.
            rates: seeded_rates(),
            rates_at: None,
            rates_league: None,
            rates_source: None,
            digests: HashMap::new(),
        }
    }
}

/// Cheap clone handed to the gear/ninja paths so the async cache mutex is not held
/// across the trade2 round-trip. Reference vecs are shared via `Arc`.
pub(crate) struct CacheSnapshot {
    pub stats: Arc<Vec<StatEntry>>,
    pub items: Arc<Vec<String>>,
    pub rates: HashMap<String, f64>,
    pub leagues: Vec<String>,
    /// The league actually queried — the user override if it is a current league,
    /// otherwise the first fetched league (current challenge league).
    pub league: String,
    /// Age of `rates` when they came from a rate source for `league`; `None` while they
    /// are the built-in seeds.
    pub rates_age: Option<Duration>,
    /// Where `rates` came from; `None` with the seeds.
    pub rates_source: Option<RateSource>,
}

impl CacheSnapshot {
    /// Exalts per Divine Orb: the live rate, or the seed until a rate source answers.
    pub fn divine(&self) -> f64 {
        self.rates.get("divine").copied().unwrap_or(SEED_DIVINE_EXALTS)
    }

    /// The status-line view of this snapshot (plan 0004 T2). Seed rates are never
    /// reported as market rates.
    pub fn market(&self) -> Market {
        let live = |k: &str| self.rates_age.and_then(|_| self.rates.get(k).copied());
        Market {
            league: self.league.clone(),
            leagues: self.leagues.clone(),
            divine: live("divine"),
            chaos: live("chaos"),
            rates_age_mins: self.rates_age.map(|a| a.as_secs() / 60),
            rates_source: self.rates_age.and(self.rates_source),
        }
    }

    /// The age text of a bulk price taken from the cached rates.
    pub fn rates_label(&self) -> &'static str {
        match self.rates_source {
            Some(RateSource::Exchange) if self.rates_age.is_some() => "GGG exchange avg",
            _ => "poe.ninja avg",
        }
    }
}

fn fresh<T>(slot: &Option<(Instant, T)>, ttl: Duration) -> bool {
    slot.as_ref()
        .is_some_and(|(at, _)| at.elapsed() < ttl)
}

// --- Pricing state ---------------------------------------------------------

/// Warm-client pricing state, stored in Tauri state via `app.manage(Pricing::new())`
/// and shared by every price check (ADR-0004).
pub struct Pricing {
    client: reqwest::Client,
    cache: AsyncMutex<Caches>,
    rate: Mutex<RateLimit>,
    /// User-selected league override (T5 selector sets it); `None` = use the current
    /// challenge league resolved from the fetched list.
    league: Mutex<Option<String>>,
    /// The last item priced, so the T5 requery can re-price it with edited filters /
    /// a new league without the frontend round-tripping the whole item.
    last_item: Mutex<Option<ParsedItem>>,
}

impl Pricing {
    pub fn new() -> Self {
        // `build()` only configures the pool; no runtime needed until `send().await`.
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(12))
            .build()
            .expect("reqwest client builds with rustls");
        Pricing {
            client,
            cache: AsyncMutex::new(Caches::default()),
            rate: Mutex::new(RateLimit::default()),
            league: Mutex::new(None),
            last_item: Mutex::new(None),
        }
    }

    /// The warm HTTP client, shared with the mod-table download (plan 0005 T2).
    pub fn client(&self) -> reqwest::Client {
        self.client.clone()
    }

    /// Override the active league (T5 league selector). `None` reverts to auto
    /// (current challenge league). Persists to the next hotkey check too.
    pub fn set_league(&self, league: Option<String>) {
        *self.league.lock().unwrap_or_else(|e| e.into_inner()) = league;
    }

    /// Current IP-rate-limit lockout in seconds, or `None` if clear. Poison-recovering
    /// so a stray panic can never brick pricing (ADR-0004 never-panics guarantee).
    fn check_lockout(&self) -> Option<u64> {
        self.rate.lock().unwrap_or_else(|e| e.into_inner()).wait_secs()
    }

    /// Price a parsed item. Bulk currency/stackables resolve via poe.ninja (no GGG
    /// quota); gear and waystones go through the trade2 search+fetch path, gated by the
    /// IP-rate-limit lockout. Never panics — failures become an `Empty`/`Error`/
    /// `RateLimited` result the overlay renders as text.
    pub async fn price(&self, item: &ParsedItem) -> PriceResult {
        // Remember the item so T5's requery can re-price it with edited filters.
        *self.last_item.lock().unwrap_or_else(|e| e.into_inner()) = Some(item.clone());

        let snapshot = self.ensure_caches().await;
        let league = snapshot.league.clone();

        // Bulk intercept: stackables priced from poe.ninja (no GGG quota, not lockout-
        // gated). Waystones are bulk-classed but priced as gear, so they fall through.
        if item.is_bulk && !item.name.to_lowercase().contains("waystone") {
            if let Some(listing) =
                ninja::price_bulk(&self.client, &league, item, &snapshot.rates, snapshot.rates_label()).await
            {
                return bulk_result(item, &snapshot, listing);
            }
            // poe.ninja has no price for it — fall through to the trade2 auction path.
        }

        // Gear hits the GGG trade2 search/fetch — respect the IP lockout so we never
        // trip a ban.
        if let Some(wait) = self.check_lockout() {
            return PriceResult::message(
                &display_name(item),
                PriceStatus::RateLimited,
                format!("Rate limit approaching — wait {wait}s"),
                Some(&snapshot),
            );
        }

        gear::price_gear(&self.client, &league, item, &snapshot, &self.rate).await
    }

    /// The category price sheet (T9): everything poe.ninja tracks in one category for
    /// the active league, most valuable first. Zero GGG quota, so no lockout gate.
    /// Unknown labels fall back to the default category; empty entries = poe.ninja
    /// unreachable (the overlay renders a retry hint).
    pub async fn price_sheet(&self, category: &str) -> PriceSheet {
        let snapshot = self.ensure_caches().await;
        let (label, ninja_type, source) = ninja::SHEET_GROUPS
            .iter()
            .find_map(|g| g.categories.iter().find(|(l, _, _)| *l == category))
            .copied()
            .unwrap_or(ninja::SHEET_GROUPS[0].categories[0]);
        let sheet = match source {
            ninja::SheetSource::Exchange => {
                ninja::fetch_price_sheet(&self.client, &snapshot.league, &snapshot.rates, ninja_type)
                    .await
            }
            ninja::SheetSource::Items => {
                ninja::fetch_item_sheet(&self.client, &snapshot.league, &snapshot.rates, ninja_type)
                    .await
                    .map(|entries| ninja::SheetData { entries, rates: None })
            }
        }
        .unwrap_or_default();
        PriceSheet {
            league: snapshot.league.clone(),
            category: label.to_string(),
            groups: ninja::SHEET_GROUPS
                .iter()
                .map(|g| SheetGroupInfo {
                    name: g.name.to_string(),
                    categories: g.categories.iter().map(|(l, _, _)| l.to_string()).collect(),
                })
                .collect(),
            entries: sheet.entries,
            rates: sheet.rates,
            market: snapshot.market(),
        }
    }

    /// League and rates for the status line (plan 0004 T2), for the tools that carry
    /// no pricing payload (waystone, regex, idle).
    pub async fn market(&self) -> Market {
        self.ensure_caches().await.market()
    }

    /// Re-price the last-checked item with user-edited filters and/or a new league (the
    /// T5 toggles + league selector). Sets the league override (so a later hotkey check
    /// uses it too), then re-runs: bulk via poe.ninja for the new league, gear via the
    /// trade2 query built from the *edited* stats/base. Honors the IP lockout.
    pub async fn requery(
        &self,
        league: String,
        parsed_stats: Vec<ParsedStat>,
        base_properties: Vec<BaseProp>,
    ) -> PriceResult {
        self.set_league(Some(league));
        let snapshot = self.ensure_caches().await;
        let lg = snapshot.league.clone();

        let Some(item) = self
            .last_item
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        else {
            return PriceResult::message(
                "No item",
                PriceStatus::Error,
                "Nothing to requery — price-check an item first",
                Some(&snapshot),
            );
        };

        if item.is_bulk && !item.name.to_lowercase().contains("waystone") {
            if let Some(listing) =
                ninja::price_bulk(&self.client, &lg, &item, &snapshot.rates, snapshot.rates_label()).await
            {
                return bulk_result(&item, &snapshot, listing);
            }
        }

        if let Some(wait) = self.check_lockout() {
            // Thread the edited filters back (NOT PriceResult::message, which empties
            // them) so the overlay keeps the user's toggles/min-max to re-requery after
            // the wait — matching the reference's lockout path (backend.py).
            return PriceResult {
                status: PriceStatus::RateLimited,
                item: display_name(&item),
                message: Some(format!("Rate limit approaching — wait {wait}s")),
                listings: Vec::new(),
                total: None,
                parsed_stats,
                base_properties,
                market: Some(snapshot.market()),
                league: lg,
                leagues: snapshot.leagues,
                verdict: None,
                stack_value: None,
            };
        }

        gear::run_gear_query(
            &self.client,
            &lg,
            display_name(&item),
            parsed_stats,
            base_properties,
            &snapshot,
            &self.rate,
        )
        .await
    }

    /// Ensure the trade2 reference data + exchange rates are loaded and fresh, then
    /// hand back a cheap snapshot. All fetches are best-effort: a failure leaves the
    /// prior (or empty/seeded) value so pricing still runs, just less precisely. The
    /// active league is resolved here (leagues are fetched first, since the exchange
    /// rates and the search path both need a *valid* league).
    async fn ensure_caches(&self) -> CacheSnapshot {
        let mut c = self.cache.lock().await;

        if !fresh(&c.stats, TRADE_DATA_TTL) {
            if let Some(stats) = fetch_stats(&self.client).await {
                c.stats = Some((Instant::now(), Arc::new(stats)));
            } else if c.stats.is_none() {
                c.stats = Some((Instant::now(), Arc::new(Vec::new())));
            }
        }
        if !fresh(&c.items, TRADE_DATA_TTL) {
            if let Some(items) = fetch_items(&self.client).await {
                c.items = Some((Instant::now(), Arc::new(items)));
            } else if c.items.is_none() {
                c.items = Some((Instant::now(), Arc::new(Vec::new())));
            }
        }
        let leagues_ttl = match &c.leagues {
            Some((_, l)) if challenge_league(l).is_none() => LEAGUES_RECHECK_TTL,
            _ => TRADE_DATA_TTL,
        };
        if !fresh(&c.leagues, leagues_ttl) {
            if let Some(leagues) = fetch_leagues(&self.client).await {
                c.leagues = Some((Instant::now(), leagues));
            } else if c.leagues.is_none() {
                c.leagues = Some((Instant::now(), default_leagues()));
            }
        }

        let leagues = c
            .leagues
            .as_ref()
            .map(|(_, l)| l.clone())
            .unwrap_or_else(default_leagues);
        let league = self.resolve_league(&leagues);

        // Refetch exchange rates when stale OR when the league changed (rates are
        // league-specific). On success, replace wholesale — merging would leave the
        // previous league's values for currencies absent from the new overview.
        // poe.ninja first; when it has nothing for this league and we hold no poe.ninja
        // rates for it, GGG's hourly exchange digest (plan 0003 T6).
        let rates_stale = c.rates_at.is_none_or(|at| at.elapsed() >= RATES_TTL);
        let league_changed = c.rates_league.as_deref() != Some(league.as_str());
        if rates_stale || league_changed {
            let mut fetched = ninja::fetch_exchange_rates(&self.client, &league)
                .await
                .map(|r| (r, RateSource::Ninja));
            if fetched.is_none() && (league_changed || c.rates_source != Some(RateSource::Ninja)) {
                fetched = self
                    .exchange_rates(&mut c, &league)
                    .await
                    .map(|r| (r, RateSource::Exchange));
            }
            if let Some((rates, source)) = fetched {
                c.rates = rates;
                c.rates_at = Some(Instant::now());
                c.rates_league = Some(league.clone());
                c.rates_source = Some(source);
            } else if league_changed {
                // Refetch failed for a *different* league — never serve the prior
                // league's ratios as this one. Drop to neutral seeds and leave rates_at
                // unset so the next check retries.
                c.rates = seeded_rates();
                c.rates_at = None;
                c.rates_league = Some(league.clone());
                c.rates_source = None;
            }
        }

        let rates_age = c
            .rates_at
            .filter(|_| c.rates_league.as_deref() == Some(league.as_str()))
            .map(|at| at.elapsed());
        CacheSnapshot {
            stats: c.stats.as_ref().map(|(_, s)| s.clone()).unwrap_or_default(),
            items: c.items.as_ref().map(|(_, i)| i.clone()).unwrap_or_default(),
            rates: c.rates.clone(),
            leagues,
            league,
            rates_age,
            rates_source: c.rates_source,
        }
    }

    /// Rates for `league` from the last few hourly Currency Exchange digests, fetching
    /// only the hours not cached yet. `None` when the league has no Divine/Exalted trades
    /// in them.
    async fn exchange_rates(&self, c: &mut Caches, league: &str) -> Option<HashMap<String, f64>> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs();
        let hours = exchange::recent_hours(now);
        c.digests.retain(|h, _| hours.contains(h));
        for &h in &hours {
            if let std::collections::hash_map::Entry::Vacant(e) = c.digests.entry(h) {
                if let Some(d) = exchange::fetch_digest(&self.client, h).await {
                    e.insert(d);
                }
            }
        }
        let digests: Vec<&exchange::Digest> = hours.iter().filter_map(|h| c.digests.get(h)).collect();
        exchange::rates_from_digests(&digests, league)
    }

    /// The league to query: the user override if it is one of the current leagues,
    /// else the current challenge league, else the first fetched league, else the
    /// fallback.
    fn resolve_league(&self, leagues: &[String]) -> String {
        let override_ = self.league.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match override_ {
            Some(l) if leagues.contains(&l) => l,
            _ => challenge_league(leagues)
                .or_else(|| leagues.first())
                .cloned()
                .unwrap_or_else(|| DEFAULT_LEAGUE.to_string()),
        }
    }
}

/// Round to two decimal places, matching the reference's `round(x, 2)` display
/// (trailing zeros dropped by `f64`'s `Display`).
pub(crate) fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

impl Default for Pricing {
    fn default() -> Self {
        Self::new()
    }
}

fn default_leagues() -> Vec<String> {
    vec![DEFAULT_LEAGUE.to_string(), "Hardcore".to_string()]
}

/// The current softcore trade challenge league in a league list, if there is one:
/// the first entry that is not a permanent league (anything named Standard or
/// Hardcore, which also covers the permanent Early Access leagues) and not a
/// hardcore or solo-self-found variant. Chosen by name, not list position, because
/// neither poe.ninja nor GGG guarantees the challenge league is listed first.
fn challenge_league(leagues: &[String]) -> Option<&String> {
    leagues.iter().find(|l| {
        let n = l.to_lowercase();
        !(n.contains("standard")
            || n.contains("hardcore")
            || n.starts_with("hc ")
            || n.contains("ssf")
            || n.contains("solo self"))
    })
}

// --- Reference-data fetches ------------------------------------------------

async fn fetch_stats(client: &reqwest::Client) -> Option<Vec<StatEntry>> {
    let resp = client
        .get("https://www.pathofexile.com/api/trade2/data/stats")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: StatsResponse = resp.json().await.ok()?;
    Some(
        body.result
            .into_iter()
            .flat_map(|c| c.entries)
            .collect(),
    )
}

async fn fetch_items(client: &reqwest::Client) -> Option<Vec<String>> {
    let resp = client
        .get("https://www.pathofexile.com/api/trade2/data/items")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: ItemsResponse = resp.json().await.ok()?;
    let mut types: Vec<String> = body
        .result
        .into_iter()
        .flat_map(|c| c.entries)
        .filter_map(|e| e.type_)
        .filter(|t| !t.is_empty())
        .collect();
    // Longest-first so `get_base_name` prefers the most specific substring match.
    types.sort_by_key(|b| std::cmp::Reverse(b.len()));
    Some(types)
}

/// The league list, from poe.ninja (clean economy-league names) or the GGG trade2
/// list. poe.ninja is preferred, but if it lists no challenge league while GGG does
/// (poe.ninja not yet indexing a league on launch day), GGG's list wins: trade2
/// search works from minute one, and bulk pricing falls through to it.
async fn fetch_leagues(client: &reqwest::Client) -> Option<Vec<String>> {
    let ninja = fetch_ninja_leagues(client).await;
    if ninja.as_deref().is_some_and(|l| challenge_league(l).is_some()) {
        return ninja;
    }
    match fetch_ggg_leagues(client).await {
        Some(ggg) if ninja.is_none() || challenge_league(&ggg).is_some() => Some(ggg),
        _ => ninja,
    }
}

async fn fetch_ninja_leagues(client: &reqwest::Client) -> Option<Vec<String>> {
    let resp = client
        .get("https://poe.ninja/poe2/api/data/index-state")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: serde_json::Value = resp.json().await.ok()?;
    let leagues: Vec<String> = v
        .get("economyLeagues")
        .and_then(|l| l.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|l| l.get("name").and_then(|n| n.as_str()))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    (!leagues.is_empty()).then_some(leagues)
}

/// GGG trade2 league list (poe2 realm only).
async fn fetch_ggg_leagues(client: &reqwest::Client) -> Option<Vec<String>> {
    let resp = client
        .get("https://www.pathofexile.com/api/trade2/data/leagues")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: serde_json::Value = resp.json().await.ok()?;
    let leagues: Vec<String> = v
        .get("result")
        .and_then(|r| r.as_array())
        .map(|arr| {
            arr.iter()
                .filter(|l| l.get("realm").and_then(|r| r.as_str()) == Some("poe2"))
                .filter_map(|l| l.get("id").and_then(|i| i.as_str()))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    (!leagues.is_empty()).then_some(leagues)
}

#[cfg(test)]
mod league_tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn challenge_league_is_picked_by_name_not_position() {
        let l = list(&[
            "Standard",
            "Hardcore",
            "Early Access Standard",
            "HC Conquerors of Wraeclast",
            "Conquerors of Wraeclast",
        ]);
        assert_eq!(challenge_league(&l).unwrap(), "Conquerors of Wraeclast");
    }

    #[test]
    fn between_leagues_resolves_to_first_listed() {
        let l = list(&["Standard", "Hardcore"]);
        assert!(challenge_league(&l).is_none());
        assert_eq!(Pricing::new().resolve_league(&l), "Standard");
    }

    #[test]
    fn user_override_wins_only_while_it_exists() {
        let p = Pricing::new();
        let l = list(&["Standard", "Conquerors of Wraeclast"]);
        p.set_league(Some("Standard".into()));
        assert_eq!(p.resolve_league(&l), "Standard");
        p.set_league(Some("Runes of Aldur".into())); // ended league
        assert_eq!(p.resolve_league(&l), "Conquerors of Wraeclast");
    }
}

#[cfg(test)]
mod payload_tests {
    //! Plan 0004 T2 (league and rates on every payload) and T3 (stack value).
    use super::*;

    fn snapshot(live: bool) -> CacheSnapshot {
        let mut rates = seeded_rates();
        rates.insert("divine".into(), 945.7);
        rates.insert("chaos".into(), 158.88);
        CacheSnapshot {
            stats: Arc::new(Vec::new()),
            items: Arc::new(Vec::new()),
            rates,
            leagues: vec!["Standard".into(), "Hardcore".into()],
            league: "Standard".into(),
            rates_age: live.then(|| Duration::from_secs(4 * 60 + 30)),
            rates_source: live.then_some(RateSource::Ninja),
        }
    }

    fn unit(exalt_val: f64, display: &str) -> Listing {
        Listing {
            display: display.into(),
            exalt_val,
            age: "poe.ninja avg".into(),
            age_hours: None,
        }
    }

    fn stack(name: &str, size: &str) -> ParsedItem {
        parse_item(&format!(
            "Item Class: Stackable Currency\nRarity: Currency\n{name}\n--------\n{size}"
        ))
        .unwrap()
    }

    #[test]
    fn market_carries_live_rates_and_their_age() {
        let m = snapshot(true).market();
        assert_eq!(m.league, "Standard");
        assert_eq!(m.leagues, vec!["Standard", "Hardcore"]);
        assert_eq!((m.divine, m.chaos, m.rates_age_mins), (Some(945.7), Some(158.88), Some(4)));
    }

    #[test]
    fn market_rates_are_absent_not_zero_without_poe_ninja() {
        let m = snapshot(false).market();
        assert_eq!((m.divine, m.chaos, m.rates_age_mins), (None, None, None));
        assert_eq!(m.league, "Standard");
    }

    #[test]
    fn every_price_result_carries_the_market() {
        let snap = snapshot(true);
        let item = stack("Chaos Orb", "Stack Size: 1/10");
        let bulk = bulk_result(&item, &snap, unit(158.88, "158.88 E"));
        assert_eq!(bulk.market, Some(snap.market()));
        let msg = PriceResult::message("x", PriceStatus::RateLimited, "wait", Some(&snap));
        assert_eq!(msg.market, Some(snap.market()));
        assert_eq!((msg.league.as_str(), msg.leagues.len()), ("Standard", 2));
        // Unparsed clipboard: no snapshot was taken, so no market to report.
        assert_eq!(PriceResult::invalid().market, None);
    }

    #[test]
    fn stack_size_is_parsed_from_the_copy() {
        assert_eq!(stack("Chaos Orb", "Stack Size: 12/40").stack_size, Some(12));
        assert_eq!(stack("Chaos Orb", "Stack Size: 1,234/5,000").stack_size, Some(1234));
        assert_eq!(stack("Chaos Orb", "Reroll a Rare item").stack_size, None);
    }

    #[test]
    fn bulk_result_values_the_whole_stack() {
        let snap = snapshot(true);
        let b = bulk_result(&stack("Chaos Orb", "Stack Size: 12/40"), &snap, unit(158.88, "158.88 E"))
            .stack_value
            .unwrap();
        assert_eq!((b.count, b.total), (12, 1906.56));
        assert_eq!(b.total_display, "2.02 D");

        let one = bulk_result(&stack("Chaos Orb", "Stack Size: 1/40"), &snap, unit(158.88, "158.88 E"));
        assert_eq!(one.stack_value.unwrap().count, 1);
        let none = bulk_result(&stack("Chaos Orb", "Reroll"), &snap, unit(158.88, "158.88 E"));
        assert_eq!(none.stack_value.unwrap().count, 1);
    }

    #[test]
    fn a_divine_stack_is_valued_in_exalts() {
        // "3 Divine Orbs are worth 3 D" says nothing; the unit price is in exalts too.
        let snap = snapshot(true);
        let b = bulk_result(&stack("Divine Orb", "Stack Size: 3/20"), &snap, unit(945.7, "945.7 E"))
            .stack_value
            .unwrap();
        assert_eq!(b.total_display, "2837.1 E");
    }

    #[test]
    fn gear_results_carry_no_stack_value() {
        let snap = snapshot(true);
        let r = PriceResult::message("x", PriceStatus::Empty, "none", Some(&snap));
        assert_eq!(r.stack_value, None);
    }
}

#[cfg(test)]
mod net_tests {
    //! Live end-to-end smoke tests against poe.ninja + the GGG trade2 API. `#[ignore]`d
    //! so normal `cargo test` stays offline; run with `cargo test -- --ignored`.
    use super::*;

    fn currency(name: &str) -> ParsedItem {
        parse_item(&format!(
            "Item Class: Stackable Currency\nRarity: Currency\n{name}\n--------\nStack Size: 1/10"
        ))
        .unwrap()
    }

    #[test]
    #[ignore = "hits live poe.ninja"]
    fn smoke_bulk_divine_and_chaos() {
        let p = Pricing::new();
        let div = tauri::async_runtime::block_on(p.price(&currency("Divine Orb")));
        eprintln!("Divine Orb → {:?} {:?}", div.status, div.listings);
        assert_eq!(div.status, PriceStatus::Success);
        // Plan 0003 T9: a divine is priced in exalts ("1 D" said nothing).
        assert!(div.listings[0].display.ends_with(" E"));

        let chaos = tauri::async_runtime::block_on(p.price(&currency("Chaos Orb")));
        eprintln!("Chaos Orb → {:?} {:?}", chaos.status, chaos.listings);
        assert_eq!(chaos.status, PriceStatus::Success);
        assert!(chaos.listings[0].exalt_val > 0.0);
        assert!(chaos.listings[0].display.ends_with('E'));

        // Plan 0004 T2/T3: live rates on the result, and a stack value.
        let m = chaos.market.clone().unwrap();
        eprintln!("market → {m:?} stack → {:?}", chaos.stack_value);
        assert!(m.divine.is_some_and(|d| d > 1.0) && m.chaos.is_some_and(|c| c > 0.0));
        let stack = tauri::async_runtime::block_on(p.price(
            &parse_item("Item Class: Stackable Currency\nRarity: Currency\nChaos Orb\n--------\nStack Size: 7/10").unwrap(),
        ));
        assert_eq!(stack.stack_value.unwrap().count, 7);
    }

    #[test]
    #[ignore = "hits the live GGG trade2 search+fetch API (uses rate-limit budget)"]
    fn smoke_gear_rare_body_armour() {
        // "Requires: Level" is metadata (skipped); each resistance maps to its own
        // per-element pseudo, life into pseudo total life.
        let text = "Item Class: Body Armours\n\
            Rarity: Rare\n\
            Doom Shell\n\
            Grand Regalia\n\
            --------\n\
            Energy Shield: 200\n\
            --------\n\
            Requirements:\n\
            Requires: Level 65, 159 Int\n\
            --------\n\
            Item Level: 82\n\
            --------\n\
            +89 to maximum Life\n\
            +45% to Fire Resistance\n\
            +30% to Cold Resistance";
        let item = parse_item(text).unwrap();
        let p = Pricing::new();
        let r = tauri::async_runtime::block_on(p.price(&item));
        eprintln!(
            "gear → status={:?} msg={:?} listings={} stats={:?}",
            r.status,
            r.message,
            r.listings.len(),
            r.parsed_stats.iter().map(|s| (&s.id, &s.min)).collect::<Vec<_>>()
        );
        // The round-trip + serde must succeed (no Error status); a real query returns
        // Success or Empty depending on current listings.
        assert!(matches!(r.status, PriceStatus::Success | PriceStatus::Empty));
        // Plan 0004 T1: listings come with an age in hours and a verdict over them.
        eprintln!(
            "verdict={:?} ages={:?}",
            r.verdict,
            r.listings.iter().map(|l| (&l.display, l.age_hours)).collect::<Vec<_>>()
        );
        if r.status == PriceStatus::Success {
            assert!(r.verdict.is_some());
            assert!(r.listings.iter().all(|l| l.age_hours.is_some()));
        }
        // Life + each resistance mapped to its own per-element pseudo (no combined total).
        assert!(r
            .parsed_stats
            .iter()
            .any(|s| s.id == "pseudo.pseudo_total_fire_resistance"));
        assert!(r
            .parsed_stats
            .iter()
            .any(|s| s.id == "pseudo.pseudo_total_cold_resistance"));
        assert!(r.parsed_stats.iter().any(|s| s.id == "pseudo.pseudo_total_life"));
    }

    #[test]
    #[ignore = "hits the live GGG trade2 search+fetch API (uses rate-limit budget)"]
    fn smoke_requery_with_edited_filters() {
        let text = "Item Class: Body Armours\n\
            Rarity: Rare\n\
            Doom Shell\n\
            Grand Regalia\n\
            --------\n\
            Item Level: 82\n\
            --------\n\
            +89 to maximum Life\n\
            +45% to Fire Resistance\n\
            +30% to Cold Resistance";
        let item = parse_item(text).unwrap();
        let p = Pricing::new();
        let first = tauri::async_runtime::block_on(p.price(&item));
        assert!(matches!(first.status, PriceStatus::Success | PriceStatus::Empty));

        // Requery with every stat filter toggled off (base-category only) on the
        // resolved league — exercises run_gear_query from edited filters + last_item.
        let mut stats = first.parsed_stats.clone();
        for s in &mut stats {
            s.active = false;
        }
        let r = tauri::async_runtime::block_on(p.requery(
            first.league.clone(),
            stats,
            first.base_properties.clone(),
        ));
        eprintln!("requery → status={:?} listings={}", r.status, r.listings.len());
        assert!(matches!(r.status, PriceStatus::Success | PriceStatus::Empty));
    }

    #[test]
    #[ignore = "hits the live GGG trade2 search+fetch API (uses rate-limit budget)"]
    fn smoke_property_filters() {
        // Plan 0003 T4: a weapon prices with its DPS filter on, then every property
        // filter id the query can send goes out at once — trade2 must accept the
        // search (Success/Empty), never 400. A corrupted waystone pins its tier.
        let p = Pricing::new();
        // Torment Thirst: its Artillery Bow base still exists (Victory Bane's "Advanced
        // Cultist Bow" is a pre-1.0 base trade2 no longer knows).
        let bow = parse_item(include_str!("fixtures/bow_torment_thirst.txt")).unwrap();
        let first = tauri::async_runtime::block_on(p.price(&bow));
        eprintln!("bow → {:?} {:?} total={:?}", first.status, first.message, first.total);
        assert!(matches!(first.status, PriceStatus::Success | PriceStatus::Empty));
        assert!(first.base_properties.iter().any(|b| b.id == "dps" && b.active));

        let mut props = first.base_properties.clone();
        for (id, value, min, max) in [
            ("ar", "", "1", ""),
            ("ev", "", "1", ""),
            ("es", "", "1", ""),
            ("block", "", "1", ""),
            ("spirit", "", "1", ""),
            ("map_tier", "", "1", "16"),
            ("corrupted", "false", "", ""),
            ("mirrored", "false", "", ""),
            ("sanctified", "false", "", ""),
            ("identified", "true", "", ""),
        ] {
            props.push(BaseProp {
                id: id.into(),
                text: id.into(),
                value: value.into(),
                min: min.into(),
                max: max.into(),
                active: true,
            });
        }
        for b in &mut props {
            b.active = true;
        }
        let r = tauri::async_runtime::block_on(p.requery(
            first.league.clone(),
            first.parsed_stats.clone(),
            props,
        ));
        eprintln!("all filters → {:?} {:?}", r.status, r.message);
        assert!(matches!(r.status, PriceStatus::Success | PriceStatus::Empty));

        let way = parse_item(include_str!("fixtures/waystone_profane_bearings.txt")).unwrap();
        let w = tauri::async_runtime::block_on(p.price(&way));
        eprintln!("waystone → {:?} {:?} total={:?}", w.status, w.message, w.total);
        assert!(matches!(w.status, PriceStatus::Success | PriceStatus::Empty));
    }
}

#[cfg(test)]
mod rate_tests {
    use super::*;
    use reqwest::header::{HeaderMap, HeaderValue};

    fn headers(rules: &str, state: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("X-Rate-Limit-Ip", HeaderValue::from_str(rules).unwrap());
        h.insert("X-Rate-Limit-Ip-State", HeaderValue::from_str(state).unwrap());
        h
    }

    #[test]
    fn arm_secs_extends_but_never_shortens() {
        let mut r = RateLimit::default();
        r.arm_secs(60);
        assert!((59..=60).contains(&r.wait_secs().unwrap()));
        r.arm_secs(5); // shorter — must not replace the live 60s lockout
        assert!(r.wait_secs().unwrap() >= 59);
    }

    #[test]
    fn hostile_header_clamps_and_never_panics() {
        let mut r = RateLimit::default();
        // Absurd window with limit 1 → window/limit is enormous; must clamp, not panic.
        r.apply_headers(&headers("1:99999999999999999999:0", "5:10:0"));
        assert!((3599..=3600).contains(&r.wait_secs().unwrap()));
    }

    #[test]
    fn active_restriction_field_arms_lockout() {
        let mut r = RateLimit::default();
        // State field 2 = 120s of restriction already in force (limit not near cap).
        r.apply_headers(&headers("8:10:0", "0:10:120"));
        assert!((119..=120).contains(&r.wait_secs().unwrap()));
    }

    #[test]
    fn clear_when_under_limit() {
        let mut r = RateLimit::default();
        r.apply_headers(&headers("8:10:0", "2:10:0"));
        assert_eq!(r.wait_secs(), None);
    }
}
