<script setup lang="ts">
// The overlay UI, "Rail" layout (plan 0004, design deck round 2). One framed panel: a
// tool rail on the left (Price, Craft, Sheet, Waystone, Regex), the active tool's header plate
// and body, and a status line with the league picker and currency rates at the bottom.
//
// Pricing contract (ADR-0004):
//   price-check-loading → item name (string); show the Price tool while pricing runs
//   price-check-result  → PriceResult; verdict, price axis, folded filters, listings
//   price-check-danger  → DangerReport; the Waystone tool (ADR-0005)
//   show-runes / show-regex → open the Sheet / Regex tool
// Craft contract (plan 0005 T7):
//   craft-check-result  → CraftResult; the Craft tool: verdict, wish list, moves
//   craft-check-price   → PriceResult for a Skip; shown under it, and in the Price tool
//   read-tab-result     → ReadTabResult: what the read-tab key captured (plan 0005 T8)
// Requery stays an explicit "Search again" (auto-requery per keystroke would risk the
// GGG IP limit); a league change requeries directly, being one deliberate action.
import { computed, h, onMounted, onUnmounted, ref, type FunctionalComponent } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

interface Listing {
  display: string;
  exaltVal: number;
  age: string;
  ageHours: number | null;
}
interface ParsedStat {
  id: string;
  text: string;
  tier: number | null;
  value: number | null;
  min: string;
  max: string;
  active: boolean;
}
interface BaseProp {
  id: string;
  text: string;
  value: string;
  min: string;
  max: string;
  active: boolean;
}
interface Verdict {
  low: number;
  high: number;
  lowDisplay: string;
  highDisplay: string;
  leftOut: number;
  leftOutFrom: string | null;
}
interface Market {
  league: string;
  leagues: string[];
  divine: number | null; // exalts per Divine Orb; null = no live rates yet
  chaos: number | null; // exalts per Chaos Orb
  ratesAgeMins: number | null;
  ratesSource: "ninja" | "exchange" | null; // poe.ninja, or GGG's hourly exchange digest
}
interface StackValue {
  count: number;
  total: number;
  totalDisplay: string;
}
interface PriceResult {
  status: "success" | "empty" | "rateLimited" | "error";
  item: string;
  message: string | null;
  listings: Listing[];
  total: number | null;
  parsedStats: ParsedStat[];
  baseProperties: BaseProp[];
  league: string;
  leagues: string[];
  verdict: Verdict | null;
  market: Market | null;
  stackValue: StackValue | null; // set on poe.ninja (bulk) results only
}
type DangerLevel = "safe" | "caution" | "dangerous" | "deadly";
interface DangerFlag {
  severity: DangerLevel;
  label: string;
  matched: string;
  why: string;
}
interface DangerReport {
  item: string;
  level: DangerLevel;
  flags: DangerFlag[];
  unflagged: number;
}
interface Pattern {
  label: string;
  regex: string;
  note: string;
}
interface Category {
  name: string;
  patterns: Pattern[];
}
interface Cheatsheet {
  categories: Category[];
  charLimit: number;
}
interface SheetEntry {
  name: string;
  display: string;
  exaltVal: number;
}
interface SheetGroup {
  name: string;
  categories: string[];
}
interface PriceSheet {
  league: string;
  category: string;
  groups: SheetGroup[];
  entries: SheetEntry[];
  rates: string | null; // "1 D = N E · N C · 1 C = N E", Currency sheet only
  market: Market;
}
type Tool = "price" | "craft" | "sheet" | "way" | "regex";

// --- Craft tool (plan 0005 T7): mirrors CraftResult in src-tauri/src/craft.rs --------
type CraftLevel = "craft" | "maybe" | "skip";
interface CraftRow {
  family: string;
  label: string;
  need: "must" | "nice";
  minTier: number | null;
  tiers: number; // tiers on this base; 0 when it never rolls here
  onItem: number | null;
  reach: number | null;
  worn: (number | null)[];
}
interface CraftMove {
  item: string;
  verb: string; // "adds", "can add" or "can lock"
  hits: { label: string; must: boolean }[];
  atRisk: string[];
  source: string;
}
interface CraftResult {
  status: "empty" | "ok" | "noItem" | "notGear" | "needsAdvancedCopy" | "unknownItem" | "noModData";
  message: string | null;
  notice: string | null; // the outcome of the last edit, when it needs saying
  item: string;
  rarity: string;
  slot: string | null;
  slotName: string;
  verdict: {
    level: CraftLevel;
    reasons: { level: CraftLevel; text: string }[];
    notes: string[];
    rows: CraftRow[];
  } | null;
  moves: {
    groups: { group: "certain" | "narrowing" | "random"; moves: CraftMove[] }[];
    noHelp: string[];
    blocked: { item: string; why: string }[];
  } | null;
  dps: number | null;
  worn: { name: string; dps: number | null }[];
  wornMax: number;
  isWorn: boolean;
  profiles: string[];
  profile: string;
  listError: string | null; // the wish-list file can't be read: editing is off
  gameVersion: string | null;
}
// The read-tab key's one capture (plan 0005 T8): src-tauri/src/capture.rs ReadTabResult.
interface ReadTabResult {
  status: "ok" | "blank" | "unavailable" | "failed";
  message: string;
  width: number;
  height: number;
  millis: number;
}
interface FamilyHit {
  family: string;
  label: string;
  side: "prefix" | "suffix";
  tiers: number;
}
const LEVEL_WORD: Record<CraftLevel, string> = { craft: "Craft", maybe: "Maybe", skip: "Skip" };
const GROUP_TITLE: Record<string, string> = {
  certain: "Certain: adds a missing mod at its minimum tier",
  narrowing: "Narrowing: only the higher tiers can roll",
  random: "Random",
};

// Base properties searched as a numeric range, edited with a bound like a stat row.
// Mirrors `range_filter` in src-tauri/src/trade/gear.rs.
const RANGE_PROPS = new Set([
  "ilvl",
  "gemLevel",
  "quality",
  "sockets",
  "gem_sockets",
  "dps",
  "pdps",
  "edps",
  "ar",
  "ev",
  "es",
  "block",
  "spirit",
  "map_tier",
]);

// --- Prices: a number, a coin mark and the unit players write (ex, div, c) ---------
// The backend's display text keeps its E / D / C letters; this draws them. Other
// currency letters (A, R, V, …) stay as text.
const UNIT: Record<string, string> = { E: "ex", D: "div", C: "c" };
const PRICE_RE = /(\d[\d.,]*(?:[–/]\d[\d.,]*)?) (E|D|C)\b/g;
type Seg = string | { n: string; u: string };
function priceSegs(text: string): Seg[] {
  const out: Seg[] = [];
  let at = 0;
  for (const m of text.matchAll(PRICE_RE)) {
    if (m.index! > at) out.push(text.slice(at, m.index));
    out.push({ n: m[1], u: UNIT[m[2]] });
    at = m.index! + m[0].length;
  }
  if (at < text.length) out.push(text.slice(at));
  return out;
}
const Price: FunctionalComponent<{ text: string }> = (props) =>
  h(
    "span",
    { class: "p" },
    priceSegs(props.text).map((s) =>
      typeof s === "string"
        ? s
        : h("span", { class: "amt" }, [
            s.n,
            h("i", { class: ["coin", s.u], "aria-hidden": "true" }),
            h("b", s.u),
          ]),
    ),
  );
Price.props = ["text"];

const num = (v: number) =>
  v >= 100 ? String(Math.round(v * 10) / 10) : String(Math.round(v * 100) / 100);

// --- State ---------------------------------------------------------------------------
const tool = ref<Tool>("price");
const itemName = ref("");
const loading = ref(false); // initial price check in flight
const busy = ref(false); // requery in flight
const result = ref<PriceResult | null>(null);
const danger = ref<DangerReport | null>(null);
const cheatsheet = ref<Cheatsheet | null>(null);
const priceSheet = ref<PriceSheet | null>(null);
const sheetFilter = ref("");
const sheetBusy = ref(false); // category switch in flight
const copiedRegex = ref(""); // the pattern just copied, for the "Copied" label
const stats = ref<ParsedStat[]>([]);
const baseProps = ref<BaseProp[]>([]);
const market = ref<Market | null>(null);
const selectedLeague = ref("");
const leagueBusy = ref(false);
const filtersOpen = ref(false); // the item lines, folded into one sentence by default
const prevVerdict = ref(""); // the verdict before the last "Search again", struck through
const craft = ref<CraftResult | null>(null);
const craftPrice = ref<PriceResult | null>(null); // a Skip's price, from the craft check
const craftBusy = ref(false); // a craft command in flight
const craftQuery = ref("");
const craftHits = ref<FamilyHit[]>([]);
let searchGen = 0; // a newer keystroke's search wins
const profileEdit = ref<"" | "new" | "rename">("");
const profileName = ref("");
const readTab = ref<ReadTabResult | null>(null);
// Monotonic tokens: a fresh price check bumps `reqGen` so a slow in-flight requery for
// the previous item can't overwrite the new one; `sheetGen` does the same for sheet
// loads (a hotkey reopen vs a category switch still in flight).
const reqGen = ref(0);
let sheetGen = 0;
// Rate-limit countdown, seconds remaining. Display + affordance gating only — the
// backend lockout stays the source of truth.
const rateWait = ref(0);
let rateTimer: number | undefined;
const unlisten: UnlistenFn[] = [];
// Which bound a filter row edits: "max" for a reduced/negative stat (the backend seeds
// its bound on the max side), else "min". Fixed per result so clearing the field never
// flips it.
const boundOf = new WeakMap<object, "min" | "max">();

