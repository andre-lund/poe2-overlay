# Design

The overlay borrows PoE2's item-tooltip vocabulary so it reads as part of the game,
not a desktop app (see PRODUCT.md). All tokens live as CSS custom properties on
`.overlay-root` in `src/App.vue`.

![The four tools of the Rail layout over a mock game scene](docs/theme-preview.png)
_(regenerate: `npm run build`, serve `dist/` with a stand-in for the Tauri bridge
(`window.__TAURI_INTERNALS__` answering commands with sample payloads in the real
shapes), screenshot each tool at 528×640 and join them side by side)_

## Layout

The **Rail** (plan 0004, design deck round 2): one 528×640 framed panel. A 58px tool
rail on the left switches between five tools (Price, Craft, Sheet, Waystone, Regex) and
holds Hide at the bottom. The active tool shows a header plate and a body that scrolls; a
status line at the bottom carries the league picker and the div and chaos rates on
every tool. A price check opens Price, a waystone opens Waystone, `Ctrl+Alt+E` opens
Craft, `Ctrl+Alt+F` opens Sheet; each tool keeps its last content while another is shown.

**Craft** (plan 0005 T7) lays the Waystone pattern over the wish list: the plate carries the
level (Craft, Maybe, Skip) at the verdict's size, the slot and profile, and on Skip the
price line; the body lists the reasons with a level tag each, then the slot's wish list
(two lines a mod: label, Must/Nice toggle, minimum tier and remove; then the tier on the
item, the best it reaches and the worn tier), the add-a-mod search, the worn pieces, the
moves by group, and the profile and mod data controls last. The read-tab key (`Ctrl+Alt+R`)
also opens Craft, its capture's outcome as a note at the top of the body.

## Theme

Dark, warm, near-black with bronze/gold chrome. The panel sits over a bright game
scene, so backgrounds are solid (a translucent panel washed out — T3/ADR-0003) and
text contrast is kept ≥ 4.5:1.

## Color palette

| Token | Value | Role |
|---|---|---|
| `--bg` | `#0c0a07` | panel body, under a faint noise texture |
| `--bg2` | `#120e08` | inset strips (the Currency sheet's rates) |
| `--raised` | `#1b150b` | inputs, selects, checkboxes, kbd chips |
| `--edge` | `#5d4f2e` | primary bronze border, rail selection |
| `--edge-dim` | `#3d331e` | quiet borders (inputs, chips, rail and status edges) |
| `--edge-hi` | `#9a8350` | hover/focus border, corner brackets, ticked checkbox |
| `--ink` | `#dcd2ba` | body text |
| `--ink-dim` | `#a39676` | secondary text, labels, unticked lines |
| `--gold` | `#c8aa6d` | section titles, unit letters, regex text |
| `--gold-hi` | `#ecd9a4` | item name, prices, button text |
| `--ink-hi` | `#f6ebca` | the verdict, hovered button text |
| `--chrome` | `#0a0805` | rail and status line, a step darker than the body |
| `--bronze` | `#3a2f1a → #241c0f` | button and selected-chip gradient |
| `--mod` | `#a8a8f8` | mod lines (the game's magic-mod blue, lightened) |

Rarity on the header plate (tint + name colour): rare `#3d3711` / `#ffff77`, unique
`#43240f` / `#e08040`, magic `#1f2350` / `#9a9aff`; normal and currency keep the
neutral plate. Danger level tints a waystone's plate the same way.

Severity (waystone danger, always written out; colour only repeats it): safe
`#8fe3a0`, caution `#e8c98a`, dangerous `#ff9d5c`, deadly `#ff7a7a`. Error text
`#ff9a8a`. The Craft levels reuse three of them: Craft safe, Maybe caution, Skip
dangerous.

## Typography

- `--serif`: `Fontin, "Palatino Linotype", Palatino, Georgia, serif` — body, 15px/1.4,
  tabular lining numbers; the verdict is 30px bold.
- `--sc`: `"Fontin SmallCaps", Fontin, …` — item name (20px), rail labels, section
  titles, tabs, buttons, severity tags, unit letters. Fontin is the game's own typeface; it is **not
  redistributable**, so `packaging/install.sh` fetches it from exljbris into
  `~/.local/share/fonts/fontin/` and the stack degrades to system serifs without it.
- JetBrains Mono only for regex patterns.
- Weights: Fontin ships 400/700 only — never use 500/600.

## Components

- **Frame**: 1px `--edge` border + `box-shadow: 0 0 0 1px #000` outer line + faint
  gilt inset, with 14px gilt corner brackets drawn 3px inside. Squared corners (PoE UI
  has no rounding; no pills).
- **Tool rail**: icon over a small-caps label; the active tool gets a bronze-framed
  gradient tile.
- **Header plate**: a full-width band carrying the centred item name (rare/unique:
  name over base type, split from the backend's `"Name (Base Type)"`), tinted by
  rarity or danger level, closed by a gilt rule with a diamond. The verdict sits in
  the plate, so the answer is the first thing read.
- **Price marks**: a number, a small coin (gold ex, silver div, olive c) and the unit
  players write. The backend keeps its `E`/`D`/`C` display letters; the frontend draws
  the coin and unit, and leaves other currencies as text.
- **Verdict**: the range of the cheapest listings that are not stale (30px bold),
  the listing count, and a caution-coloured line naming what was left out as stale.
  After "Search again" the previous range stays beside it, struck through.
- **Price axis**: an SVG of the fetched listings on a log scale, the verdict range
  bracketed and labelled with the plate's own text. Bright marks were listed within
  12 h, dim ones within 3 days; older marks are hollow and caution-ringed, so a stale
  listing reads by shape as well as colour.
- **Filter sentence**: the active filters folded into one line ("Matching 5 of 11
  lines: …", mods in `--mod`), with Change/Done opening the item lines in place:
  squared custom checkboxes, a kind label on identity lines, one bound field per
  range line (min, or max for a reduced mod).
- **Listings**: two columns, five rows; stale listings in caution with "stale".
- **Buttons**: bronze-framed dark gradient (`#3a2f1a → #241c0f`), small-caps gold
  text; the quiet variant (Change, Copy) is border-only.
- **Status line**: league select, `1 div = … ex`, `1 chaos = … ex`; the rates' age
  shows only once it passes the 15-minute refresh (poe.ninja stopped answering).
- **Severity tags**: the level written in small caps in its colour, with a matching
  border, on a dark plate (the map-mod idiom).

## Motion

State-only: a 1.2s opacity pulse on loading text, 150ms border/color transitions on
buttons, and a dimmed (45%) verdict, axis and listings while a requery runs. The dim
is the one place text drops under 4.5:1, on purpose: those prices are about to be
replaced (PRODUCT.md). The pulse and the transitions are off under
`prefers-reduced-motion`. Nothing
decorative — WebKitGTK repaint cost is a real constraint (ADR-0003).
