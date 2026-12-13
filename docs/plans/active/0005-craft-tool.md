---
status: active
created: 2026-12-10
updated: 2026-12-13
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

[NEEDS CLARIFICATION: what does each 1.0 reforge item's mark become at the Reforging Bench
(Forgemark, Greater and Perfect Forgemark, Upgrading Forgemark, Bloodmark; each applied "in
place of a modifier of your choice", T5 Decision log), and how do the fractured mods they make,
an unrevealed desecrated mod and a revealed Abyssal-lord mod (Amanamu's, of Ulaman, of Kurgal)
appear in the advanced copy? Needs in-game copies. | gates: T3, T5]

[NEEDS CLARIFICATION: are the 1.0 Currency and Essence tab layouts and the count font as in
the pre-1.0 screenshots? Needs one operator screenshot per tab at 1440 height. | gates: T9]

## Tasks

- [x] **T1** — Confirm the data. RePoE publishes 1.0 PoE2 files; record which files and
  fields give item class, affix name, tier order, required level, prefix/suffix, mod family
  and the bases a mod rolls on, and answer the essence-mapping question. Verify: findings in
  the Decision log; one saved sample per file under the engine's test data.
  **Done:** RePoE 1.0.0.2.4. Four files carry what the engine needs (Decision log); tier order
  is derived, and the derivation gives the copied tier for all 18 mods of the buckler, bow and
  sceptre fixtures. Samples for the buckler and the Torment Thirst bow in
  `crates/item-engine/tests/data/repoe/`. Essences, alloys and bones: not in RePoE.
- [x] **T2** — Engine crate with the mod table: the trimmed table type, the RePoE converter,
  the essence map from Path of Building's `Essence.lua`, download with cache, refresh at
  startup and at most daily, keep the old table on failure, expose the data's game version.
  Verify: converter unit tests on the T1 samples and a trimmed `Essence.lua` sample; the crate
  builds with no Tauri dependency.
  **Done:** 13 offline engine tests (the 12 buckler and bow fixture tiers, essence resolution,
  cache round trip, freshness) and an ignored live test pass; `cargo tree` shows no Tauri or
  GTK. Installed overlay, first start: downloaded and saved `mod-table.json` (game version
  1.0.0.2.4, 52 classes, 3,144 mods, 81 essences); second start loaded it without downloading.
- [ ] **T3** — Item state: from the engine's input type, match mods on item class + affix
  name + tier; derive open prefixes and suffixes (with base-specific caps), crafted and
  desecrated slot use, fracturable count, blocking states, and "best tier reachable at this
  item level" per mod family; unknown mods reported, never guessed. The overlay maps
  `ParsedItem` to the input type. Verify: unit tests on the six fixtures in
  `src-tauri/src/trade/fixtures/`, including the legacy-range buckler.
  **Built 2026-12-12, not ticked:** the six fixture tests pass; it is ticked once in-game copies
  answer the reforge clarification above (Decision log).
- [x] **T4** — Wish lists: the saved profile shape (ADR-0008), nine slot types, must-have and
  nice-to-have entries with minimum tier, the worn piece per slot, seeding a list from a
  copied worn piece with its tiers as the minimums, and a search over the mod families that
  roll on a slot. Verify: round-trip and seeding unit tests.
  **Done:** 11 engine tests (the saved shape pinned to literal JSON, file round trip, a file of
  another schema refused and left in place, slot map, seeding, search) and an overlay test
  seeding the off-hand list from the buckler fixture. The live test finds every mapped class
  in RePoE 1.0.0.2.4. Nothing reads or writes the file until T7.
- [ ] **T5** — Rules and moves: each v1 crafting item as a rule (what it needs, what it does,
  level floors, one crafted and one desecrated mod, the 1.0 Fracturing rule), each citing its
  patch note; legal moves for an item state, grouped by control over the wish list (certain,
  narrowing, random). Verify: one test per rule; move-list tests on the fixtures.
  **Built 2026-12-12, not ticked:** the orbs and essences, 14 rule tests and two fixture
  move-list tests; it is ticked once the reforge items are added from the in-game copies
  (clarification above, Decision log).
- [x] **T6** — Verdict: Craft / Maybe / Skip with reasons against the slot's wish list, the
  comparison against the worn piece, and for weapons the DPS beside it. Verify: unit tests
  covering each level and each Skip reason.
  **Done:** 11 engine tests (each level, each Skip reason, the notes, the comparison rows) and
  an overlay fixture test: the Torment bow judged Craft, with the worn Victory Bane's DPS
  beside its own. Nothing calls it until T7.
- [ ] **T7** — Craft tool on the Rail: a craft result on the event contract; the verdict with
  reasons, the grouped moves, wish-list editing (seed, mark, minimum tier, search, profile
  picker), the data's game version and "refresh now"; on Skip the existing price verdict.
  Verify: `npm run build`, event-shape tests; operator-confirmed in-game.
  **Built 2026-12-13, not ticked:** the `Ctrl+Alt+E` craft check, the Craft tool, wish-list
  editing and profiles, 8 craft-result tests including the event shape; `npm run build`
  passes. Ticked once the operator confirms it in-game (Decision log).
- [ ] **T8** — Capture and the "read tab" key: a capture interface with the KWin
  `ScreenShot2.CaptureActiveWindow` implementation (check its `Version` at startup), and a
  dedicated KDE shortcut per ADR-0002. The frame stays in memory. Verify: a capture of the
  game window returns a frame of the expected size; nothing is written to disk.
  **Built 2026-12-13, not ticked:** `Ctrl+Alt+R` captures the active window through KWin and
  reports its size in the Craft tool; 5 unit tests and a live test (a 2580×1430 frame in
  memory, nothing new in `~/Pictures`). Ticked once a capture of the game window is confirmed
  in-game (Decision log).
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

- 2026-12-13 — **T8: `Ctrl+Alt+R` takes one KWin capture and reports it until T9 reads it**
  (operator decisions on the key and on what a press does before the tab reader exists).
  - **Key** (operator): `Ctrl+Alt+R` ("read"), a fifth KDE shortcut (`POE2_READTAB_KEY`) whose
    launcher forwards `--read-tab`. `install.sh` must be run again to register it.
  - **A press** (operator): one capture of the active window, then the Craft tool opens with
    what was captured ("2560×1440 in 21 ms"), or says the frame came out black, the risk for a
    Proton game under XWayland. The frame is dropped until T9 reads it. A failed or black capture
    is never retried: GGG allows one screen read per manual key press (ADR-0009).
  - **Capture interface:** `capture.rs` keeps the per-OS `platform` module of `hotkey.rs`:
    `Capturer::probe()` at startup, `active_window()` per press, a stub off Linux until plan
    0002. The KWin implementation calls `org.kde.KWin.ScreenShot2.CaptureActiveWindow` with
    `native-resolution` over zbus 5 (already in the tree through the single-instance plugin)
    and needs interface version 2 or later; this machine has 5 on KWin 6.8.4. KWin sends the
    reply first, then writes the raw `QImage` rows to the pipe from a worker thread; the frame
    is read into memory as packed RGB from the 32-bit formats KWin gives (4-6, 16-18). Calls and
    the read time out after 3 s so a stalled KWin can't hold the hotkeys.
  - **The card is hidden before the capture,** so the overlay can never be the active window
    taken.
  - **Event contract (ADR-0004):** `read-tab-result` carries `status` (ok, blank, unavailable,
    failed), `message`, `width`, `height` and `millis`. T9 and T10 add what was read.
- 2026-12-13 — **T7: a craft key of its own, a Skip priced once, rings and profiles picked by
  hand** (operator decisions on the key, Skip pricing, worn rings and profiles).
  - **Key** (operator): `Ctrl+Alt+E`, a fourth KDE shortcut (`POE2_CRAFT_KEY`) whose launcher
    forwards `--craft-check`. The check sends the game's advanced copy, `Ctrl+Alt+C`, through
    the price check's copy step (same clipboard poll, same in-flight guard), so T3's mod tiers
    are there. It costs no trade search. `install.sh` must be run again to register it.
  - **Skip** (operator): runs the usual price search once and shows its range under the Skip;
    the full result goes to the Price tool without switching to it. Craft and Maybe never
    search.
  - **Rings** (operator): "Set as worn" adds a ring while fewer than two are stored; with two,
    it offers Replace ring 1 / Replace ring 2. Other slots keep one worn piece. Storing the
    same copy again is refused.
  - **Profiles** (operator): pick, create (starts empty) and rename; no delete. Names are
    trimmed and unique.
  - **Event contract (ADR-0004):** `craft-check-result` carries a `CraftResult` (status and
    message, item, slot, verdict with reasons, notes and rows, moves by group, DPS, worn
    pieces, profiles, list error, game version); `craft-check-price` carries the Skip's
    `PriceResult`. Commands `craft_current`, `craft_set_list`, `craft_set_worn`,
    `craft_profile`, `craft_search` and `craft_refresh_data` each answer with a fresh
    `CraftResult`, the last edit's outcome in its `notice`. T6's `CraftVerdict` is folded
    into it.
  - **Texts are built in Rust**, next to the reasons they name, so the tests check what the
    operator reads. Labels come from the search's wording (`wish::family_label`).
  - **Saving:** the wish-list file lives in the app data folder. An edit is written first and
    kept only once the write succeeds. A file that can't be read is never written over: the
    tool shows the error and editing stays off until it is fixed or moved.
  - **Rarity:** normal and unique items are judged too, which widens the 2026-12-10 "rare
    and magic" entry: the engine reads any rarity, and a unique item stops every move, so it
    shows T6's Skip with that reason rather than an error.
  - **Tests:** 8 craft-result tests on the fixtures: the bow verdict and its rows, the event
    shape, each status's message, seeding by "Set as worn", both rings kept and a third
    replacing the one picked, profiles, an unreadable file never written over, and search.
    The UI was checked at 528×640 in a browser with the Tauri bridge mocked and these
    results as data: every state, and each edit's command payload.
- 2026-12-13 — **T6: the verdict is the engine's `verdict` module, and the must-haves decide
  the level** (operator decisions on the Craft line, the worn piece, lists with no must-haves
  and unknown mods).
  - **API:** `verdict::verdict(table, item, slot's list, read)` gives the level and the
    reasons, worst first. It also gives notes that don't change the level, and one row per
    wish-list entry: the tier on the item, the best tier the item level reaches, and the tier
    on each worn piece. `read` turns a stored worn copy into an item with the caller's parser.
    The overlay's `craft::craft_verdict` passes its own.
  - **Skip:**
    - a state that stops every move (corrupted, mirrored, sanctified, unique; T5);
    - a must-have the base never rolls;
    - a must-have whose minimum tier needs a higher item level (the lowest tier when it has no
      minimum), unless it is already on the item;
    - a must-have fractured under its minimum;
    - a side whose rare limit, less fractured mods that are not must-haves, is below its
      must-haves;
    - the worn piece is at least as good (below).
  - **Worn piece** (operator): Skip when every worn piece read has each wish-list mod,
    nice-to-haves included, at a tier as good as the best this item can reach: a fractured
    mod's own tier, else the item level's best on the base. Room is not counted, so an item
    that could beat the worn piece is never skipped. Rings: both worn rings must be that good.
    That is T4's "against the weaker one" when neither ring is better in every mod.
  - **Maybe:** a must-have needs a mod removed first (operator: Craft needs no removal). That
    is a must-have on the item under its minimum, one sharing a mod group with a mod on the
    item, or more must-haves missing on a side than it has open once rare. Also unidentified
    items, where the base and item-level reasons still apply, and lists with no must-haves,
    such as a seeded list (operator).
  - **Craft:** every must-have is on the item at its minimum, or missing with open room.
  - **Notes:** unknown mods (operator: a note only; each takes its slot as no wish-list mod),
    names two families share at one tier (counted as either), and worn copies that cannot be
    read (a plain copy, a pre-1.0 class).
  - **DPS:** the overlay's `CraftVerdict` carries the item's total DPS and each worn piece's,
    as the copies show them (quality included, not scaled to 20 as the trade filter is). Shown,
    never judged (2026-12-10).
  - **Tests:** 11 engine tests on the samples; four rule changes each fail at least one.
    Overlay: the Torment bow against a main-hand list with the plain Victory Bane copy as the
    worn piece is Craft, notes the worn copy as unread, and shows DPS 235.8 beside 115.2.
- 2026-12-12 — **T5: rules and moves built for the orbs and essences; ticked once the reforge
  items are in** (operator decisions on scope, groups and sanctified items).
  - **API:** `moves::moves(table, item, slot's wish list)` gives the states that stop every
    move, the moves that help (grouped and sorted), the legal moves that don't, and the
    blocked items with why. A move names the crafting item as the game does, its group, its
    hits (missing wish-list families it can add; for a Fracturing Orb, wish-list mods it can
    lock), the wish-list mods a random removal can take, and the game text or patch note
    the rule comes from.
  - **Groups are judged against the wish list** (operator, 2026-12-12). Certain: an essence
    whose mod is a missing wish-list family at the entry's minimum tier. Narrowing: a Greater or
    Perfect orb that can add one, from a pool cut by its floor. Random: the plain orbs,
    Alchemy, Chaos and Fracturing. A legal move that can add no missing wish-list mod is listed
    apart as no help; Annulment always is, since moves are judged one step at a time. Must-have
    hits sort first within a group.
  - **Missing:** a wish-list family that no affix on the item may be; every candidate of a
    name two families share counts as present. A family on the item under its minimum is not
    missing and cannot be added twice.
  - **Can add:** on a side with room (the base's magic or rare limits; for Chaos also a side
    with a mod it may remove), not sharing a mod group with a kept mod, with a tier at or above
    the minimum whose required level is between the floor and the item level.
  - **Floors are hand-written**, being in neither RePoE nor the trade data: Greater
    Transmutation and Augmentation 44 (0.5.0 notes), Perfect 70; Greater Regal, Exalted and
    Chaos 35, Perfect 50 (0.3.0 notes; the 1.0 values from poe2db, 2026-12-12). An item level
    under the floor blocks the orb.
  - **Essences:** table schema 3 carries each essence's kind, read from its `Essence.lua` id
    (live: 19 each of lesser, normal, greater and perfect, 5 corrupted). Lesser, normal and
    greater ones turn a magic item rare; perfect and corrupted ones remove a random mod from a
    rare. Both add a crafted mod, so the crafted slot must be free: the Torment bow's Crafted
    "of Ease" T4 is the Lesser Essence of Haste's bow mod. The essence mod's tier is its place in
    the base's pool; a mod outside the pool meets only an entry with no minimum. Item level is
    not checked for essences, an assumption.
  - **Fracturing:** a rare with at least 4 fracturable mods (T3's count, crafted included by
    assumption) and no fractured one ("Cannot be used on Fractured items", 1.0 game text).
    Fractured mods are never removed by a move.
  - **Sanctified stops every move**, like corrupted (operator, 2026-12-12; not confirmed in
    game). Mirrored, unidentified and unique items have no moves either.
  - **The reforge items exist in the 1.0 data** (trade category "Forgemarks & Bloodmarks"):
    Crimson, Sanguine and Sovereign Iron (weapons, quivers), Scarlet, Incurable and Undying Hide
    (armour, belts) and Vermilion, Auric and Eternal Gold (amulets, rings) apply a Forgemark,
    Greater Forgemark or Perfect Forgemark "in place of a modifier of your choice". Raw
    Bloodstone does the same on jewels. Crimson Copper, Leather and Silver apply an Upgrading
    Forgemark to "upgrade the tier of the modifier at the Reforging Bench". The Bloodvials
    apply a Bloodmark in place of a suffix of your choice. In RePoE the mark is a `reforged`
    mod that stores the currency and the mod it replaced. What a mark becomes needs the
    in-game copies, so they are not rules yet.
  - **Left out:** bones and omens (T12; this narrows T1's "bones: hand-written in T5");
    Hinekora's Lock, which changes the next currency used, like an omen (with T12); alloys,
    whose mods are outside every slot's pool, so no wish list can name them (this narrows T1's
    "alloys: hand-written in T5"); Divine, Vaal, Chance, Artificer's, quality items and
    Scroll of Wisdom, which add no mod a wish list can name.
  - **Which items exist:** trade2 `data/static` (2026-12-12) is the reference. RePoE
    `base_items` still marks PoE1 items (bestiary nets, Harbinger scrolls) as released.
  - **Tests:** 14 rule tests against the samples (each orb kind, the floors, both essence
    kinds, crafted slot, mod type, group clash, blocking states, order). Fixture move lists:
    the full buckler can only fracture or reroll; the item-level-45 bow is under the Perfect
    Chaos floor and can lock its crafted mod. The live test finds Lesser, normal and Greater
    Essence of Ruin certain for chaos resistance on a magic buckler.
- 2026-12-12 — **T4: wish lists are the engine's `wish` module, saved as `wish-lists.json`**
  in the folder the caller names. From T7 that is the overlay's app data folder
  (`~/.local/share/io.olund.poe2overlay/`), not the cache folder: it is player data.
  - **Shape, schema 1:** `{schema, active, profiles: {name: {slots: {slot: {entries: [{family,
    need: "must" | "nice", min_tier}], worn: [copy text]}}}}}`, written pretty-printed. A test
    pins it to literal JSON; changing it needs a new schema.
  - **Rings:** both worn rings are kept; T6 judges a new ring against the weaker one
    (operator, 2026-12-12). Every other slot keeps one worn piece.
  - **Worn piece:** the advanced copy as text, parsed again on each use, so parser and table
    fixes reach it and T6's weapon DPS comes from the overlay's parser. Another reader of the
    file needs a parser (operator, 2026-12-12).
  - **Seeding:** each mod matched to one family becomes a nice-to-have entry with its tier as
    the minimum (operator, 2026-12-12). A family already listed keeps its entry, so seeding from
    the second ring adds to the first and the player's edits stay. A header that is unknown or
    shared by two families is returned to the caller, not added. Seeding does not store the
    worn piece; the caller does.
  - **Minimum tier:** optional on every entry; none means any tier. A must-have added from
    the search starts without one until the player sets it.
  - **Slots:** every weapon class is main hand, including a one-handed weapon wielded in the
    off hand (operator, 2026-12-12). Off hand is bucklers, crest shields, foci, quivers, targes
    and tower shields. The live test checks every mapped class exists in RePoE.
  - **Search:** the families on any of the slot's classes whose label holds every word of the
    query, prefixes first. The label is the tier-1 text with numbers as `#` ("+# to maximum
    Life"); the tier count is the most on any base of the slot.
  - **Errors:** no file reads as none. An unreadable file, or one of another schema, is an
    error, and the caller must not save over it.
  - **Left to T7:** editing, profile create and rename, and which worn piece a new copy
    replaces. The fields are public.
- 2026-12-12 — **T3: item state built; ticked once in-game copies confirm the headers still
  open** (fractured, reforged, unrevealed desecrated, Abyssal-lord).
  - **Input:** the engine's own `Item`: class, base line, rarity, item level, the affix
    headers, and the corrupted, mirrored, unidentified and sanctified flags. The parser keeps
    each prefix/suffix header (side, source word, affix name, tier) in `ParsedItem.affixes`,
    beside the stat lines pricing reads; `craft::engine_item` maps it. A source word other than
    Crafted, Desecrated or Fractured is kept as shown; a header with no name or tier still
    takes its slot.
  - **Matching:** side + affix name + tier in the base's pool, whatever the source word. On
    gear, two families can share a name at one tier (maces, swords, wands, talismans): both
    are reported, none picked. The header's tags could tell them apart later.
  - **Base:** the exact base line, else the longest base name the line contains (magic items).
  - **Affix limits:** Path of Building's rule (`Classes/Item.lua`): 1 per side on magic items
    and 3 on rares, moved by the base's implicit and held to 0-2 and 0-6. 13 amulet and ring
    bases change it (Penumbra Ring +2 / -2); table schema 2 carries the change per base.
    Jewels and waystones are not modelled (out of scope).
  - **Fracturable:** regular and crafted mods. Crafted ones counting is an assumption to
    check in game (operator, 2026-12-12: not known).
  - **Blocks:** corrupted, mirrored, unidentified, sanctified, unique. Which moves each one
    rules out is T5's.
  - **Abyssal-lord mods** (Amanamu's, of Ulaman, of Kurgal) are not in RePoE's per-base
    pools: they roll only through an omen's hidden tag. They show as unknown and still count
    as the desecrated mod (operator, 2026-12-12: defer until a copy exists).
  - **T3 → T7: the price check copies with plain Ctrl+C**, which has no affix headers; the
    engine answers such a copy with "needs an advanced copy". The Craft tool's key must send
    Ctrl+Alt+C.
  - **Fixtures:** the buckler (with its legacy Adroit roll), the Torment Thirst bow and the
    sceptre match all six mods. The plain bow copy needs an advanced copy. Arvil's Wheel's
    pre-1.0 "Shields" class is unknown. The waystone's 0.5 suffix "Flaming" is not in 1.0
    and is reported unknown. The samples gained the sceptre, waystone and Penumbra Ring cases.
- 2026-12-12 — **T2: the engine crate owns the download and the disk cache; the overlay
  starts it in T2** (operator decisions).
  - **Crate:** `crates/item-engine/`, its own `Cargo.lock` for standalone tests. The overlay
    depends on it by path, with no Cargo workspace: the release build and `install.sh` read
    `src-tauri/target`.
  - **Engine API:** `convert::build` (sources → table) and `store::{download, refresh, load,
    save, is_fresh}`. The caller asks `is_fresh` and keeps its own table when `refresh` fails.
  - **Overlay:** `mod_table.rs` loads `mod-table.json` from the app cache folder
    (`~/.cache/io.olund.poe2overlay/`) at startup, downloads again in the background when it is
    a day old or missing, and holds it in state. It uses the pricing client. A refresh while
    running comes with T7, which reads the table on each check.
  - **Sources:** RePoE `version.txt` (the game version), `mods`, `mods_by_base`, `base_items`
    and `item_classes` (`.min.json`), and Path of Building's `dev` `Essence.lua`. That is about
    1.1 MB compressed, downloaded whole once a day. reqwest's `gzip` feature unifies across the
    build, so the overlay's trade2 and poe.ninja requests accept compressed replies too.
  - **All or nothing:** any failed download or parse keeps the previous table.
  - **Table, schema 1:** classes by the copy's class name, each with its prefix/suffix pools
    (mod family → mod ids, tier 1 first; identical pools stored once) and base name → pool
    indices. The mods any pool or essence names; essence name → class name → mod id. On
    1.0.0.2.4: 52 classes, 3,144 mods, 81 essences, 1.4 MB.
  - **Display-only essence mods** (`EssenceDisplay*`, RePoE generation type `unique`) are kept
    as neither prefix nor suffix; what such an essence does is T5's.
  - **Not read yet:** the corrupted and unique pools, and `mods_by_base`'s `conditional_mods`
    (15 tag-set entries in wands, staves and hidden items, listing spell-element mods).
  - **Correction to T1:** `Essence.lua` has 82 entries, 81 naming mods, not 76.
- 2026-12-12 — **T2, T5: essences come from Path of Building's `Essence.lua`** (operator
  decision), a second source the converter downloads and caches like RePoE, never checked in.
  It narrows the 2026-12-10 "Path of Building the cross-check" entry for essences only.
  - **Why:** it is generated from the game files, and its mod ids and class keys are RePoE's
    (T1). A hand-written table of 76 essences across about 30 classes would go stale unnoticed.
  - **Branch:** `dev` (`raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/
    dev/src/Data/Essence.lua`). On 2026-12-12 `master` still has the pre-1.0 classes (no
    `TowerShield`, `Targe` or `CrestShield` keys).
  - **Cost:** the converter parses one generated Lua table shape (essence id → `name`, `type`,
    `tierLevel`, `mods` = class key → mod id). It lags RePoE by days after a patch; until it
    catches up, an essence whose mod id RePoE no longer has is left out of the moves, never
    guessed.
- 2026-12-12 — **T1: the fields, from RePoE 1.0.0.2.4** (files dated 2026-12-12 02:58 GMT,
  about a day after launch).
  - **Item class:** `base_items[id].item_class` is a key into `item_classes.json`, whose `name`
    is the plural the copy's `Item Class:` line shows (Bucklers, Bows, Body Armours, Sceptres:
    the fixtures agree). `mods_by_base.json` is keyed by that plural.
  - **Bases a mod rolls on:** `mods_by_base[class][tag set]` holds `bases` (base ids) and
    `mods`: per pool (`prefix`, `suffix`, `corrupted`, `unique`, `expedition_logbook`), per mod
    family, mod id → required level. The tag set is the base's `base_items` tags, comma-joined.
    `mods[id].spawn_weights` say the same as 0/1 tag lists, unresolved.
  - **Affix name** `mods[id].name`; **prefix/suffix** `mods[id].generation_type`; **required
    level** `mods[id].required_level` (also the value in `mods_by_base`).
  - **Mod family:** `mods[id].type`, which every tier of a family shares and `mods_by_base`
    groups by. `mods[id].groups` is the coarser exclusion group (one mod per group on an item):
    1,658 of 2,703 item prefixes and suffixes have a group other than their type.
  - **Tier order:** no field. Tier N is the Nth-highest required level within the family, in
    the pool of the item's own tag-set entry. It gives the copied tier for all 18 mods of the
    buckler, Torment Thirst bow and sceptre fixtures (0.5 copies, 1.0 data). No gear family has
    two tiers at one required level; the 76 pools that do are Heist, Ultimatum and coin items.
  - The buckler's Adroit T2 rolls 182-204 against 1.0's 208-234 and still matches on name and
    tier, as ADR-0008 expects of legacy items.
- 2026-12-12 — **T1 → T3: a desecrated mod on gear is a regular item mod.** The bow's
  Desecrated "Mercenary's" T5 is `LocalIncreasedPhysicalDamagePercentAndAccuracyRating4`,
  tiered in the bow's own prefix pool. Domain `desecrated` holds the Abyssal-lord mods (tags
  `ulaman_mod` 93, `amanamu_mod` 74, `kurgal_mod` 74) and jewel, waystone and Altered
  Collarbone (`breach_desecration`) mods. Domain `reforged` holds 14 placeholders
  (`ReforgedPrefix1-7`, `ReforgedSuffix1-7`, no name or text), which say nothing about the
  reforge material: the second clarification stays open.
- 2026-12-12 — **T1 → T5: RePoE does not say which essence, alloy or bone adds which mod.**
  RePoE's essence exporter is PoE1-shaped and `essences.json` is not published for PoE2 (404).
  - **Essences:** Path of Building PoE2's `src/Data/Essence.lua` (1.0 export, 2026-12-11) maps
    76 essences to a mod id per item class; all 129 ids exist in RePoE 1.0, and its class keys
    are `item_classes` keys (`TowerShield`, `Warstaff`, `TrapTool`). Whether to use it is the
    open clarification above.
  - **Alloys:** 13 alloy items in `base_items`, 63 `Alloy*` mods in `mods.json` (spawn weight
    0); neither source links an alloy to its mods. Hand-written in T5.
  - **Bones:** 12 items; `base_items` descriptions name what each desecrates (Jawbone: weapon or
    quiver; Rib: armour; Collarbone: amulet, ring or belt; Cranium: jewel; Vertebrae: waystone;
    Altered Collarbone: jewellery with "otherworldly modifiers"), and `drop_level` is 25 / 61 /
    75 for Gnawed / Preserved / Ancient. The level limits (Gnawed "Maximum Item Level: 64",
    Ancient "Minimum Modifier Level: 40") are in neither source. Hand-written in T5.
- 2026-12-12 — **T1: the samples sit where T2 creates the crate,**
  `crates/item-engine/tests/data/repoe/`; T2 moves them if the crate lands elsewhere.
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