function stopCountdown() {
  if (rateTimer !== undefined) {
    clearInterval(rateTimer);
    rateTimer = undefined;
  }
  rateWait.value = 0;
}

function startCountdown(secs: number) {
  stopCountdown();
  rateWait.value = secs;
  rateTimer = window.setInterval(() => {
    if (rateWait.value <= 1) stopCountdown();
    else rateWait.value--;
  }, 1000);
}

// --- Derived -------------------------------------------------------------------------
const leagues = computed(() => market.value?.leagues ?? []);
const hasFilters = computed(() => stats.value.length > 0 || baseProps.value.length > 0);
const optionProps = computed(() => baseProps.value.filter((b) => !RANGE_PROPS.has(b.id)));
const rangeProps = computed(() => baseProps.value.filter((b) => RANGE_PROPS.has(b.id)));
const dpsText = computed(() => baseProps.value.find((b) => b.id === "dps")?.text ?? "");
const isBulk = computed(() => !!result.value?.stackValue);

// Header plate tint, as the game tints its tooltips by rarity.
const rarity = computed(() => {
  const r = baseProps.value.find((b) => b.id === "rarity")?.value.toLowerCase() ?? "";
  return ["magic", "rare", "unique"].includes(r) ? r : "";
});

// PoE2 tooltips stack a rare/unique name over its base type; the backend sends
// "Name (Base Type)", so split it back apart. Waystones split the same way.
function splitName(full: string): string[] {
  const m = full.match(/^(.*) \((.+)\)$/);
  return m ? [m[1], m[2]] : [full];
}
const nameParts = computed(() => splitName(itemName.value));
const wayParts = computed(() => splitName(danger.value?.item ?? ""));

// Verdict as display text, e.g. "40–45 E", or "900 E – 1.06 D" across units.
function rangeText(v: Verdict): string {
  if (v.lowDisplay === v.highDisplay) return v.lowDisplay;
  const [a, ua] = v.lowDisplay.split(" ");
  const [b, ub] = v.highDisplay.split(" ");
  return ua === ub ? `${a}–${b} ${ua}` : `${v.lowDisplay} – ${v.highDisplay}`;
}
const verdictText = computed(() => (result.value?.verdict ? rangeText(result.value.verdict) : ""));

// The verdict's left-out listing is the cheapest priced one.
const leftOutAge = computed(() => {
  if (!result.value?.verdict?.leftOut) return "";
  return result.value.listings.find((l) => l.exaltVal > 0)?.age ?? "";
});

// A listing left out of the verdict: everything priced under its low end.
function isStale(l: Listing): boolean {
  const v = result.value?.verdict;
  return !!v && l.exaltVal > 0 && l.exaltVal < v.low;
}

// Exalt value as short axis text: in div at or over one divine, else in ex.
function axisText(v: number): string {
  const d = market.value?.divine;
  return d && v >= d ? `${num(v / d)} div` : `${num(v)} ex`;
}

// Backend display text as axis text: "40 E" → "40 ex", "1.06 D" → "1.06 div".
const unitText = (display: string) => display.replace(/ (E|D|C)\b/g, (_, u) => ` ${UNIT[u]}`);

// The price axis: every fetched listing as a mark on a log scale, the verdict range
// bracketed. Bright marks were listed within 12 h, dim ones within 3 days; hollow
// marks are older. The verdict's label and ticks use the plate's own text, so the two
// always agree; the cheapest and dearest ticks convert with the status line's rate.
const axis = computed(() => {
  const v = result.value?.verdict;
  const ls = (result.value?.listings ?? [])
    .filter((l) => l.exaltVal > 0)
    .sort((a, b) => a.exaltVal - b.exaltVal);
  if (!v || !ls.length) return null;
  const [W, H, L, R] = [388, 104, 14, 14];
  const min = ls[0].exaltVal;
  const max = ls[ls.length - 1].exaltVal;
  const lo = Math.log(min * 0.9);
  const hi = Math.log(max * 1.08);
  const x = (p: number) => L + ((Math.log(p) - lo) / (hi - lo)) * (W - L - R);
  let lastX = -99;
  let lvl = 0;
  const dots = ls.map((l) => {
    const px = x(l.exaltVal);
    lvl = px - lastX < 11 ? lvl + 1 : 0;
    if (lvl === 0) lastX = px;
    const hrs = l.ageHours;
    const kind = hrs !== null && hrs >= 72 ? "old" : hrs !== null && hrs <= 12 ? "fresh" : "mid";
    return {
      cx: lastX,
      cy: 58 - Math.min(lvl, 3) * 12,
      kind,
      title: `${l.display}, listed ${l.age || "at an unknown time"} ago`,
    };
  });
  // Verdict ends first, so a crowded axis drops the outer ticks, not the range.
  const ticks: { x: number; label: string }[] = [];
  for (const [t, text] of [
    [v.low, unitText(v.lowDisplay)],
    [v.high, unitText(v.highDisplay)],
    [min, axisText(min)],
    [max, axisText(max)],
  ] as const) {
    const tx = x(t);
    if (ticks.every((k) => Math.abs(k.x - tx) >= 34)) ticks.push({ x: tx, label: text });
  }
  const a = Math.max(2, x(v.low) - 8);
  const b = Math.min(W - 2, x(v.high) + 8);
  const label = unitText(verdictText.value);
  const labelX = Math.min(Math.max((a + b) / 2, 40), W - 40);
  return { W, H, L, R, dots, ticks, a, b, label, labelX, axisY: 70 };
});

// The filters folded into one sentence: what the search matches right now.
function shortProp(text: string): string {
  return text.replace(/\s*\(.*\)$/, "").replace(/:?\s*[\d.]+%?$/, "");
}
function shortStat(text: string): string {
  return text
    .replace(/[+-]?\d+(\.\d+)?%?/g, "")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^to /, "");
}
function boundText(row: { min: string; max: string }): string {
  if (row.min && row.max) return row.min === row.max ? ` ${row.min}` : ` ${row.min}–${row.max}`;
  if (row.min) return ` ${row.min}+`;
  if (row.max) return ` up to ${row.max}`;
  return "";
}
const summary = computed(() => {
  const on: { text: string; mod: boolean }[] = [
    ...optionProps.value.filter((b) => b.active).map((b) => ({ text: b.text, mod: false })),
    ...rangeProps.value
      .filter((b) => b.active)
      .map((b) => ({ text: shortProp(b.text) + boundText(b), mod: false })),
    ...stats.value
      .filter((s) => s.active)
      .map((s) => ({ text: shortStat(s.text) + boundText(s), mod: true })),
  ];
  const n = optionProps.value.length + rangeProps.value.length + stats.value.length;
  return { on, n };
});

const listedText = computed(() => {
  const r = result.value;
  if (!r) return "";
  const n = r.total ?? r.listings.length;
  return `${n} listed in ${r.league}`;
});

// The message in the plate when there is no verdict to show.
const plateMessage = computed(() => {
  const r = result.value;
  if (!r) return { text: "", cls: "" };
  if (r.status === "rateLimited")
    return {
      text:
        rateWait.value > 0
          ? `Trade site rate limit. Search again in ${rateWait.value}s.`
          : "Rate limit cleared. You can search again.",
      cls: "warn",
    };
  if (r.status === "error") return { text: r.message || "Something went wrong.", cls: "err" };
  if (hasFilters.value) return { text: "No listings match. Untick a line and search again.", cls: "" };
  return { text: r.message || "No listings.", cls: "" };
});

const ratesAge = computed(() => {
  const m = market.value?.ratesAgeMins;
  return m ? `${m} min ago` : "just now";
});
// Rates refresh every 15 minutes when used (RATES_TTL); older means the source stopped
// answering, which is the only time the age is worth the space.
const ratesOld = computed(() => (market.value?.ratesAgeMins ?? 0) > 15);
// GGG's digest covers completed hours only, so its rates are up to a few hours old.
const ratesTitle = computed(() =>
  market.value?.ratesSource === "exchange"
    ? `Rates from GGG's Currency Exchange (last 3 hours; poe.ninja has none for this league yet), fetched ${ratesAge.value}`
    : `Rates from poe.ninja, fetched ${ratesAge.value}`,
);

const chaosValue = computed(() => {
  const r = result.value;
  const c = market.value?.chaos;
  if (!r?.stackValue || !c || !r.listings.length || /^chaos orb$/i.test(r.item)) return "";
  return `${num(r.listings[0].exaltVal / c)} C`;
});

// "N flagged mods: …" counts mod lines, each at its worst severity: one line can match
// several rules, and a combo flag belongs to no single line, so it is named apart.
const SEVERITY_ORDER: DangerLevel[] = ["deadly", "dangerous", "caution"];
const flagCounts = computed(() => {
  const d = danger.value;
  if (!d) return "";
  const worst = new Map<string, DangerLevel>();
  for (const f of d.flags) {
    if (!f.matched) continue;
    const prev = worst.get(f.matched);
    if (!prev || SEVERITY_ORDER.indexOf(f.severity) < SEVERITY_ORDER.indexOf(prev)) {
      worst.set(f.matched, f.severity);
    }
  }
  const parts = SEVERITY_ORDER.map((sev) => [sev, [...worst.values()].filter((v) => v === sev).length] as const)
    .filter(([, n]) => n > 0)
    .map(([sev, n]) => `${n} ${sev}`);
  const combos = d.flags.filter((f) => !f.matched).length;
  const n = worst.size;
  const head = n ? `${n} flagged ${n === 1 ? "mod" : "mods"}: ${parts.join(", ")}` : "";
  const tail = combos ? `${combos} deadly ${combos === 1 ? "combination" : "combinations"}` : "";
  return [head, tail].filter(Boolean).join(" · ");
});

