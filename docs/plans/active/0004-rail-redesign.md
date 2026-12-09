---
status: active
created: 2026-12-09
updated: 2026-12-09
adrs: [4, 5, 6, 7]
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

- [ ] **T1** — Verdict and listing age in the gear result. In
  `src-tauri/src/trade/`, add a numeric age in hours to `Listing` and a verdict
  to `PriceResult`: leave out listings priced under 60% of the median, then
  report the low and high of the cheaper half of the rest, plus how many
  listings were left out and their lowest price. Tests first: ten listings with
  one stale outlier, all listings equal, one listing, two listings, none.
- [ ] **T2** — Rates and league on every result. Send the "1 D = N E, N C"
  rates and the league list with the gear, bulk, sheet, danger and regex
  payloads, so the status line has the same data on every tool. Reuses the
  rates code from plan 0003 T9. Tests first: each payload carries rates, and
  rates are absent (not zero) when poe.ninja has none.
- [ ] **T3** — Stack size on a currency check. Parse the `Stack Size: n/m` line
  into `ParsedItem` and send the stack count and the stack's total value with
  the bulk result. Tests first: a stack of 12, a stack of 1, no Stack Size line.
- [ ] **T4** — Window size. Change the layer-shell surface in
  `src-tauri/src/overlay.rs` from 470×640 to 528×640, still centred. Verify
  in-game that the surface draws whole (the plan 0003 T8 strip bug was a
  full-window draw problem, so check this one on its own before any markup
  changes).
- [ ] **T5** — Shared frame in `src/App.vue`: the corner-bracketed frame with
  the noise texture, the tool rail (Price, Sheet, Waystone, Regex) that replaces
  the separate panels' own headers, the header plate, coin marks with ex, div
  and c, squared checkboxes, and the status line with the league picker and the
  rates from T2. The four tools keep their current bodies inside the new frame
  until T6-T10 replace them. Update the token and component sections of
  `DESIGN.md` in the same task.
- [ ] **T6** — Price tab, gear: the verdict from T1 as the headline, with the
  left-out listings named under it; the price axis (the fetched listings on a
  log scale, filled marks listed within 12 h, hollow marks 72 h or older, the
  verdict range bracketed); the filters folded into one sentence with "Change"
  opening the lines in place as checkbox rows with a min field; the listing list
  in two columns under the filters. After "Search again", the old range stays
  struck through next to the new one. The header plate is tinted by rarity.
- [ ] **T7** — Price tab, currency: the unit price as the verdict and the stack
  total from T3 under it.
- [ ] **T8** — Sheet tab in the new frame: group and category tabs, the find
  field, the rows with coin marks, and the "poe.ninja down" state.
- [ ] **T9** — Waystone tab: the header plate tinted by danger level with the
  level written out, the flagged mods only with a count of the rest, and the
  Safe state.
- [ ] **T10** — Regex tab and the idle screen: a Copy button on each pattern
  row in place of the whole row as the button, and the idle screen with the
  hotkeys.
- [ ] **T11** — Docs and deck: update `README.md` screenshots and
  `PRODUCT.md`/`DESIGN.md` where the redesign changed them, and mark the deck's
  round 2 as built.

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
- 2026-12-09 — **T5: `src/App.vue` stays one file for this plan.** Splitting it
  into components is separate work.
