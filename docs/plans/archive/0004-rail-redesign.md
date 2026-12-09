---
status: done
created: 2026-12-09
updated: 2026-12-09
completed: 2026-12-09
adrs: [4, 5, 6, 7]
commit refs: [81efed6 (T1, T2, T3, T9), 93c1e5b (T4, T5, T6, T7, T8, T9, T10), 70c40b5 (T11)]
---

# Plan: Rail redesign of the overlay

## Intent

The overlay works but reads poorly in play: the price is hard to spot among ten
listing rows, the filters are a wall of checkboxes, the four tools (price check,
price sheet, waystone danger, regex) look like separate programs, and the card is
flat next to the game's own tooltips. This plan rebuilds the interface as the
"Rail" direction chosen in the design deck: one framed window with a tool rail, a
single price verdict with a price axis under it, filters folded into one
sentence, and a status line with the league and currency rates on every tool.

## Approach

The design is decided in the deck, round 2
(`docs/design-deck/index.html`, published as "PoE2 Overlay Design Deck"). The
deck is the visual reference for every task below; this plan does not restate
its layouts. The rulings on its open questions are in the Decision log.

Nothing here changes a hard-to-reverse decision. The pricing core and event
contract stay as in
[ADR-0004](../../adr/0004-pricing-core-warm-client-event-contract.md); the new
payload fields are additive. The danger check
([ADR-0005](../../adr/0005-waystone-danger-check-on-price-check.md)), the
clipboard write for regex
([ADR-0006](../../adr/0006-regex-cheatsheet-clipboard-write.md)) and typed
filters with on-demand keyboard focus
([ADR-0007](../../adr/0007-ondemand-keyboard-focus-typed-filters.md)) keep their
behaviour and get new markup only.

- **Order:** backend data first (T1-T3), test-first in Rust, so the frontend
  tasks only render what the payload already carries. Then the window (T4), the
  shared frame (T5), and one task per tool (T6-T10).
- **Depends on plan 0003 T9.** T9 (currency reference rates) touches
  `src/App.vue` and `src-tauri/src/trade/ninja.rs` and is not committed yet. It
  lands before T2 and T5 start, because both build on its rates line.
- **Frontend checks.** The repo has no frontend test runner and this plan does
  not add one. Logic that needs a test (the verdict rule, stack totals, listing
  age in hours) is computed in Rust and sent in the payload. Frontend tasks are
  verified with `npm run build` and a look in-game.
- **Fonts and tokens.** The app keeps Fontin and Fontin SmallCaps and the
  `.overlay-root` tokens from `DESIGN.md`. The deck's Alegreya is only its
  stand-in for Fontin and is not adopted.

## Tasks

- [x] **T1** — Verdict and listing age in the gear result. In
  `src-tauri/src/trade/`, add a numeric age in hours to `Listing` and a verdict
  to `PriceResult`: leave out listings priced under 60% of the median, then
  report the low and high of the cheaper half of the rest, plus how many
  listings were left out and their lowest price. Tests first: ten listings with
  one stale outlier, all listings equal, one listing, two listings, none.
  **Done:** `trade/verdict.rs` (`Verdict`, 7 tests) set on gear results in
  `gear.rs`; `Listing.age_hours` from the `indexed` timestamp (1 test); checked
  live against trade2 (Standard, pre-launch).
- [x] **T2** — Rates and league on every result. Send the "1 D = N E, N C"
  rates and the league list with the gear, bulk, sheet, danger and regex
  payloads, so the status line has the same data on every tool. Reuses the
  rates code from plan 0003 T9. Tests first: each payload carries rates, and
  rates are absent (not zero) when poe.ninja has none.
  **Done:** `Market` (league, leagues, div and chaos rates, rates age) on
  `PriceResult` and `PriceSheet`, plus `get_market` and `set_league` commands for
  the tools with no pricing payload; 4 tests, checked live against poe.ninja.