// Sheet-name matching ignores case and apostrophes: poe.ninja ids lose the apostrophe
// ("Craiceanns"), so a user typing the in-game "Craiceann's" must still hit.
const filteredEntries = computed(() => {
  const sheet = priceSheet.value;
  if (!sheet) return [];
  const q = sheetFilter.value.toLowerCase().replace(/'/g, "").trim();
  if (!q) return sheet.entries;
  return sheet.entries.filter((e) => e.name.toLowerCase().replace(/'/g, "").includes(q));
});

const activeGroup = computed(() => {
  const sheet = priceSheet.value;
  if (!sheet) return null;
  return sheet.groups.find((g) => g.categories.includes(sheet.category)) ?? sheet.groups[0];
});

// --- Actions -------------------------------------------------------------------------
function applyMarket(m: Market) {
  market.value = m;
  selectedLeague.value = m.league;
}

async function refreshMarket() {
  try {
    applyMarket(await invoke<Market>("get_market"));
  } catch (e) {
    console.error("market fetch failed", e);
  }
}

function applyResult(r: PriceResult) {
  result.value = r;
  itemName.value = r.item;
  if (r.status === "rateLimited") {
    const secs = Number(r.message?.match(/(\d+)s/)?.[1] ?? 0);
    if (secs > 0) startCountdown(secs);
    else stopCountdown();
  } else {
    stopCountdown();
  }
  // Echoed filters carry the toggle state forward, so editing persists across requeries.
  stats.value = r.parsedStats.map((s) => ({ ...s }));
  baseProps.value = r.baseProperties.map((b) => ({ ...b }));
  for (const row of [...stats.value, ...baseProps.value]) {
    boundOf.set(row, row.min === "" && row.max !== "" && row.id !== "map_tier" ? "max" : "min");
  }
  if (r.market) applyMarket(r.market);
  loading.value = false;
  busy.value = false;
}

function bound(row: object): "min" | "max" {
  return boundOf.get(row) ?? "min";
}

async function requery() {
  if (busy.value || !result.value) return;
  busy.value = true;
  const myGen = reqGen.value;
  try {
    const r = await invoke<PriceResult>("requery", {
      league: selectedLeague.value,
      parsedStats: stats.value,
      baseProperties: baseProps.value,
    });
    if (myGen !== reqGen.value) return; // a newer price check landed — drop the stale result
    applyResult(r);
  } catch (e) {
    if (myGen === reqGen.value) busy.value = false;
    console.error("requery failed", e);
  }
}

// "Search again": keep the old range on screen, struck through, next to the new one.
// A price check landing meanwhile owns the card; its range is not "previous".
async function searchAgain() {
  const before = verdictText.value;
  const myGen = reqGen.value;
  await requery();
  if (myGen !== reqGen.value) return;
  prevVerdict.value = before && verdictText.value && before !== verdictText.value ? before : "";
}

async function loadSheet(category: string) {
  if (sheetBusy.value) return;
  sheetBusy.value = true;
  const myGen = ++sheetGen;
  try {
    const next = await invoke<PriceSheet>("get_price_sheet", { category });
    if (myGen !== sheetGen) return; // a newer sheet load superseded this one
    if (next.category !== priceSheet.value?.category) sheetFilter.value = "";
    priceSheet.value = next;
    applyMarket(next.market);
  } catch (e) {
    console.error("price sheet fetch failed", e);
  } finally {
    if (myGen === sheetGen) sheetBusy.value = false;
  }
}

function switchCategory(category: string) {
  if (category !== priceSheet.value?.category) loadSheet(category);
}

function switchGroup(g: SheetGroup) {
  if (g.name !== activeGroup.value?.name) switchCategory(g.categories[0]);
}

async function loadCheatsheet() {
  try {
    cheatsheet.value = await invoke<Cheatsheet>("get_cheatsheet");
  } catch (e) {
    console.error("cheat-sheet fetch failed", e);
  }
}

// --- Craft tool -----------------------------------------------------------------------
const craftParts = computed(() => splitName(craft.value?.item ?? ""));
const craftTint = computed(() => {
  const r = craft.value?.rarity.toLowerCase() ?? "";
  return ["magic", "rare", "unique"].includes(r) ? r : "";
});
const craftRows = computed(() => craft.value?.verdict?.rows ?? []);
const craftLocked = computed(() => craftBusy.value || !!craft.value?.listError);
// Weapons only: the item's DPS beside each worn piece's. Shown, never judged.
const craftDps = computed(() => {
  const c = craft.value;
  if (!c?.dps) return "";
  const worn = c.worn.filter((w) => w.dps).map((w) => Math.round(w.dps!));
  return `DPS ${Math.round(c.dps)}` + (worn.length ? ` · worn ${worn.join(" / ")}` : "");
});
// Search hits not on the list yet; the first few, the list being short.
const newHits = computed(() =>
  craftHits.value.filter((h) => !craftRows.value.some((r) => r.family === h.family)).slice(0, 8),
);

// "on it T3 · reaches T1 · worn T2": the comparison the verdict was made on.
function tierLine(row: CraftRow): string {
  const on = row.onItem ? `on it T${row.onItem}` : "not on it";
  const reach = row.reach ? `reaches T${row.reach}` : row.tiers ? "item level too low" : "never rolls here";
  const worn = row.worn.length ? ` · worn ${row.worn.map((t) => (t ? `T${t}` : "none")).join(" / ")}` : "";
  return `${on} · ${reach}${worn}`;
}

function tierOptions(row: CraftRow): number[] {
  return Array.from({ length: Math.max(row.tiers, row.minTier ?? 0) }, (_, i) => i + 1);
}

async function craftCall(cmd: string, args: Record<string, unknown> = {}) {
  if (craftBusy.value) return;
  craftBusy.value = true;
  try {
    craft.value = await invoke<CraftResult>(cmd, args);
  } catch (e) {
    console.error(`${cmd} failed`, e);
  } finally {
    craftBusy.value = false;
  }
}

// Every edit sends the slot's whole list; the backend saves it and judges the item again.
function saveRows(rows: CraftRow[]) {
  const entries = rows.map((r) => ({ family: r.family, need: r.need, minTier: r.minTier }));
  return craftCall("craft_set_list", { entries });
}
function toggleNeed(row: CraftRow) {
  saveRows(
    craftRows.value.map((r) => (r === row ? { ...r, need: r.need === "must" ? ("nice" as const) : ("must" as const) } : r)),
  );
}
function setMinTier(row: CraftRow, value: string) {
  saveRows(craftRows.value.map((r) => (r === row ? { ...r, minTier: value ? Number(value) : null } : r)));
}
function removeRow(row: CraftRow) {
  saveRows(craftRows.value.filter((r) => r !== row));
}
// A mod added by name is a must-have with no minimum tier until one is set (plan 0005 T4).
function addFamily(h: FamilyHit) {
  craftQuery.value = "";
  craftHits.value = [];
  const row: CraftRow = { ...h, need: "must", minTier: null, onItem: null, reach: null, worn: [] };
  saveRows([...craftRows.value, row]);
}
async function searchFamilies() {
  const query = craftQuery.value.trim();
  const myGen = ++searchGen;
  if (!query) {
    craftHits.value = [];
    return;
  }
  try {
    const hits = await invoke<FamilyHit[]>("craft_search", { query });
    if (myGen === searchGen) craftHits.value = hits;
  } catch (e) {
    console.error("craft search failed", e);
  }
}
function startProfile(kind: "new" | "rename") {
  profileEdit.value = kind;
  profileName.value = kind === "rename" ? (craft.value?.profile ?? "") : "";
}
async function submitProfile() {
  if (!profileEdit.value) return;
  await craftCall("craft_profile", { action: profileEdit.value, name: profileName.value });
  if (!craft.value?.notice) profileEdit.value = "";
}

// Every tool switch refreshes the status line: the instance stays warm for hours, so
// the last check's rates would otherwise go stale on the tools with no payload of their
// own. Cheap — the backend refetches only past its cache TTLs.
function selectTool(t: Tool) {
  tool.value = t;
  if (t === "sheet" && !priceSheet.value) loadSheet("");
  if (t === "regex" && !cheatsheet.value) loadCheatsheet();
  if (t === "craft" && !craft.value) craftCall("craft_current");
  refreshMarket();
}

// League picker in the status line: re-run what the active tool shows for the new
// league. A requery sets the backend's league itself; the other tools set it first.
async function onLeague() {
  prevVerdict.value = "";
  if (tool.value === "price" && result.value?.market) {
    await requery();
    return;
  }
  leagueBusy.value = true;
  try {
    applyMarket(await invoke<Market>("set_league", { league: selectedLeague.value }));
    if (tool.value === "sheet" && priceSheet.value) {
      sheetGen++; // drop any load still in flight for the old league
      sheetBusy.value = false;
      await loadSheet(priceSheet.value.category);
    }
  } catch (e) {
    console.error("league switch failed", e);
  } finally {
    leagueBusy.value = false;
  }
}

async function copyPattern(p: Pattern) {
  try {
    await invoke("copy_to_clipboard", { text: p.regex });
    copiedRegex.value = p.regex;
    setTimeout(() => {
      if (copiedRegex.value === p.regex) copiedRegex.value = "";
    }, 1500);
  } catch (e) {
    console.error("clipboard write failed", e);
  }
}

function hide() {
  invoke("hide_overlay");
}

// Field name on a base-property row so a ticked box says what it matches.
function propKind(id: string): string {
  switch (id) {
    case "class":
      return "Class";
    case "rarity":
      return "Rarity";
    case "base":
      return "Base type";
    case "name":
      return "Name";
    case "corrupted":
    case "mirrored":
    case "sanctified":
    case "identified":
      return "State";
    default:
      return "Filter";
  }
}

function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") hide();
}

onMounted(async () => {
  window.addEventListener("keydown", onKey);
  unlisten.push(
    await listen<string>("price-check-loading", (e) => {
      reqGen.value++; // invalidate any in-flight requery for the previous item
      stopCountdown();
      tool.value = "price";
      itemName.value = e.payload;
      result.value = null;
      stats.value = [];
      baseProps.value = [];
      filtersOpen.value = false;
      prevVerdict.value = "";
      loading.value = true;
      busy.value = false; // a new check abandons any in-flight requery
    }),
  );
  unlisten.push(
    await listen<PriceResult>("price-check-result", (e) => {
      tool.value = "price"; // an unparsed copy arrives here without a loading event
      applyResult(e.payload);
    }),
  );
  unlisten.push(
    await listen<DangerReport>("price-check-danger", (e) => {
      danger.value = e.payload;
      tool.value = "way";
      refreshMarket();
    }),
  );
  unlisten.push(
    await listen<CraftResult>("craft-check-result", (e) => {
      craft.value = e.payload;
      craftPrice.value = null;
      readTab.value = null;
      craftQuery.value = "";
      craftHits.value = [];
      profileEdit.value = "";
      tool.value = "craft";
      refreshMarket();
    }),
  );
  unlisten.push(
    // A Skip's price: shown under the Skip, and the Price tool holds the full result.
    await listen<PriceResult>("craft-check-price", (e) => {
      reqGen.value++; // drop a requery still in flight for the previous item
      craftPrice.value = e.payload;
      filtersOpen.value = false;
      prevVerdict.value = "";
      applyResult(e.payload);
    }),
  );
  unlisten.push(
    await listen<ReadTabResult>("read-tab-result", (e) => {
      readTab.value = e.payload;
      tool.value = "craft";
      if (!craft.value) craftCall("craft_current");
      refreshMarket();
    }),
  );
  unlisten.push(
    await listen("show-regex", async () => {
      if (!cheatsheet.value) await loadCheatsheet();
      tool.value = "regex";
      refreshMarket();
    }),
  );
  unlisten.push(
    await listen("show-runes", async () => {
      // Reopening always lands on the default category (Runes) — the backend maps ""
      // to it — so the hotkey's behaviour is predictable whatever the last tab was.
      tool.value = "sheet";
      sheetGen++; // a reopen wins over a category switch still in flight
      sheetBusy.value = false;
      await loadSheet("");
    }),
  );
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKey);
  stopCountdown();
  unlisten.forEach((u) => u());
});
</script>

<template>
  <div class="overlay-root">
    <div class="frame">
      <nav class="rail" role="tablist" aria-orientation="vertical" aria-label="Tools">
        <button role="tab" :aria-selected="tool === 'price'" @click="selectTool('price')">
          <svg class="ic" viewBox="0 0 20 20" aria-hidden="true">
            <path d="M3 10.5V4h6.5l7.5 7.5-6 6z" />
            <circle cx="6.8" cy="7.8" r="1.2" />
          </svg>
          Price
        </button>
        <button role="tab" :aria-selected="tool === 'craft'" @click="selectTool('craft')">
          <svg class="ic" viewBox="0 0 20 20" aria-hidden="true">
            <path d="M3.5 16.5l7.2-7.2M9 5.5l3-3 5 5-3 3z" />
          </svg>
          Craft
        </button>
        <button role="tab" :aria-selected="tool === 'sheet'" @click="selectTool('sheet')">
          <svg class="ic" viewBox="0 0 20 20" aria-hidden="true">
            <path d="M4 3h12v14H4zM7 7h6M7 10h6M7 13h4" />
          </svg>
          Sheet
        </button>
        <button role="tab" :aria-selected="tool === 'way'" @click="selectTool('way')">
          <svg class="ic" viewBox="0 0 20 20" aria-hidden="true">
            <path d="M10 2.5l6 4v7l-6 4-6-4v-7zM10 7v4M10 13.5v.2" />
          </svg>
          Waystone
        </button>
        <button role="tab" :aria-selected="tool === 'regex'" @click="selectTool('regex')">
          <svg class="ic" viewBox="0 0 20 20" aria-hidden="true">
            <path d="M12.5 4v7M9.5 5.7l6 3.6M15.5 5.7l-6 3.6" />
            <circle cx="5.5" cy="14.5" r="1.3" />
          </svg>
          Regex
        </button>
        <span class="sp"></span>
        <button title="Hide (Ctrl+Alt+X)" @click="hide">
          <svg class="ic small" viewBox="0 0 12 12" aria-hidden="true">
            <path d="M2 2l8 8M10 2l-8 8" />
          </svg>
          Hide
        </button>
      </nav>

      <div class="col">
        <div class="scroll">
          <!-- ===== Price ===== -->
          <template v-if="tool === 'price'">
            <template v-if="!itemName && !loading">
              <div class="plate">
                <div class="name">PoE2 Overlay</div>
                <div class="rule"></div>
              </div>
              <div class="body">
                <p class="msg">Nothing checked yet. Hover an item in the game and press Ctrl+Alt+D.</p>
                <div class="keys">
                  <div><kbd>Ctrl+Alt+D</kbd><span>price-check the hovered item</span></div>
                  <div><kbd>Ctrl+Alt+E</kbd><span>judge the hovered item for crafting</span></div>
                  <div><kbd>Ctrl+Alt+R</kbd><span>capture the open stash tab</span></div>
                  <div><kbd>Ctrl+Alt+F</kbd><span>open the price sheet</span></div>
                  <div><kbd>Ctrl+Alt+X</kbd><span>hide the overlay</span></div>
                </div>
              </div>
            </template>

            <template v-else>
              <div class="plate" :data-tint="rarity">
                <div class="name">{{ nameParts[0] || "Unrecognized item" }}</div>
                <div v-if="nameParts[1]" class="name base">{{ nameParts[1] }}</div>
                <div v-if="dpsText" class="vsub">{{ dpsText }}</div>

                <div v-if="loading" class="verdict">
                  <span class="msg pulse">Searching market…</span>
                </div>
                <template v-else-if="result && isBulk">
                  <div class="verdict" :class="{ dim: busy }"><Price :text="result.listings[0].display" /></div>
                  <div class="vsub">for 1 {{ result.item }} · poe.ninja, {{ result.league }}</div>
                  <div v-if="result.stackValue!.count > 1" class="vsub ink">
                    Your stack of {{ result.stackValue!.count }} is worth
                    <Price :text="result.stackValue!.totalDisplay" />
                  </div>
                </template>
                <template v-else-if="result?.verdict">
                  <div class="verdict" :class="{ dim: busy }">
                    <Price :text="verdictText" />
                    <span v-if="prevVerdict" class="was">was <Price :text="prevVerdict" /></span>
                  </div>
                  <div class="vsub">{{ listedText }} · range of the cheapest that are not stale</div>
                  <div v-if="result.verdict.leftOut" class="stale">
                    {{ result.verdict.leftOut === 1 ? "One cheaper at" : `${result.verdict.leftOut} cheaper, from` }}
                    <Price :text="result.verdict.leftOutFrom ?? ''" />{{ leftOutAge ? `, listed ${leftOutAge} ago` : "" }}.
                    Left out as stale.
                  </div>
                </template>
                <div v-else-if="result" class="vmsg" :class="plateMessage.cls">{{ plateMessage.text }}</div>
                <div class="rule"></div>
              </div>

              <div v-if="result && !loading" class="body">
                <template v-if="isBulk">
                  <template v-if="chaosValue">
                    <p class="h">Also worth</p>
                    <ul class="list">
                      <li><span class="n">in chaos</span><Price :text="chaosValue" /></li>
                    </ul>
                  </template>
                </template>
                <template v-else>
                  <svg
                    v-if="axis"
                    class="plot"
                    :class="{ dim: busy }"
                    :viewBox="`0 0 ${axis.W} ${axis.H}`"
                    role="img"
                    :aria-label="`The ${result.listings.length} cheapest listings on a price axis. Most sit at ${axis.label}.`"
                  >
                    <rect :x="axis.a" y="14" :width="axis.b - axis.a" height="56" class="band" />
                    <line :x1="axis.L" :x2="axis.W - axis.R" :y1="axis.axisY" :y2="axis.axisY" class="ax" />
                    <template v-for="(t, i) in axis.ticks" :key="i">
                      <line :x1="t.x" :x2="t.x" :y1="axis.axisY" :y2="axis.axisY + 5" class="ax" />
                      <text :x="t.x" :y="axis.axisY + 18" text-anchor="middle">{{ t.label }}</text>
                    </template>
                    <circle
                      v-for="(d, i) in axis.dots"
                      :key="'d' + i"
                      :cx="d.cx"
                      :cy="d.cy"
                      r="4.6"
                      :class="'dot ' + d.kind"
                    >
                      <title>{{ d.title }}</title>
                    </circle>
                    <text class="vl" :x="axis.labelX" y="10" text-anchor="middle">{{ axis.label }}</text>
                    <text :x="axis.L" :y="axis.H - 1">bright: listed within 12 h · dim: within 3 days · hollow: older</text>
                  </svg>

                  <div v-if="hasFilters" class="sum">
                    <p>
                      Matching {{ summary.on.length }} of {{ summary.n }} lines<template v-if="summary.on.length">:
                        <template v-for="(o, i) in summary.on" :key="i"
                          ><template v-if="i"> · </template><b :class="{ m: o.mod }">{{ o.text }}</b></template
                        ></template
                      >
                    </p>
                    <button class="btn quiet" :aria-expanded="filtersOpen" @click="filtersOpen = !filtersOpen">
                      {{ filtersOpen ? "Done" : "Change" }}
                    </button>
                  </div>

                  <template v-if="filtersOpen && hasFilters">
                    <div class="lines">
                      <label v-for="bp in optionProps" :key="bp.id" class="line" :class="{ off: !bp.active }">
                        <input v-model="bp.active" type="checkbox" :disabled="busy" />
                        <span class="kind">{{ propKind(bp.id) }}</span>
                        <span class="t">{{ bp.text }}</span>
                      </label>
                      <div v-if="optionProps.length && rangeProps.length" class="sep"></div>
                      <label v-for="bp in rangeProps" :key="bp.id" class="line" :class="{ off: !bp.active }">
                        <input v-model="bp.active" type="checkbox" :disabled="busy" />
                        <span class="t" :title="bp.text">{{ bp.text }}</span>
                        <span class="bound">
                          {{ bound(bp) }}
                          <input
                            v-model="bp[bound(bp)]"
                            :aria-label="`${bound(bp)} for ${bp.text}`"
                            :disabled="busy || !bp.active"
                          />
                        </span>
                      </label>
                      <div v-if="stats.length && (optionProps.length || rangeProps.length)" class="sep"></div>
                      <label v-for="(st, i) in stats" :key="st.id + i" class="line mod" :class="{ off: !st.active }">
                        <input v-model="st.active" type="checkbox" :disabled="busy" />
                        <span class="t" :title="st.text">{{ st.text }}</span>
                        <span class="bound">
                          {{ bound(st) }}
                          <input
                            v-model="st[bound(st)]"
                            :aria-label="`${bound(st)} for ${st.text}`"
                            :disabled="busy || !st.active"
                          />
                        </span>
                      </label>
                    </div>
                    <button class="btn" :disabled="busy || rateWait > 0" @click="searchAgain">
                      {{ busy ? "Searching…" : rateWait > 0 ? `Wait ${rateWait}s…` : "Search again" }}
                    </button>
                  </template>

                  <ul v-if="result.listings.length" class="list cols" :class="{ dim: busy }">
                    <li v-for="(l, i) in result.listings" :key="i" :class="{ st: isStale(l) }">
                      <Price :text="l.display" />
                      <span class="age">{{ isStale(l) ? "stale · " : "" }}{{ l.age }}</span>
                    </li>
                  </ul>
                </template>
              </div>
            </template>
          </template>

          <!-- ===== Craft ===== -->
          <template v-else-if="tool === 'craft'">
            <div class="plate" :data-tint="craftTint">
              <div class="name">{{ craft?.item ? craftParts[0] : "Craft" }}</div>
              <div v-if="craft?.item && craftParts[1]" class="name base">{{ craftParts[1] }}</div>
              <template v-if="craft?.verdict">
                <div class="level" :class="'lv-' + craft.verdict.level">{{ LEVEL_WORD[craft.verdict.level] }}</div>
                <div class="vsub">
                  {{ craft.slotName }} list · {{ craft.profile }}<template v-if="craftDps"> · {{ craftDps }}</template>
                </div>
                <div v-if="craft.verdict.level === 'skip'" class="vsub ink">
                  <span v-if="!craftPrice" class="msg pulse">Pricing it…</span>
                  <template v-else-if="craftPrice.verdict">
                    Sells for <Price :text="rangeText(craftPrice.verdict)" /> in {{ craftPrice.league }}
                  </template>
                  <template v-else>{{ craftPrice.message || "No listings to price it by." }}</template>
                </div>
              </template>
              <div
                v-else-if="craft && craft.status !== 'empty'"
                class="vmsg"
                :class="{ warn: ['needsAdvancedCopy', 'unknownItem', 'noModData'].includes(craft.status) }"
              >
                {{ craft.message }}
              </div>
              <div class="rule"></div>
            </div>
            <div class="body">
              <p v-if="!craft" class="msg pulse">Loading…</p>
              <p v-else-if="craft.status === 'empty'" class="msg">{{ craft.message }}</p>
              <p v-if="readTab" class="note" :class="{ warn: readTab.status !== 'ok' }">{{ readTab.message }}</p>
              <p v-if="craft?.notice" class="note warn">{{ craft.notice }}</p>
              <p v-if="craft?.listError" class="msg err">{{ craft.listError }}</p>

              <template v-if="craft?.verdict">
                <ul class="reasons">
                  <li v-for="(r, i) in craft.verdict.reasons" :key="i">
                    <span class="sev" :class="'lv-' + r.level">{{ LEVEL_WORD[r.level] }}</span>
                    <span>{{ r.text }}</span>
                  </li>
                </ul>
                <p v-for="(n, i) in craft.verdict.notes" :key="'n' + i" class="note">{{ n }}</p>

                <p class="h">{{ craft.slotName }} wish list</p>
                <p v-if="!craftRows.length" class="note">
                  Empty. Set your worn piece below to seed it, or add mods by name.
                </p>
                <div v-else class="wish" :class="{ dim: craftBusy }">
                  <div v-for="row in craftRows" :key="row.family" class="wrow">
                    <div class="wtop">
                      <span class="t" :title="row.label">{{ row.label }}</span>
                      <button
                        class="need"
                        :aria-pressed="row.need === 'must'"
                        :disabled="craftLocked"
                        :title="
                          row.need === 'must'
                            ? 'Must-have: decides the verdict. Click to make it nice-to-have.'
                            : 'Nice-to-have: counts against the worn piece only. Click to make it a must-have.'
                        "
                        @click="toggleNeed(row)"
                      >
                        {{ row.need === "must" ? "Must" : "Nice" }}
                      </button>
                      <span class="select">
                        <select
                          :value="row.minTier ?? ''"
                          :aria-label="`Minimum tier for ${row.label}`"
                          :disabled="craftLocked"
                          @change="setMinTier(row, ($event.target as HTMLSelectElement).value)"
                        >
                          <option value="">any tier</option>
                          <option v-for="t in tierOptions(row)" :key="t" :value="t">T{{ t }} or better</option>
                        </select>
                      </span>
                      <button class="x" :aria-label="`Remove ${row.label}`" :disabled="craftLocked" @click="removeRow(row)">
                        <svg class="ic small" viewBox="0 0 12 12" aria-hidden="true">
                          <path d="M2 2l8 8M10 2l-8 8" />
                        </svg>
                      </button>
                    </div>
                    <div class="wsub">{{ tierLine(row) }}</div>
                  </div>
                </div>
                <input
                  v-model="craftQuery"
                  class="find"
                  type="text"
                  placeholder="Add a mod by its words, e.g. chaos res"
                  aria-label="Add a mod to the wish list"
                  :disabled="craftLocked"
                  @input="searchFamilies"
                />
                <ul v-if="newHits.length" class="list hits">
                  <li v-for="h in newHits" :key="h.family">
                    <button class="pick" :disabled="craftLocked" @click="addFamily(h)">{{ h.label }}</button>
                    <span class="age">{{ h.side }} · {{ h.tiers }} tiers</span>
                  </li>
                </ul>

                <p class="h">Worn</p>
                <ul v-if="craft.worn.length" class="list">
                  <li v-for="(w, i) in craft.worn" :key="i">
                    <span class="n">{{ craft.wornMax > 1 ? `Ring ${i + 1}: ` : "" }}{{ w.name }}</span>
                    <span v-if="w.dps" class="age">DPS {{ Math.round(w.dps) }}</span>
                  </li>
                </ul>
                <p v-else class="note">
                  None stored. Copy the piece you wear with Ctrl+Alt+E and set it as worn: its mods seed the list.
                </p>
                <p v-if="craft.isWorn" class="note">This is your worn piece.</p>
                <div v-else class="btns">
                  <template v-if="craft.wornMax > 1 && craft.worn.length >= craft.wornMax">
                    <button
                      v-for="(_, i) in craft.worn"
                      :key="i"
                      class="btn quiet"
                      :disabled="craftLocked"
                      @click="craftCall('craft_set_worn', { replace: i })"
                    >
                      Replace ring {{ i + 1 }}
                    </button>
                  </template>
                  <button
                    v-else
                    class="btn quiet"
                    :disabled="craftLocked"
                    @click="craftCall('craft_set_worn', { replace: null })"
                  >
                    Set as worn
                  </button>
                </div>

                <template v-if="craft.moves">
                  <p class="h">Moves</p>
                  <template v-for="g in craft.moves.groups" :key="g.group">
                    <p class="sub">{{ GROUP_TITLE[g.group] }}</p>
                    <ul class="moves">
                      <li v-for="m in g.moves" :key="m.item" :title="m.source">
                        <b>{{ m.item }}</b> {{ m.verb }}
                        <template v-for="(h, i) in m.hits" :key="i"
                          ><template v-if="i">, </template><span class="hit" :class="{ must: h.must }">{{ h.label }}</span></template
                        ><span v-if="m.atRisk.length" class="risk"> · may remove {{ m.atRisk.join(", ") }}</span>
                      </li>
                    </ul>
                  </template>
                  <p v-if="!craft.moves.groups.length" class="note">
                    No crafting item can add a missing wish-list mod now.
                  </p>
                  <details v-if="craft.moves.noHelp.length">
                    <summary>Usable, but no help ({{ craft.moves.noHelp.length }})</summary>
                    <p class="note">{{ craft.moves.noHelp.join(", ") }}</p>
                  </details>
                  <details v-if="craft.moves.blocked.length">
                    <summary>Can't be used now ({{ craft.moves.blocked.length }})</summary>
                    <ul class="list small">
                      <li v-for="b in craft.moves.blocked" :key="b.item">
                        <span class="n">{{ b.item }}</span><span class="age">{{ b.why }}</span>
                      </li>
                    </ul>
                  </details>
                </template>
              </template>

              <template v-if="craft">
                <div class="sep"></div>
                <div class="craft-foot">
                  <span>Profile</span>
                  <span class="select">
                    <select
                      :value="craft.profile"
                      aria-label="Wish-list profile"
                      :disabled="craftLocked"
                      @change="
                        craftCall('craft_profile', {
                          action: 'select',
                          name: ($event.target as HTMLSelectElement).value,
                        })
                      "
                    >
                      <option v-for="pr in craft.profiles" :key="pr" :value="pr">{{ pr }}</option>
                    </select>
                  </span>
                  <button class="btn quiet" :disabled="craftLocked" @click="startProfile('new')">New</button>
                  <button class="btn quiet" :disabled="craftLocked" @click="startProfile('rename')">Rename</button>
                </div>
                <form v-if="profileEdit" class="craft-foot" @submit.prevent="submitProfile">
                  <input v-model="profileName" class="find" type="text" aria-label="Profile name" placeholder="Profile name" />
                  <button class="btn quiet" type="submit" :disabled="craftLocked">
                    {{ profileEdit === "new" ? "Create" : "Rename" }}
                  </button>
                  <button class="btn quiet" type="button" @click="profileEdit = ''">Cancel</button>
                </form>
                <div class="craft-foot">
                  <span>{{ craft.gameVersion ? `Mod data for game version ${craft.gameVersion}` : "No mod data yet" }}</span>
                  <button class="btn quiet" :disabled="craftBusy" @click="craftCall('craft_refresh_data')">
                    {{ craftBusy ? "Working…" : "Refresh now" }}
                  </button>
                </div>
              </template>
            </div>
          </template>

          <!-- ===== Sheet ===== -->
          <template v-else-if="tool === 'sheet'">
            <div class="plate">
              <div class="name">{{ priceSheet?.category ?? "Price sheet" }}</div>
              <div class="rule"></div>
            </div>
            <div class="body">
              <p v-if="!priceSheet" class="msg pulse">Loading prices from poe.ninja…</p>
              <template v-else>
                <div v-if="priceSheet.rates" class="rates"><Price :text="priceSheet.rates" /></div>
                <div class="groups">
                  <button
                    v-for="g in priceSheet.groups"
                    :key="g.name"
                    :aria-pressed="g.name === activeGroup?.name"
                    :disabled="sheetBusy"
                    @click="switchGroup(g)"
                  >
                    {{ g.name }}
                  </button>
                </div>
                <div class="chips">
                  <button
                    v-for="c in activeGroup?.categories ?? []"
                    :key="c"
                    :aria-pressed="c === priceSheet.category"
                    :disabled="sheetBusy"
                    @click="switchCategory(c)"
                  >
                    {{ c }}
                  </button>
                </div>
                <input
                  v-model="sheetFilter"
                  class="find"
                  type="text"
                  placeholder="Filter by name, e.g. annul"
                  aria-label="Filter by name"
                />
                <ul v-if="filteredEntries.length" class="list" :class="{ dim: sheetBusy }">
                  <li v-for="e in filteredEntries" :key="e.name">
                    <span class="n">{{ e.name }}</span>
                    <Price :text="e.display" />
                  </li>
                </ul>
                <p v-else-if="priceSheet.entries.length" class="msg">Nothing matches “{{ sheetFilter }}”.</p>
                <p v-else class="msg err">
                  poe.ninja did not answer for {{ priceSheet.category }}. Pick another category, or
                  press Ctrl+Alt+F to try again.
                </p>
              </template>
            </div>
          </template>

          <!-- ===== Waystone ===== -->
          <template v-else-if="tool === 'way'">
            <template v-if="danger">
              <div class="plate" :data-tint="danger.level">
                <div class="name">{{ wayParts[0] }}</div>
                <div v-if="wayParts[1]" class="name base">{{ wayParts[1] }}</div>
                <div class="level" :class="'sev-' + danger.level">{{ danger.level }}</div>
                <div v-if="danger.flags.length" class="vsub">{{ flagCounts }}</div>
                <div v-else class="vsub">No dangerous mods. Safe to run.</div>
                <div class="rule"></div>
              </div>
              <div class="body">
                <ul v-if="danger.flags.length" class="flags">
                  <li v-for="(f, i) in danger.flags" :key="i">
                    <span class="sev" :class="'sev-' + f.severity">{{ f.severity }}</span>
                    <div>
                      <b>{{ f.label }}</b>
                      <div class="why">{{ f.why }}</div>
                      <div v-if="f.matched" class="mod">{{ f.matched }}</div>
                    </div>
                  </li>
                </ul>
                <p v-if="danger.flags.length && danger.unflagged" class="note">
                  {{ danger.unflagged }} other {{ danger.unflagged === 1 ? "mod is" : "mods are" }} not
                  flagged.
                </p>
                <p v-else-if="!danger.flags.length" class="note">
                  {{ danger.unflagged }} {{ danger.unflagged === 1 ? "mod" : "mods" }}, none flagged.
                </p>
              </div>
            </template>
            <template v-else>
              <div class="plate">
                <div class="name">Waystone</div>
                <div class="rule"></div>
              </div>
              <div class="body">
                <p class="msg">No waystone checked yet. Hover a waystone in the game and press Ctrl+Alt+D.</p>
              </div>
            </template>
          </template>

          <!-- ===== Regex ===== -->
          <template v-else>
            <div class="plate">
              <div class="name">Regex cheat-sheet</div>
              <div class="rule"></div>
            </div>
            <div class="body">
              <p v-if="!cheatsheet" class="msg pulse">Loading…</p>
              <template v-else>
                <div v-for="cat in cheatsheet.categories" :key="cat.name">
                  <p class="h">{{ cat.name }}</p>
                  <div v-for="p in cat.patterns" :key="p.regex" class="rx">
                    <span>{{ p.label }} <code>{{ p.regex }}</code></span>
                    <button class="btn quiet" :aria-label="`Copy ${p.label}`" @click="copyPattern(p)">
                      {{ copiedRegex === p.regex ? "Copied" : "Copy" }}
                    </button>
                    <small v-if="p.note">{{ p.note }}</small>
                  </div>
                </div>
                <p class="note">
                  Paste with Ctrl+V into the in-game search box. It takes {{ cheatsheet.charLimit }}
                  characters at most.
                </p>
              </template>
            </div>
          </template>
        </div>

        <footer class="status">
          <span v-if="leagues.length" class="select">
            <select
              v-model="selectedLeague"
              aria-label="League"
              :disabled="busy || leagueBusy || rateWait > 0"
              @change="onLeague"
            >
              <option v-for="lg in leagues" :key="lg" :value="lg">{{ lg }}</option>
            </select>
          </span>
          <template v-if="market?.divine && market.chaos">
            <span :title="ratesTitle">1 div = <Price :text="`${num(market.divine)} E`" /></span>
            <span :title="ratesTitle">1 chaos = <Price :text="`${num(market.chaos)} E`" /></span>
            <span v-if="market.ratesSource === 'exchange'" class="old" :title="ratesTitle">GGG</span>
            <span v-if="ratesOld" class="old">rates {{ ratesAge }}</span>
          </template>
          <span v-else-if="market">No rates yet</span>
        </footer>
      </div>
    </div>
  </div>
</template>

<style>
/* PoE2 in-game look, Rail layout (plan 0004; DESIGN.md). The panel borrows the item
   tooltip's vocabulary: near-black ground, bronze frame with corner brackets, Fontin,
   header plates tinted by rarity or danger. Unscoped: the app is one component, and the
   price marks are drawn by a render function that scoped styles would not reach. */
:root,
html,
body,
#app {
  margin: 0;
  height: 100%;
  background: transparent !important;
}

