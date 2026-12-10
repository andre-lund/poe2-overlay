# Crafting helper: is it worth building?

_Research, 2026-12-10, the day before PoE2 1.0 (2026-12-11). Question: can the overlay
take a hovered item, say whether it is a viable crafting base, and recommend the next
crafting item to use from the currency the player owns, where "owns" is read from the
fixed-slot stash tabs in game because PoE2 has no stash API?_

> **Provenance.** Web-derived research and some local measurements. The full cited reports are
> [crafting-helper/game-side.md](crafting-helper/game-side.md) and
> [crafting-helper/inventory-side.md](crafting-helper/inventory-side.md); every claim below links
> to a source there. Statements marked _(inference)_ have no source behind them. The GGG policy
> quotes and the 1.0 patch-note quotes below were re-checked against saved copies of the pages.
> Mod tiers and item levels are **0.5.x data**: 1.0 client data was not mined yet.

## Verdict

**Worth building, in a narrower shape than the first idea.** Both halves are possible, but the
expensive part is not reading the stash. It is the crafting odds.

| Part | Doable? | Why |
|---|---|---|
| Read the hovered item | Yes, done today | The advanced copy already gives prefix/suffix, affix name, tier, tags and roll ranges (`trade/parse.rs`). |
| "Is this a viable base?" | Yes, deterministic | Item level, base, open prefix/suffix counts, top-tier-reachable checks and blocking states (corrupted, mirrored, fractured, sanctified) come from the item text plus mod-pool data. |
| "Which of my items can I use next?" | Yes, deterministic | The legal moves for an item state are rules: open slots, Greater/Perfect level floors, one crafted and one desecrated mod, Fracture needs 4 fracturable mods. |
| "Which move is best?" | Only approximately | GGG's game files do not hold spawn weights. The community weights came from the Recombinator, which 0.5 disabled, so new 1.0 mods have no weights at launch. |
| Know what currency I own | Yes, under the new rules | A screen read once per key press is allowed. Counts can be read reliably with template matching. |

## Knowing what the player owns