- [x] **T3** — Stack size on a currency check. Parse the `Stack Size: n/m` line
  into `ParsedItem` and send the stack count and the stack's total value with
  the bulk result. Tests first: a stack of 12, a stack of 1, no Stack Size line.
  **Done:** `ParsedItem.stack_size`, `PriceResult.stack_value` (`StackValue`:
  count, total, total text) on every poe.ninja result; 4 tests, checked live
  (stack of 7).
- [x] **T4** — Window size. Change the layer-shell surface in
  `src-tauri/src/overlay.rs` from 470×640 to 528×640, still centred. Verify
  in-game that the surface draws whole (the plan 0003 T8 strip bug was a
  full-window draw problem, so check this one on its own before any markup
  changes).
  **Done:** `OVERLAY_W` 528 in `overlay.rs`; the release build draws whole on the
  desktop at 528×640 (screenshot of the real surface). The in-game check is queued
  in `docs/review-queue.md`.
- [x] **T5** — Shared frame in `src/App.vue`: the corner-bracketed frame with
  the noise texture, the tool rail (Price, Sheet, Waystone, Regex) that replaces
  the separate panels' own headers, the header plate, coin marks with ex, div
  and c, squared checkboxes, and the status line with the league picker and the
  rates from T2. The four tools keep their current bodies inside the new frame
  until T6-T10 replace them. Update the token and component sections of
  `DESIGN.md` in the same task.
  **Done:** `src/App.vue` rebuilt on the Rail: frame, rail, plates, coin marks,
  squared checkboxes, status line with the league picker; `DESIGN.md` rewritten.
- [x] **T6** — Price tab, gear: the verdict from T1 as the headline, with the
  left-out listings named under it; the price axis (the fetched listings on a
  log scale, filled marks listed within 12 h, hollow marks 72 h or older, the
  verdict range bracketed); the filters folded into one sentence with "Change"
  opening the lines in place as checkbox rows with a min field; the listing list
  in two columns under the filters. After "Search again", the old range stays
  struck through next to the new one. The header plate is tinted by rarity.
  **Done:** verdict, left-out line, price axis, filter sentence with Change/Done,
  two-column listings, struck-through previous range; checked in a browser harness.
- [x] **T7** — Price tab, currency: the unit price as the verdict and the stack
  total from T3 under it.
  **Done:** unit price in the plate, "Your stack of N is worth …", and its value
  in chaos under "Also worth".
- [x] **T8** — Sheet tab in the new frame: group and category tabs, the find
  field, the rows with coin marks, and the "poe.ninja down" state.
  **Done:** group tabs, chips, find field, coin-marked rows, the Currency rates
  strip and the poe.ninja-down message; checked live on the desktop.
- [x] **T9** — Waystone tab: the header plate tinted by danger level with the
  level written out, the flagged mods only with a count of the rest, and the
  Safe state.
  **Done:** `DangerReport.unflagged` (2 tests, one on a real copy) and the Waystone
  tool: tinted plate,
  level written out, severity counts, flagged mods, the Safe state.
- [x] **T10** — Regex tab and the idle screen: a Copy button on each pattern
  row in place of the whole row as the button, and the idle screen with the
  hotkeys.
  **Done:** Copy button per pattern (fixed width so "Copied" does not shift it),
  idle screen with the three hotkeys; the regex tool is reachable from the rail.
- [x] **T11** — Docs and deck: update `README.md` screenshots and
  `PRODUCT.md`/`DESIGN.md` where the redesign changed them, and mark the deck's
  round 2 as built.
  **Done:** `docs/theme-preview.png` regenerated (four tools), `README.md`,
  `PRODUCT.md` and `DESIGN.md` updated; the deck marks round 2 built and Q2-Q11
  decided, republished.

## Decision log

- 2026-12-09 — **T5: Rail is the shell, with the Ladder's price axis on the
  Price tab** (deck Q1, decided by the user). Ladder and Ledger stay in the deck
  as round 1 for reference only. Governs `src/App.vue`.