/* The backdrop is click-through; only the frame captures input. The layer-shell
   surface is a bounded centred rectangle (ADR-0003). */
.overlay-root {
  position: fixed;
  inset: 0;
  pointer-events: none;

  --bg: #0c0a07;
  --bg2: #120e08;
  --raised: #1b150b;
  --edge: #5d4f2e;
  --edge-dim: #3d331e;
  --edge-hi: #9a8350;
  --ink: #dcd2ba;
  --ink-dim: #a39676;
  --gold: #c8aa6d;
  --gold-hi: #ecd9a4;
  --ink-hi: #f6ebca; /* the verdict, hovered button text */
  --chrome: #0a0805; /* rail and status line, a step darker than the body */
  --bronze: linear-gradient(180deg, #3a2f1a, #241c0f); /* buttons, selected chips */
  --mod: #a8a8f8;
  --safe: #8fe3a0;
  --caution: #e8c98a;
  --dangerous: #ff9d5c;
  --deadly: #ff7a7a;
  --err: #ff9a8a;
  --serif: Fontin, "Palatino Linotype", Palatino, Georgia, serif;
  --sc: "Fontin SmallCaps", Fontin, Palatino, Georgia, serif;
  font: 400 15px/1.4 var(--serif);
  color: var(--ink);
  font-variant-numeric: lining-nums tabular-nums;
}

.overlay-root ::selection {
  background: var(--edge);
  color: #fff;
}
.overlay-root :focus-visible {
  outline: 1px solid var(--gold-hi);
  outline-offset: 1px;
}
/* Zero-specificity reset, so every component class below wins without !important. */
:where(.overlay-root) button {
  font: inherit;
  color: inherit;
  cursor: pointer;
}

/* Frame: a constant painted region (avoids the WebKitGTK transparent-repaint ghosts,
   ADR-0003), solid so the game scene never washes out the text. Bronze double edge,
   faint noise, and gilt corner brackets. */
.frame {
  position: absolute;
  inset: 6px;
  display: flex;
  border: 1px solid var(--edge);
  background:
    url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='160'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2'/%3E%3CfeColorMatrix values='0 0 0 0 .8 0 0 0 0 .7 0 0 0 0 .45 0 0 0 .05 0'/%3E%3C/filter%3E%3Crect width='160' height='160' filter='url(%23n)'/%3E%3C/svg%3E"),
    var(--bg);
  box-shadow:
    0 0 0 1px #000,
    inset 0 0 0 1px rgba(236, 217, 164, 0.08),
    0 10px 32px rgba(0, 0, 0, 0.8);
  pointer-events: auto;
}
.frame::after {
  content: "";
  position: absolute;
  inset: 3px;
  pointer-events: none;
  --c: linear-gradient(var(--edge-hi), var(--edge-hi));
  background:
    var(--c) left top / 14px 1px,
    var(--c) left top / 1px 14px,
    var(--c) right top / 14px 1px,
    var(--c) right top / 1px 14px,
    var(--c) left bottom / 14px 1px,
    var(--c) left bottom / 1px 14px,
    var(--c) right bottom / 14px 1px,
    var(--c) right bottom / 1px 14px;
  background-repeat: no-repeat;
}

/* Tool rail */
.rail {
  flex: none;
  width: 58px;
  display: flex;
  flex-direction: column;
  padding: 6px 0;
  background: var(--chrome);
  border-right: 1px solid var(--edge-dim);
}
.rail button {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  margin: 1px 5px;
  padding: 7px 0 5px;
  border: 1px solid transparent;
  background: none;
  color: var(--ink-dim);
  font: 400 11px/1.2 var(--sc);
  letter-spacing: 0.04em;
}
.rail button:hover {
  color: var(--ink);
}
.rail button[aria-selected="true"] {
  border-color: var(--edge);
  background: linear-gradient(180deg, #3a2f1a, #1d160c);
  color: var(--gold-hi);
}
.rail .sp {
  flex: 1;
}
.ic {
  width: 20px;
  height: 20px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.ic.small {
  width: 14px;
  height: 14px;
  margin: 3px 0;
}

.col {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  scrollbar-width: thin;
  scrollbar-color: var(--edge-dim) transparent;
}
.body {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 16px 14px;
}

/* Header plate: tinted by rarity, or by danger level on a waystone. */
.plate {
  padding: 11px 24px 0;
  text-align: center;
  background: linear-gradient(180deg, #2a2112, #15110a 90%);
}
.plate[data-tint="rare"] {
  background: linear-gradient(180deg, #3d3711, #17140a 90%);
}
.plate[data-tint="unique"] {
  background: linear-gradient(180deg, #43240f, #1a1009 90%);
}
.plate[data-tint="magic"] {
  background: linear-gradient(180deg, #1f2350, #0e1022 90%);
}
.plate[data-tint="deadly"] {
  background: linear-gradient(180deg, #4a1414, #1a0b0a 90%);
}
.plate[data-tint="dangerous"] {
  background: linear-gradient(180deg, #4a2a10, #1a1009 90%);
}
.plate[data-tint="caution"] {
  background: linear-gradient(180deg, #3f3413, #17130a 90%);
}
.plate[data-tint="safe"] {
  background: linear-gradient(180deg, #143a22, #0a160e 90%);
}
.name {
  font: 400 20px/1.2 var(--sc);
  letter-spacing: 0.02em;
  color: var(--gold-hi);
  text-wrap: balance;
}
.plate[data-tint="rare"] .name {
  color: #ffff77;
}
.plate[data-tint="unique"] .name {
  color: #e08040;
}
.plate[data-tint="magic"] .name {
  color: #9a9aff;
}
.name.base {
  font-size: 15px;
  opacity: 0.9;
}
.rule {
  position: relative;
  height: 17px;
  margin: 0 -8px;
}
.rule::before {
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  top: 8px;
  height: 1px;
  background: linear-gradient(90deg, transparent, rgba(200, 170, 109, 0.6), transparent);
}
.rule::after {
  content: "";
  position: absolute;
  left: 50%;
  top: 5px;
  width: 7px;
  height: 7px;
  margin-left: -4px;
  background: var(--bg);
  border: 1px solid var(--gold);
  transform: rotate(45deg);
}

/* Verdict: the answer, in the plate, before anything else. */
.verdict {
  display: flex;
  justify-content: center;
  align-items: baseline;
  flex-wrap: wrap;
  gap: 4px 10px;
  padding-top: 4px;
  font: 700 30px/1.1 var(--serif);
  color: var(--ink-hi);
}
.verdict .amt b {
  font-size: 17px;
}
.verdict .msg {
  font: 400 17px/1.6 var(--serif);
}
.was {
  font: 400 14px/1 var(--serif);
  color: var(--ink-dim);
  text-decoration: line-through;
}
.vsub {
  font-size: 13px;
  color: var(--ink-dim);
}
.vsub.ink {
  color: var(--ink);
}
.vmsg {
  padding: 6px 0 2px;
  font-size: 14px;
  color: var(--ink-dim);
}
.vmsg.warn,
.stale {
  color: var(--caution);
}
.vmsg.err {
  color: var(--err);
}
.stale {
  font-size: 13px;
}
.dim {
  opacity: 0.45;
}

/* Price marks */
.p,
.amt {
  white-space: nowrap;
}
.amt b {
  margin-left: 2px;
  font: 400 0.8em/1 var(--sc);
  letter-spacing: 0.03em;
  color: var(--gold);
}
.coin {
  display: inline-block;
  width: 0.62em;
  height: 0.62em;
  margin-left: 0.22em;
  border-radius: 50%;
  vertical-align: 0.02em;
  box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.7);
}
.coin.ex {
  background: radial-gradient(circle at 35% 30%, #fff3c4, #c99a2e 55%, #6e4c0f);
}
.coin.div {
  background: radial-gradient(circle at 35% 30%, #fff, #d8d2c0 50%, #7c745f);
}
.coin.c {
  background: radial-gradient(circle at 35% 30%, #f3e08a, #8f8a2c 55%, #3f3d12);
}

/* Price axis */
.plot {
  display: block;
  width: 100%;
  height: auto;
}
.plot text {
  font: 400 12px var(--serif);
  fill: var(--ink-dim);
}
.plot .vl {
  fill: var(--gold-hi);
  font-weight: 700;
  font-size: 13px;
}
.plot .band {
  fill: rgba(200, 170, 109, 0.1);
  stroke: var(--edge-hi);
}
.plot .ax {
  stroke: var(--edge);
}
.plot .dot {
  stroke: #000;
  stroke-width: 0.6;
}
.plot .dot.fresh {
  fill: var(--gold-hi);
}
.plot .dot.mid {
  fill: #8f7a48;
}
.plot .dot.old {
  fill: none;
  stroke: var(--caution);
  stroke-width: 1.4;
}

/* Filters folded into one sentence */
.sum {
  display: flex;
  gap: 10px;
  align-items: flex-start;
}
.sum p {
  flex: 1;
  margin: 0;
  font-size: 13.5px;
  color: var(--ink-dim);
}
.sum b {
  font-weight: 400;
  color: var(--ink);
}
.sum b.m {
  color: var(--mod);
}

/* Item lines: the tooltip's own lines, each a checkbox row. Properties parchment,
   mods blue; an unticked line goes dim (colour plus the empty box). */
.lines {
  display: flex;
  flex-direction: column;
}
.line {
  display: flex;
  align-items: center;
  gap: 9px;
  min-height: 27px;
  padding: 1px 0;
  cursor: pointer;
}
.line input[type="checkbox"] {
  appearance: none;
  flex: none;
  width: 15px;
  height: 15px;
  margin: 0;
  border: 1px solid var(--edge);
  background: var(--raised);
  cursor: pointer;
}
.line input[type="checkbox"]:checked {
  border-color: var(--edge-hi);
  background: var(--raised)
    url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 15 15'%3E%3Cpath d='M3 8l3 3 6-7' fill='none' stroke='%23ecd9a4' stroke-width='1.8'/%3E%3C/svg%3E");
}
.line input[type="checkbox"]:disabled {
  opacity: 0.55;
}
.t {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.line.mod .t {
  color: var(--mod);
}
.line.off .t {
  color: var(--ink-dim);
}
.kind {
  flex: none;
  width: 74px;
  font: 400 11.5px/1.3 var(--sc);
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.bound {
  flex: none;
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: 12.5px;
  color: var(--ink-dim);
}
.bound input {
  width: 46px;
  padding: 2px 4px;
  border: 1px solid var(--edge-dim);
  background: var(--raised);
  color: var(--ink);
  font: 400 13px/1.4 var(--serif);
  text-align: center;
  caret-color: var(--gold-hi);
}
.bound input:focus {
  outline: none;
  border-color: var(--edge-hi);
}
.bound input:disabled {
  opacity: 0.4;
}
.sep {
  height: 1px;
  margin: 5px 0;
  background: linear-gradient(90deg, transparent, rgba(200, 170, 109, 0.35), transparent);
}

/* Buttons: the bronze panel button. */
.btn {
  align-self: flex-start;
  padding: 5px 16px 6px;
  border: 1px solid var(--edge);
  background: var(--bronze);
  box-shadow: inset 0 1px 0 rgba(236, 217, 164, 0.14);
  color: var(--gold-hi);
  font: 400 14px/1.4 var(--sc);
  letter-spacing: 0.04em;
  transition:
    border-color 0.15s,
    color 0.15s;
}
.btn:hover:not(:disabled) {
  border-color: var(--edge-hi);
  color: var(--ink-hi);
}
.btn:disabled {
  opacity: 0.55;
  cursor: default;
}
.btn.quiet {
  flex: none;
  padding: 3px 10px 4px;
  background: none;
  box-shadow: none;
  border-color: var(--edge-dim);
  color: var(--gold);
  font-size: 13px;
}

.h {
  margin: 0;
  font: 400 12.5px/1.4 var(--sc);
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--gold);
}

/* Lists: listings and sheet rows */
.list {
  list-style: none;
  margin: 0;
  padding: 0;
}
.list li {
  display: flex;
  justify-content: space-between;
  align-items: baseline;
  gap: 10px;
  padding: 4px 0;
  border-bottom: 1px solid rgba(200, 170, 109, 0.12);
}
.list .p {
  font-weight: 700;
  color: var(--gold-hi);
}
.list .n {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.list .age {
  font-size: 12.5px;
  color: var(--ink-dim);
}
.list li.st .p,
.list li.st .age {
  color: var(--caution);
  font-weight: 400;
}
.list.cols {
  display: grid;
  grid-template-columns: 1fr 1fr;
  grid-template-rows: repeat(5, auto);
  grid-auto-flow: column;
  gap: 0 22px;
}

.msg {
  margin: 0;
  color: var(--ink-dim);
}
.msg.err {
  color: var(--err);
}
.msg.pulse {
  animation: pulse 1.2s ease-in-out infinite alternate;
}
@keyframes pulse {
  to {
    opacity: 0.45;
  }
}
@media (prefers-reduced-motion: reduce) {
  .msg.pulse {
    animation: none;
  }
  .btn {
    transition: none;
  }
}
.note {
  margin: 0;
  font-size: 12.5px;
  color: var(--ink-dim);
}

/* Status line */
.status {
  flex: none;
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  align-items: center;
  padding: 5px 14px 6px;
  border-top: 1px solid var(--edge-dim);
  background: var(--chrome);
  font-size: 12.5px;
  color: var(--ink-dim);
}
.status .p {
  color: var(--gold-hi);
}
.status .old {
  color: var(--caution);
}
/* WebKitGTK paints a native <select>'s value in the GTK theme colour and ignores
   `color`; `appearance: none` makes it honour ours. The caret is drawn on the wrapper. */
.select {
  position: relative;
  display: inline-block;
}
.select select {
  appearance: none;
  -webkit-appearance: none;
  max-width: 160px;
  padding: 2px 22px 3px 8px;
  border: 1px solid var(--edge-dim);
  background: var(--raised);
  color: var(--ink);
  font: 400 13px/1.4 var(--serif);
}
.select select:disabled {
  opacity: 0.7;
}
.select option {
  background: var(--raised);
  color: var(--ink);
}
.select::after {
  content: "";
  position: absolute;
  right: 8px;
  top: 50%;
  width: 5px;
  height: 5px;
  margin-top: -5px;
  border-right: 1.5px solid var(--gold);
  border-bottom: 1.5px solid var(--gold);
  transform: rotate(45deg);
  pointer-events: none;
}

/* Sheet */
.rates {
  padding: 6px 8px 7px;
  border: 1px solid var(--edge-dim);
  background: var(--bg2);
  text-align: center;
  font-size: 14px;
  color: var(--ink-dim);
}
.rates .amt {
  color: var(--gold-hi);
  font-weight: 700;
}
.groups {
  display: flex;
  gap: 2px;
  border-bottom: 1px solid rgba(200, 170, 109, 0.14);
}
.groups button {
  padding: 3px 11px 5px;
  border: 0;
  border-bottom: 2px solid transparent;
  background: none;
  color: var(--ink-dim);
  font: 400 12.5px/1.4 var(--sc);
  letter-spacing: 0.05em;
  text-transform: uppercase;
}
.groups button:hover:not(:disabled) {
  color: var(--ink);
}
.groups button[aria-pressed="true"] {
  color: var(--gold-hi);
  border-color: var(--gold);
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.chips button {
  padding: 2px 9px 3px;
  border: 1px solid var(--edge-dim);
  background: var(--bg);
  font-size: 12.5px;
}
.chips button:hover:not(:disabled) {
  border-color: var(--edge);
}
.chips button[aria-pressed="true"] {
  border-color: var(--edge-hi);
  background: var(--bronze);
  color: var(--gold-hi);
}
.groups button:disabled,
.chips button:disabled {
  opacity: 0.55;
  cursor: default;
}
.find {
  padding: 5px 10px 6px;
  border: 1px solid var(--edge-dim);
  background: var(--raised);
  color: var(--ink);
  font: 400 14px/1.4 var(--serif);
  caret-color: var(--gold-hi);
}
.find:focus {
  outline: none;
  border-color: var(--edge-hi);
}
.find::placeholder {
  color: var(--ink-dim);
}

/* Waystone: severity is always written out; colour only repeats it. */
.level {
  font: 700 30px/1.1 var(--serif);
  text-transform: capitalize;
}
.sev-safe {
  color: var(--safe);
}
.sev-caution {
  color: var(--caution);
}
.sev-dangerous {
  color: var(--dangerous);
}
.sev-deadly {
  color: var(--deadly);
}
.flags {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
}
.flags li {
  display: grid;
  grid-template-columns: 86px 1fr;
  gap: 2px 10px;
  padding: 7px 0;
  border-bottom: 1px solid rgba(200, 170, 109, 0.12);
}
.sev {
  align-self: start;
  padding: 1px 0 2px;
  border: 1px solid;
  background: rgba(0, 0, 0, 0.3);
  text-align: center;
  font: 400 11.5px/1.5 var(--sc);
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.flags b {
  font-weight: 700;
}
.flags .why {
  font-size: 13px;
  color: var(--ink-dim);
}
.flags .mod {
  font-size: 13px;
  font-style: italic;
  color: var(--mod);
}

/* Craft (plan 0005 T7): the level is always written out; colour only repeats it. */
.lv-craft {
  color: var(--safe);
}
.lv-maybe {
  color: var(--caution);
}
.lv-skip {
  color: var(--dangerous);
}
.reasons {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.reasons li {
  display: grid;
  grid-template-columns: 64px 1fr;
  gap: 10px;
}
.note.warn {
  color: var(--caution);
}
.sub {
  margin: 0;
  font-size: 13px;
  color: var(--ink-dim);
}
.wish {
  display: flex;
  flex-direction: column;
}
.wrow {
  padding: 4px 0 5px;
  border-bottom: 1px solid rgba(200, 170, 109, 0.12);
}
.wtop {
  display: flex;
  align-items: center;
  gap: 8px;
}
.wtop .t {
  white-space: normal; /* a hybrid's label is long, and cut it reads like its single */
}
.wtop select {
  width: 112px;
}
.wtop .t,
.hits .pick,
.moves .hit {
  color: var(--mod);
}
.wsub {
  font-size: 12.5px;
  color: var(--ink-dim);
}
.need {
  flex: none;
  width: 50px;
  padding: 1px 0 2px;
  border: 1px solid var(--edge-dim);
  background: var(--bg);
  color: var(--ink-dim);
  font: 400 12px/1.4 var(--sc);
  letter-spacing: 0.05em;
}
.need[aria-pressed="true"] {
  border-color: var(--edge-hi);
  background: var(--bronze);
  color: var(--gold-hi);
}
.x {
  flex: none;
  padding: 0 4px;
  border: 0;
  background: none;
  color: var(--ink-dim);
}
.x:hover:not(:disabled),
.hits .pick:hover:not(:disabled) {
  color: var(--ink-hi);
}
.need:disabled,
.x:disabled,
.hits .pick:disabled {
  opacity: 0.55;
  cursor: default;
}
.hits .pick {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  background: none;
  font: inherit;
  text-align: left;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.btns {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.moves {
  list-style: none;
  margin: 0;
  padding: 0;
}
.moves li {
  padding: 3px 0;
  font-size: 14px;
}
.moves b {
  color: var(--gold-hi);
}
.moves .must {
  font-weight: 700;
}
.moves .risk {
  color: var(--caution);
}
details summary {
  cursor: pointer;
  font-size: 13px;
  color: var(--gold);
}
details > * + * {
  margin-top: 4px;
}
.list.small li {
  padding: 2px 0;
  font-size: 13px;
}
.craft-foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px 8px;
  font-size: 13px;
  color: var(--ink-dim);
}
.craft-foot .find {
  flex: 1;
  min-width: 0;
  padding: 2px 8px 3px;
  font-size: 13px;
}

/* Regex and idle */
.rx {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 2px 10px;
  align-items: center;
  padding: 5px 0;
  border-bottom: 1px solid rgba(200, 170, 109, 0.12);
}
.rx code {
  font: 400 12.5px/1.4 "JetBrains Mono", ui-monospace, monospace;
  color: var(--gold);
}
.rx .btn {
  min-width: 66px; /* "Copy" and "Copied" take the same space */
}
.rx small {
  grid-column: 1 / -1;
  font-size: 12px;
  color: var(--ink-dim);
}
.keys {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.keys div {
  display: flex;
  gap: 10px;
  align-items: baseline;
  color: var(--ink-dim);
}
.keys kbd {
  flex: none;
  padding: 1px 7px 2px;
  border: 1px solid var(--edge);
  background: var(--raised);
  color: var(--ink);
  font: 400 12.5px/1.5 var(--serif);
}
</style>
