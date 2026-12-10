---
status: accepted
---

# 0008 — Crafting advice comes from an item engine crate and is measured against the player's own wish lists

**Implemented by:** [docs/plans/active/0005-craft-tool.md](../plans/active/0005-craft-tool.md)
**Hard to reverse:** H6 — the craft tool, later pricing work and `poe2-mcp` are built on the engine crate's item-state model; H1 — wish-list profiles are saved player data.
**Builds on:** [ADR-0004](0004-pricing-core-warm-client-event-contract.md) (the event contract the craft tool extends)

The overlay gains an **item engine**: a Rust crate in this repo, with no Tauri or overlay
dependency, that holds the mod table and the crafting rules and turns a copied item into an
item state, a base verdict and a list of legal crafting moves. What "viable" means is set by
the player: a **wish list** per gear slot, stored under a named profile, with the worn piece
kept as the bar to beat.

## Status

Accepted 2026-12-10 after three grilling sessions (target, inventory read, mod data) confirmed
by the operator. Research: [docs/research/CRAFTING-HELPER.md](../research/CRAFTING-HELPER.md).

## Context

- The advanced copy already gives prefix/suffix, affix name, tier, tags and roll ranges
  (`trade/parse.rs`), but not a mod's required item level or how many tiers exist. Those need
  mod data.
- GGG's game files carry no spawn weights. Community weights came from the Recombinator, which
  0.5 disabled, so new 1.0 mods have none at launch. Advice that depends on odds cannot be
  trusted yet; advice that depends on rules can.
- Existing advisors (craftgaz, Dads of Exile, Eh_PiC) take a divine budget, not the items the
  player owns, and none is a native Linux overlay.
- A base is only viable *for* something. Three target sources were weighed: a wish list the
  player sets, the character read from poe.ninja (an API poe.ninja says is not for third-party
  use, and it knows what is worn, not what is wanted), and trade prices (answers "what sells",
  not "what I need").
- A new app from scratch was weighed and rejected: the overlay's Wayland surface, hotkey,
  copy-and-parse path and pricing are what a craft tool needs and already work.

## Decision

- **An item engine crate in this repo.** It owns the mod table, the item state (matched mods,
  open prefixes and suffixes, crafted and desecrated slot use, blocking states), the crafting
  rules, the verdict and the move list. It takes its own plain input type, so the overlay and,
  later, `poe2-mcp` can both call it. The craft tool is a fifth tool on the Rail.
- **Mods are matched on item class + affix name + tier**, never on value ranges (legacy items
  keep old ranges). A mod the table does not know yields "unknown mod, data may be out of
  date"; the engine never guesses.
- **The engine reads only its own trimmed mod table.** A converter builds it from the
  downloaded source data; no game data is checked into the repo or shipped in the app.
- **Crafting rules are code with tests**, each citing the patch note it comes from.
- **The target is a wish list per slot type** (helmet, body, gloves, boots, belt, amulet, ring,
  main hand, off hand). Each entry is a mod family marked must-have or nice-to-have; a
  must-have carries a minimum tier. The worn piece for the slot is stored with the list.
- **Saved shape:** profiles keyed by name, one active; per profile, per slot: the entries and
  the worn piece. Keyed by name from the first version so a second character needs no
  migration.
- **Advice is rule-based, not odds-based.** The verdict is Craft / Maybe / Skip with reasons.
  Moves are ordered by control over the wish list: adds a missing must-have for certain, then
  narrows the outcome, then fully random; owned items first within each group.

## Consequences

- The verdict and moves work on launch day without spawn weights, and are testable against
  item fixtures.
- Ranking moves by odds and expected cost is deferred until 1.0 weights exist and their licence
  is settled; it would add to the engine, not replace this.
- The rules are the quality surface and drift with patches; a wrong or missing rule is a test
  to add, not a data refresh.
- "Is this blank base right for a planned craft?" is the same check on an empty item and is
  built later on the same engine.
- Pricing can later use the item state (open slots, tier ceiling) without a new decision.