- 2026-12-09 — **The user accepted the deck's recommendations for Q2-Q11 as
  they stand.** The entries below record each one.
- 2026-12-09 — **T1: the verdict rule is "leave out listings under 60% of the
  median, then show the range of the cheaper half", and what was left out is
  always named** (Q2). It is computed in `src-tauri/src/trade/mod.rs`, not in
  the frontend, so it has tests.
- 2026-12-09 — **T6: filters are folded into one sentence; "Change" opens the
  item lines in place** (Q3). Rejected: the item always shown line by line.
- 2026-12-09 — **T4: the window stays centred for this build** (Q4). Docking to
  an edge needs a setting for which edge is free and is not in this plan.
  Governs `src-tauri/src/overlay.rs`.
- 2026-12-09 — **T2, T5: the league and the div and chaos rates sit in a status
  line on every tool** (Q5).
- 2026-12-09 — **T3, T7: a currency check shows what the whole stack is worth**
  (Q6).
- 2026-12-09 — **T5: prices are a coin mark with ex, div and c, in place of the
  letters E, D and C** (Q7). This changes the `display` text the backend builds
  in `src-tauri/src/trade/`; the frontend draws the coin.
- 2026-12-09 — **T6, T9: the header plate is tinted by rarity, and by danger
  level on a waystone; the level is still written out** (Q8), so colour is never
  the only signal, as `DESIGN.md` requires.
- 2026-12-09 — **T9: a waystone shows the flagged mods only, with a count of
  the rest** (Q9).
- 2026-12-09 — **T10: each regex row gets a Copy button; the row itself is no
  longer the button** (Q10).
- 2026-12-09 — **T6: the exact listing list stays under the filters, in two
  columns** (Q11). The axis shows the shape; the list has the exact ages.
- 2026-12-09 — **T1: listings with no exchange rate (`exalt_val` 0) are ignored
  by the verdict, not counted as left out**, so an unknown currency never reads
  as a stale price. The verdict is `None` when nothing is priced, and on bulk and
  error results. Range ends use the same exalt-or-divine text as bulk pricing
  (`ninja::display_value`, now `pub(super)`). Governs
  `src-tauri/src/trade/verdict.rs`, `src-tauri/src/trade/gear.rs`.
- 2026-12-09 — **T1: `Listing.age_hours` is a number beside the existing `age`
  text**, not a replacement, so today's listing rows keep working until T6.
  Governs `src-tauri/src/trade/mod.rs`.
- 2026-12-09 — **T5: `src/App.vue` stays one file for this plan.** Splitting it
  into components is separate work.
- 2026-12-09 — **T2: the status line's data is one `Market` value, carried on
  `PriceResult` and `PriceSheet` and fetched by `get_market`/`set_league` for the
  waystone, regex and idle screens**, in place of a field on the danger and regex
  payloads: those are built without the pricing state. `Market` reports no rates
  (not the built-in seeds) until poe.ninja has answered for the league. Governs
  `src-tauri/src/trade/mod.rs`, `src-tauri/src/lib.rs`.
- 2026-12-09 — **T3: every poe.ninja result carries `bulk`, with a stack of 1 when
  the copy has no Stack Size line; a Divine Orb stack is valued in exalts**, as its
  unit price is ("3 Divine Orbs are worth 3 div" says nothing). Governs
  `src-tauri/src/trade/mod.rs`, `src-tauri/src/trade/parse.rs`.
- 2026-12-09 — **T5: this replaces the Q7 entry above on where the coin marks come
  from: the backend keeps its `E`/`D`/`C` display letters and the frontend draws the
  coin and unit (ex, div, c)**, so the display text, its tests and plan 0003 T9's
  rates line stay as they are. Governs `src/App.vue`.
- 2026-12-09 — **T5: the stylesheet is unscoped, and its token values are the
  deck's kit, not the old `DESIGN.md` table**: the price marks are drawn by a render
  function that scoped styles do not reach, and the app is one component. The base
  button reset uses `:where()` so component classes win without `!important`.
  Governs `src/App.vue`, `DESIGN.md`.
