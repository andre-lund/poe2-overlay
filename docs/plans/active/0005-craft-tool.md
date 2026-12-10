---
status: active
created: 2026-12-10
updated: 2026-12-10
adrs: [8, 9]
---

# Plan: Craft tool — base verdict, moves and owned inventory

## Intent

Crafting in PoE2 is hard to reason about in the moment: whether a found item is worth
working on, and which of the items in the stash can be used on it next. This plan adds a
Craft tool to the Rail that answers both for gear the player will wear, measured against
wish lists the player sets, using an inventory read from the stash tabs.

## Approach

Decided in [ADR-0008](../../adr/0008-item-engine-crate-wish-list-target.md) (item engine
crate, wish-list target, rule-based advice) and
[ADR-0009](../../adr/0009-inventory-from-one-screen-read-per-key-press.md) (inventory from
one screen read per key press). Research:
[docs/research/CRAFTING-HELPER.md](../../research/CRAFTING-HELPER.md).

Three slices, each usable alone:

- **Engine and verdict (T1-T6):** mod table from RePoE, item state, wish lists, rules, verdict
  and moves. Testable against the item fixtures with no UI.
- **Craft tool (T7):** the fifth Rail tool, moves shown without ownership.
- **Inventory (T8-T11):** capture, tab reader, store, and moves tagged owned or not owned.

Code starts when RePoE publishes 1.0 mod data (T1). Plan 0003's open tasks come first.

Out of scope, recorded so it is not re-litigated: ranking moves by odds or cost (no 1.0
weights yet; licence open); trade searches for a finished item's value; jewels, waystones,
tablets, flasks and charms; Socketables, Breach and Expedition tabs; reading general slots
or the bag; tracking spending; the Windows capture (plan 0002).

[NEEDS CLARIFICATION: do RePoE's PoE2 files say which essence, alloy and bone adds which
mod? If not, that mapping is hand-written in T5. | gates: T5]

[NEEDS CLARIFICATION: what does the 1.0 reforge material do exactly (its name, whether the
player picks the mod it replaces), and how do the fractured mods it makes and an unrevealed
desecrated mod appear in the advanced copy? Needs in-game copies. | gates: T3, T5]

[NEEDS CLARIFICATION: are the 1.0 Currency and Essence tab layouts and the count font as in
the pre-1.0 screenshots? Needs one operator screenshot per tab at 1440 height. | gates: T9]

## Tasks

- [ ] **T1** — Confirm the data. RePoE publishes 1.0 PoE2 files; record which files and
  fields give item class, affix name, tier order, required level, prefix/suffix, mod family
  and the bases a mod rolls on, and answer the essence-mapping question. Verify: findings in
  the Decision log; one saved sample per file under the engine's test data.
- [ ] **T2** — Engine crate with the mod table: the trimmed table type, the RePoE converter,
  download with cache, refresh at startup and at most daily, keep the old table on failure,
  expose the data's game version. Verify: converter unit tests on the T1 samples; the crate
  builds with no Tauri dependency.
- [ ] **T3** — Item state: from the engine's input type, match mods on item class + affix
  name + tier; derive open prefixes and suffixes (with base-specific caps), crafted and
  desecrated slot use, fracturable count, blocking states, and "best tier reachable at this
  item level" per mod family; unknown mods reported, never guessed. The overlay maps
  `ParsedItem` to the input type. Verify: unit tests on the six fixtures in
  `src-tauri/src/trade/fixtures/`, including the legacy-range buckler.
- [ ] **T4** — Wish lists: the saved profile shape (ADR-0008), nine slot types, must-have and
  nice-to-have entries with minimum tier, the worn piece per slot, seeding a list from a
  copied worn piece with its tiers as the minimums, and a search over the mod families that
  roll on a slot. Verify: round-trip and seeding unit tests.
- [ ] **T5** — Rules and moves: each v1 crafting item as a rule (what it needs, what it does,
  level floors, one crafted and one desecrated mod, the 1.0 Fracturing rule), each citing its
  patch note; legal moves for an item state, grouped by control over the wish list (certain,
  narrowing, random). Verify: one test per rule; move-list tests on the fixtures.
- [ ] **T6** — Verdict: Craft / Maybe / Skip with reasons against the slot's wish list, the
  comparison against the worn piece, and for weapons the DPS beside it. Verify: unit tests
  covering each level and each Skip reason.
- [ ] **T7** — Craft tool on the Rail: a craft result on the event contract; the verdict with
  reasons, the grouped moves, wish-list editing (seed, mark, minimum tier, search, profile
  picker), the data's game version and "refresh now"; on Skip the existing price verdict.
  Verify: `npm run build`, event-shape tests; operator-confirmed in-game.
- [ ] **T8** — Capture and the "read tab" key: a capture interface with the KWin
  `ScreenShot2.CaptureActiveWindow` implementation (check its `Version` at startup), and a
  dedicated KDE shortcut per ADR-0002. The frame stays in memory. Verify: a capture of the
  game window returns a frame of the expected size; nothing is written to disk.
- [ ] **T9** — Tab reader for Currency and Essence: slot maps from the operator's 1.0
  screenshots, tab recognition by slot pattern, the filled-or-empty test, digit templates for
  counts (including "K" forms as uncertain), filled general slots counted as skipped, and the
  reject threshold. Scaled by game height. Verify: tests on the reference screenshots checked
  in as fixtures, including the pre-1.0 ones as a second layout if they differ.
- [ ] **T10** — Inventory store and section: the per-league file (ADR-0009); the read result
  list with uncertain counts marked; the inventory section in the Craft tool with each tab's
  age and hand edits; "set as owned count" on a currency price check. Verify: store unit
  tests; operator-confirmed in-game.
- [ ] **T11** — Owned moves: tag each move owned or not owned from the inventory and order
  owned first within each group. Verify: move-list tests with a fixture inventory.
- [ ] **T12** — Ritual and Abyss tabs (omens, bones): slot maps and the matching rules in T5's
  narrowing group. Verify: as T9, on operator screenshots of both tabs.
- [ ] **T13** — Docs: `CONTEXT.md` terms (item engine, wish list, base verdict, move,
  inventory read), README feature list, INSTALL note for the new shortcut and for what the
  app reads from the screen.

## Decision log

- 2026-12-10 — **T2: RePoE is the mod-data source, Path of Building the cross-check.** RePoE
  is plain JSON and updated about a day after the last patch; Path of Building took 3-7 days
  and needs Lua parsing. The converter is the only code that knows the source format.
- 2026-12-10 — **T2: mod data is downloaded and cached, like the trade tables.** No game data
  in the repo or the app; a patch needs no overlay release.
- 2026-12-10 — **T7: v1 leads with "I found this, should I keep working on it?"** The
  blank-base case for a planned craft is built later on the same checks.
- 2026-12-10 — **T7: v1 covers rare and magic weapons, armour and jewellery.**
- 2026-12-10 — **T6: weapons are judged by mods like every other slot.** DPS is shown beside
  the verdict against the worn weapon; no reachable-DPS estimate.
- 2026-12-10 — **T9: tested on one setup only.** 1440 high, default UI scale, English,
  keyboard-and-mouse UI. Other setups are untested until needed.
- 2026-12-10 — **T10: the inventory is a section of the Craft tool, not a sixth Rail tool.**
- 2026-12-10 — **T10: `poe2-mcp` keeps its own manual snapshot for now.** One writer per file;
  pointing it at the overlay's inventory is a later change.