**No API.** The developer reference says "There are currently limited APIs that return PoE2 game
information" and marks Account Stashes "(PoE1 only)". The PoE2 character `inventory` field is
also PoE1 only, and new OAuth applications are not being accepted ("We are currently unable to
process new applications"). Nothing in the 1.0 notes changes this. This matches what
`poe2-mcp` found at 0.5.

**GGG tightened the tool policy on 2026-11-12** (developer-docs changelog: "Updated the Policy
wording around macros and overlays"). The current text, verified:

> Apps that use information sourced from the screen, the clipboard, or the game's logs must follow
> our overlay rules: You may only read this information as long as the user is aware of what you
> are doing with that data. Reading from the screen or clipboard may only be performed once per
> manual key press.

The macro rules still require "invoked manually", one set function, one action per invocation.
Exile-UI (Lailloken) removed its continuous screen scans the same day. Exiled Wealth dropped its
2-second auto-reader for one capture per key press.

What follows for us:

- **Allowed:** a "read tab" hotkey that takes **one** screenshot, while the user has the tab open,
  and reads the counts. This is the same model as Exiled Wealth, StashOfExile2 and Exile-UI.
- **Allowed:** the existing hover + key + one Ctrl+C, which already parses `Stack Size: n/m`.
- **Not allowed:** auto-hovering each slot and copying it (one press would trigger N inputs and N
  clipboard reads), polling to detect that the stash is open, or acting on the screen result.
  Memory reading is a ban.

**Capture is cheap on this machine.** On KWin 6.8.3, `org.kde.KWin.ScreenShot2.CaptureActiveWindow`
returned a 5120×1440 frame in 17–27 ms. There was no prompt, and since KWin 6.8 no `.desktop`
authorization is needed (commit `0ea31ae7`). It is a KDE-private D-Bus API, so check its `Version`
at startup. Alternatives cost more:
- The portal Screenshot asks once and writes a PNG to `~/Pictures`.
- Portal ScreenCast streams frames continuously, which fits "once per press" poorly.
- Spectacle takes about 600 ms.
- `xcap` may return a black frame for an XWayland game.

**Reading the counts: template matching, not OCR.**
- **Which slots hold something:** pick out the filled slots first with a colour test. On your own
  screenshots (`poe2-mcp/Screenshots/`), an empty slot shows a dimmed ghost icon and a filled slot
  has a dark-blue background.
- **The digits:** white with a dark outline, top-left of the slot, drawn over the icon art.
  Exiled Wealth reads them by NCC (normalised cross-correlation) matching against 12 glyph templates
  (0–9, `.`, `K`) on a bright, unsaturated "ink" mask, with a minimum score of 0.75. Large stacks
  are shortened ("39.2K").
- **Calibration:** scale to the client height (1440 here). Keep one slot map per tab and sub-page,
  and redo it after patches.
- **Where the reader stops:** a count that is uncertain or shortened with "K", and items in the 14
  general slots, are resolved with one hover-copy.

**Where crafting currency lives** is spread over several tabs: Currency, Essence, Ritual (omens),
Abyss (abyss omens, bones), Socketables (5 sub-pages), Breach (catalysts) and Expedition. Read only
the tabs a planned craft needs.

## The crafting side

**1.0 keeps the 0.3–0.5 system and adds to it** (patch notes, verified):
- A new Castle-treasury material that will "reforge your gear, replacing unwanted modifiers with
  random fractured modifiers which are then locked onto the item". Its name and exact behaviour
  are unknown until launch.
- "Fracturing Orbs can now only be used on a Rare item with at least 4 Fracturable Modifiers", and
  desecrated mods cannot be fractured.
- Fluxes "now transform a single random modifier".
- Celestial Alloy gives crit instead of attack speed.
- "The hard cap on item quality is now 50% (previously 40%)".
- Over 120 new bases, shields split into three item classes, many tier retunes, and caster weapon
  prefixes that "have not been finalised".

**Mod data:**
- Mod pools, tiers and item-level requirements come from RePoE-fork (JSON) and Path of Building
  PoE2 (`ModItem.lua`). After past patches they updated in about a day (RePoE) and in 3–7 days (PoB).
- Both carry only 0/1 spawn weights.
- Real weights exist only as community estimates on poe2db (CC BY-NC-SA, no API) and Craft of
  Exile (no stated licence).
- _(inference)_ Bundling poe2db's non-commercial share-alike data into a GPL-3.0 app is awkward.
  Fetching it at runtime or asking for permission avoids that.

**What the item text gives and lacks:**
- It gives tier, prefix/suffix, source (crafted, desecrated, fractured) and tags.
- It lacks the mod's required item level and the number of tiers. Those come from mod data.
- Match mods on item class + affix name + tier, never on value ranges. Legacy items keep old
  ranges: our buckler fixture's Adroit T2 rolls under today's range.

**Viability rules** (deterministic): item level reaches the top-tier gate of the target mod
families. In 0.5 data those gates run 78–82 and differ by family and item class, so compute them
from data rather than hard-coding 82. Other rules: open affixes, base tags and affix caps, quality,
sockets, and blocking states.

**"Viable" needs a target.** A base is only viable _for_ something. That target can be picked by
the user, taken from the character's build, or inferred from what similar items sell for on trade2.
That is a design decision, not a research gap.

## Existing tools and the gap

- **Craft of Exile (PoE2)** calculates and simulates crafts. Exiled Exchange 2 only links to it
  (`craftofexile.com/?game=poe2&eimport=<item>`).
- **craftgaz** comes closest. You paste an advanced copy and it "answers with the single best next
  step", with budget given as "Cash on hand" in divines.
- **Dads of Exile, Eh_PiC and exile-advisor** are similar next-step advisors: web, Python and
  Windows respectively.
- **No tool advises from the specific currency items you own**, and none runs as a native Linux
  overlay. Combining that with this overlay's trade pricing would be new.

## Recommended shape

1. **Craft tab, deterministic layer.** On hover:
   - a base verdict (item level vs top tiers, open prefixes/suffixes, blocking states);
   - the legal next moves, each tagged "owned" or "not owned";
   - an "Open in Craft of Exile" link.

   It is testable against fixtures and does not depend on weights.
2. **Inventory, hybrid.**
   - A "read tab" hotkey (one KWin capture, layout match, template-matched counts) builds the
     inventory, cached per league with a timestamp.
   - The existing hover-copy fixes uncertain counts and general slots.
   - Manual edits cover the rest.
3. **Ranking, later.** Weight-based odds and cost per attempt from poe.ninja, labelled "community
   estimate". Wait until 1.0 weights are re-collected, which is likely weeks after launch.

## Check in game after 1.0 launches

- [ ] Currency tab layout and the count font are unchanged; take reference screenshots per tab
      and sub-page.
- [ ] The advanced-copy format for the new reforge material, for fractured mods it creates, and for
      an unrevealed desecrated mod.
- [ ] Whether the Currency Exchange "Owned" filter shows quantities: one read could cover a whole
      inventory.
- [ ] Whether sanctified items can still be crafted.
- [ ] RePoE-fork / PoB publish 1.0 mod data (`mods.json` version).

## Side findings, outside the crafting question

- GGG: "It is against our Terms of Use (section 7i) to reverse-engineer endpoints outside of this
  documentation". The trade2 search API is not in that reference. The overlay's gear pricing uses
  it, as Exiled Exchange 2 and every other price checker do. This is not new, but the docs now say
  it plainly.
- poe.ninja: "The builds / profiles API, and every other non-economy endpoint (character, …) are
  internal … not available for third-party use." `poe2-mcp`'s `get_character` uses it.