- 2026-12-09 — **T5: the status line shows the rates' age only once it passes the
  15-minute refresh (`RATES_TTL`)**, in caution; a fresh age is in the tooltip. With
  the age always shown the line wrapped at 528 px. Governs `src/App.vue`.
- 2026-12-09 — **T5: each tool keeps its last content while another is shown**: a
  waystone check no longer clears the last price, and a price check no longer
  clears the sheet. Governs `src/App.vue`.
- 2026-12-09 — **T6: each range or stat line edits one bound: min, or max for a
  reduced mod (seeded on the max side)**, as the deck draws one field per line. A
  pinned waystone tier keeps its max. Governs `src/App.vue`.
- 2026-12-09 — **T8: the Currency sheet's strip draws plan 0003 T9's rates line with
  coin marks**, rather than a second copy of the status line's rates. Governs
  `src/App.vue`.
- 2026-12-09 — **T9: the unflagged count skips the parser's name and base-type
  lines**, which `collect_stats` keeps as stats. Governs `src-tauri/src/danger.rs`.
- 2026-12-09 — **T10: the regex tool has a tab on the rail and still no hotkey**;
  `Ctrl+Alt+F` stays the price sheet (ADR-0006), and the `show-regex` listener stays
  for a restored hotkey. Governs `src/App.vue`, `src-tauri/src/lib.rs`.
- 2026-12-09 — **T1: the verdict lives in its own module, `trade/verdict.rs`**, not in
  `trade/mod.rs` as the first T1 entry says; `gear.rs` sets it on the result.
  Governs `src-tauri/src/trade/verdict.rs`.
- 2026-12-09 — **T4: built and checked out of the order the task asked for.** The
  task said to check the 528 px surface in-game on its own before any markup; the
  agent cannot run the game, so T4 was built with T5-T10 and the real surface was
  checked on the desktop afterwards. The in-game check is queued in
  `docs/review-queue.md`, and a failure there reopens T4 first. Governs
  `src-tauri/src/overlay.rs`.
- 2026-12-09 — **T2: the status line refreshes on every tool switch, waystone check
  and regex open**, not only when empty (review pass): the instance stays warm for
  hours, and the tools with no payload of their own kept the last check's rates.
  Governs `src/App.vue`.
- 2026-12-09 — **T3: `Bulk`/`bulk` renamed `StackValue`/`stack_value`** (review pass):
  **Bulk** is the glossary's pricing path, not an amount; `CONTEXT.md` gains the
  term. Governs `src-tauri/src/trade/mod.rs`, `src/App.vue`.
- 2026-12-09 — **T7: "Your stack of N is worth …" shows only for a stack over 1, and
  "Also worth" lists the value in chaos**: the deck's "1 Exalted Orb, in div" row
  belonged to its Divine Orb sample, and a stack of one is the unit price again.
  Governs `src/App.vue`.
- 2026-12-09 — **T9: the unflagged count also skips the copy's description line
  ("Can be used in a Map Device …"), and "N flagged mods" counts mod lines at their
  worst severity, with combinations named apart** (review pass): one line can match
  several rules, and a combination belongs to no line. Governs
  `src-tauri/src/danger.rs`, `src/App.vue`.
- 2026-12-09 — **T6: the price axis labels the verdict with the plate's own text, and
  its legend names all three ages (bright within 12 h, dim within 3 days, hollow
  older)** (review pass): the old label mixed units ("900–1.06 div") and the legend
  called 12-72 h marks hollow-or-filled ambiguously. Governs `src/App.vue`.
- 2026-12-09 — **T5: the 45% dim on prices a requery is replacing stays, as the one
  documented exception to the 4.5:1 text contrast floor** (review pass; it predates
  this plan). `PRODUCT.md` and `DESIGN.md` now say so. Governs `src/App.vue`,
  `PRODUCT.md`.

