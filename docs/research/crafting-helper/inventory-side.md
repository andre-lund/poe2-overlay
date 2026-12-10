> **Provenance.** Agent-written research report, 2026-12-10, from web sources (GGG developer docs, patch notes, forum, poe2db, RePoE, PoB, GitHub projects) and local reads/measurements. Web-derived and unverified unless a quote is marked otherwise; every claim carries its source. Summarised in [../CRAFTING-HELPER.md](../CRAFTING-HELPER.md).

# Knowing a PoE2 player's crafting currency: feasibility and policy

_Research date 2026-12-10, the day before PoE2 1.0 (2026-12-11). Anything marked
"pre-1.0" was observed on Early Access 0.5.x. **[P]** = primary source (GGG, project source or
README, KDE/freedesktop source, a local measurement). **[S]** = secondary source.
**Inference** = my own reasoning, with no source behind it._

## TL;DR

- **No official way exists to read a PoE2 stash.** The developer docs, fetched today, mark Account
  Stashes, Public Stashes and Guild Stashes as "(PoE1 only)" and say "There are currently limited
  APIs that return PoE2 game information." PoE2 characters are readable, but the `inventory`
  field is "PoE1 only". GGG is also "currently unable to process new applications". I found no
  announcement that 1.0 changes any of this.
- **GGG tightened its tool policy on 12 Nov 2026.** It added "overlay rules": "Reading from the
  screen or clipboard may only be performed once per manual key press." Tool authors took
  features out within days: Lailloken/Exile-UI on 2026-11-12 and Exiled Wealth on 2026-11-14.
- **Reading the tab from a screenshot:** one screenshot per manual key press, while the user knows
  what is read, fits the current wording. A tab that is read continuously or "passively" does not.
- **Auto-hovering every slot and sending Ctrl+C:** this breaks three written rules: "one set
  function", "one action that interacts with the game", and one read per key press.
- **Capture on this machine (KWin 6.8.3):** `org.kde.KWin.ScreenShot2.CaptureActiveWindow`
  returned raw pixels in **~17 ms** for a 5120×1440 window, with no prompt and no `.desktop`
  authorization. KWin dropped the `X-KDE-DBUS-Restricted-Interfaces` check in 6.8.0. Spectacle's
  CLI took ~0.6 s.
- **Reading the digits:** use template matching, not OCR. This is what the working PoE2 stash
  readers chose. Exiled Wealth uses normalised cross-correlation (NCC) on 12 glyphs at a
  1440-px-high reference frame.
- **Recommendation:** read one fixed tab per key press, plus a hover-and-copy press to fix single
  stacks, plus manual edits. Ranking and reasons are in section 7.

---

## 1. GGG API, poe.ninja and other sites

### What the developer docs say today [P]

Source: https://www.pathofexile.com/developer/docs/reference, fetched 2026-12-10.

- Banner: **"NOTE: There are currently limited APIs that return PoE2 game information."**
- Navigation labels: "Account Leagues (PoE1 only)", "Account Stashes (PoE1 only)", "League
  Accounts (PoE1 only)", "Guild Stashes (PoE1 only)", "Public Stashes (PoE1 only)", "Build Planner
  (PoE2 only)".
- **Account Stashes** (`GET /stash[/<realm>]/<league>`, scope `account:stashes`): "realm can
  either be xbox or sony. If omitted then the PoE1 PC realm is assumed". `poe2` is not a valid
  realm here.
- **Account Characters** (`GET /character[/<realm>]`) does accept "xbox, sony, or poe2". But the
  `Character` type marks `inventory` as **"PoE1 only"**, and also `rucksack` and `guardian`. For
  PoE2 it returns `equipment`, `skills` ("PoE2 only") and `jewels`, so **currency in a PoE2 bag is
  not exposed either**.
- **Currency Exchange** (`GET https://web.poecdn.com/api/currency-exchange[/<realm>]`, realm may
  be `poe2`) is market history only: "purely historical and ... there isn't any way to get data
  from the current hour". It holds no player holdings.
- Authorization page (https://www.pathofexile.com/developer/docs/authorization):
  - `account:stashes` is "for viewing the account's stashes and items".
  - Public (desktop) clients "Must only use the Authorization Code (with PKCE) grant", "Cannot
    use any service:* scopes", and display an unverifiable-authenticity warning.
- Overview (https://www.pathofexile.com/developer/docs):
  - **"We are currently unable to process new applications."**
  - "We can only support resources defined in our API Reference or listed in our Data Exports ...
    It is against our Terms of Use (section 7i) to reverse-engineer endpoints outside of this
    documentation."
- Changelog (https://www.pathofexile.com/developer/docs/changelog). The newest entry is "3.30.0:
  Covens of Umbra, Updated 12/11/2026". It contains "Updated the Policy wording around macros and
  overlays", plus "The PoE2 Account Leagues endpoint is now correctly documented as enabled". The
  navigation still says "(PoE1 only)" there. **It contains no PoE2 stash entry.**

### 1.0

- The 1.0.0 notes were posted 2026-12-08. Stacey_GGG's forum stub [P] at
  https://www.pathofexile.com/forum/view-thread/4023062 points to
  https://pathofexile2.com/community/post/683. That page is a JS app, and I could not render it.
- Three third-party mirrors of the notes [S] mention no API change and no stash-tab layout change.
  Their only stash items are bug fixes: Petition Splinters in the Ritual tab's remove-only slot,
  and the Guild Abyss tab rejecting left-click removal.
  - https://vaal.tools/patch-notes/1.0.0/
  - https://www.poe2way.com/patch-notes/1.0.0
  - https://exilesbase.com/poe2/patch-notes/1.0.0
  - https://github.com/jackietieu/path-of-exile-2-1.0-patch-notes-en
- Forum thread "Stash tabs for POE2 and the API" [P, user posts]: "2026 here, still no Stash API"
  (2026-06-09). It has no staff reply.
  https://www.pathofexile.com/forum/view-thread/3657474
- **Conclusion:** no official PoE2 stash or inventory access as of 2026-12-10, and no announcement
  for 1.0. Even if an endpoint shipped, new OAuth applications are closed.

### poe.ninja and other sites

- **poe.ninja** [P] (https://poe.ninja/docs/api):
  - The supported public surface is economy pricing only.
  - "The builds / profiles API, and every other non-economy endpoint (character, Path of
    Building, authentication), are internal. They are undocumented, unsupported, and **not
    available for third-party use**."
  - There is no stash data.
  - _Side note: the user's own `~/Code/poe2-mcp` `get_character` calls
    `poe.ninja/poe2/api/profile/characters/...`, according to its README. That is this internal
    API._
- **trade2 site.** The PoE2 Currency Stash Tab "can be listed as public, allowing them to be
  listed on the trade site" (poe2db shop text [S], https://poe2db.tw/us/Currency_Stash_Tab).
  Tools that "sync your stash" actually scrape the player's own public listings. Examples are
  micahriggan/poe2stash ("Fetches items from the trade website" [P]) and 0xTosz/stashler
  (account name + POESESSID [P]). This only covers items listed for sale, and it uses the
  undocumented `/api/trade2`, which the docs place outside "Available Resources".
- **Exiled Wealth** (exiledwealth.com) [P]: "GGG has no stash API for PoE2, so the scanner reads
  your special stash tabs ... off the screen".
  https://github.com/jcossin03/exiledwealth-scanner

---

## 2. Policy

### Current API Policy text [P]

Source: https://www.pathofexile.com/developer/docs, fetched 2026-12-10. Quoted verbatim:

> **Executable apps that run independently from the game.** While not encouraged, these are
> permitted. They must use a public OAuth client if interacting with our APIs.
>
> Automation of key-strokes (or other inputs) that affect the game in any way **must** follow our
> macro rules:
> - Macros must be invoked manually by the user (automated invocations such as but not limited
>   to: timers, reacting to file changes, or from reading the screen are not allowed).
> - Each macro invocation must have one set function (it cannot cycle between actions).
> - The resulting function may only perform one action that interacts with the game (sending a
>   single chat message or command counts as one action).
>
> Apps that use information sourced from the screen, the clipboard, or the game's logs **must**
> follow our overlay rules:
> - You may only read this information as long as the user is aware of what you are doing with
>   that data.
> - Reading from the screen or clipboard may only be performed once per manual key press.
>
> Introducing features against these guidelines or our Terms of Use can result in account
> termination for you **as well as** your users.
>
> **Executable apps that interact with the game or game files.** This behaviour is strictly
> against our Terms of Use (sections 7b, 7c, 7i). Creation or use of these type of applications
> will result in immediate account termination.

### What changed in November 2026

- The Wayback snapshot of 2026-11-04 [P] had **no overlay rules**. It only had "Reading the game's
  log files is okay as long as the user is aware of what you are doing with that data."
  http://web.archive.org/web/20261104223625/https://www.pathofexile.com/developer/docs
- The screen and clipboard clause came with the changelog entry dated 12/11/2026.
- Tools reacted within days [P]:
  - **Exile-UI** (formerly Lailloken UI) v1.65.3, 2026-11-12: "GGG has updated their tool
    policies with regards to screen reading ... this release (temporarily) removes/disables
    affected (sub-)features: betrayal-info: **continuous scan while holding omni-key**;
    clone-frames: auto-hide feature; vaal street & sanctum/sekhema planner: automatic
    (re)positioning of the overlay ... OLDER RELEASES ARE NOW TECHNICALLY 'USE AT YOUR OWN
    RISK'". https://github.com/Lailloken/Exile-UI/releases/tag/v1.65.3
  - Exile-UI Screen-checks wiki, 2026-11-16: automatic overlay toggling is struck through
    "(removed after GGG updated their tool policies)".
    https://github.com/Lailloken/Exile-UI/wiki/Screen-checks
  - **Exiled Wealth scanner** PR #10, 2026-11-14: "GGG's developer docs ... now say: 'Reading from
    the screen or clipboard may only be performed once per manual key press.' AutoReader read the
    screen every 2 s with no key press behind it", so it went to one read per key press.
    https://github.com/jcossin03/exiledwealth-scanner/pull/10

### Terms of Use [P]

Source: https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy, Restrictions list:

- 7b: "Modify or adapt (including through third parties and third-party tools) the game client or
  its data"
- 7c: "Utilise any automated software or 'bots' in relation to your access or use of the Website,
  Materials or Services"
- 7i: "Reverse engineer, de-compile or disassemble ... or seek to establish the technical
  processes ..."

**Game memory reading** counts as "interact[ing] with the game", which means "immediate account
termination". That rules out GameHelper-style plugins such as zx0CF1/StashValue.

### GGG staff stance [P]

- ThomasK_GGG, 2024-03-12, in a thread about Lailloken's screen-reading tool: "In general, we do
  not encourage the creation or use of third-party tools ... we're unable to guarantee if a tool
  is allowed or would remain allowed in the future."
  https://www.pathofexile.com/forum/view-thread/3495649
- CoryA_GGG, 2024-12-15, gave the same wording about Overwolf PoE Overlay II.
  https://pathofexile.com/forum/view-thread/3637217
- Exile-UI's FAQ [P]: "to my knowledge, GGG has never approved any (local) 3rd-party tool ... I
  strictly follow GGG's guidelines ... (weak) anecdotal evidence: I have not been banned".

### Answers

- **Screenshot of the stash tab, no input automation, one capture per manual key press, user
  informed.** This fits the wording. Exiled Wealth 0.5.0+, StashOfExile2 ("reads your screen or
  clipboard once per key press, and never by itself" [P]) and Exile-UI work this way. GGG will not
  confirm any tool, so there is no positive guarantee.
- **Not allowed** _(inference from the wording)_:
  - Polling the screen to detect "stash open" and reading then. turlockmike/poe2-stash-tracker
    calls itself "passive" and reads when "you open a tab". It predates the rule and is now
    non-compliant.
  - Reading continuously while a key is held. Exile-UI removed exactly this.
  - Firing any game input from a screen result. The rule text names "from reading the screen" as
    a banned macro trigger.
- **Auto-hovering each slot and sending Ctrl+C to read `Stack Size:`.** This is a violation
  _(inference, strong)_. One press would:
  - perform N mouse moves and N key sends that affect the game, against "one set function" and
    "one action that interacts with the game";
  - read the clipboard N times, against "once per manual key press";
  - fit 7c "automated software". The project that does this, tugayilik/poe2-stash-pricing, says in
    its README [P]: "the app moves the mouse and sends Ctrl+C automatically ... automated input is
    a grey area under GGG's rules. Use at your own risk."
- **Allowed variant:** the user hovers a stack and presses the key, the overlay sends one Ctrl+C
  and reads the clipboard once. This is the overlay's existing price-check pattern. Exile-UI's
  Enchant-Finder does the same for material counts: "hover over in-game stacks and press the
  omni-key to load amounts" [P] (https://github.com/Lailloken/Exile-UI/wiki/Enchant-Finder).
- Inference: use separate keys for "read tab (screen)" and "copy stack (clipboard)". It is unclear
  whether one press may read both the screen and the clipboard.
- Log tailing (Client.txt) only needs user awareness. The once-per-press clause names only screen
  and clipboard (inference from the wording).

---

## 3. PoE2's fixed-slot tabs

### Which tabs exist

The poe2db stash type list [S] (https://poe2db.tw/us/Stash) has `CurrencyStash`, `EssenceStash`,
`FragmentStash`, `DeliriumStash`, `MapStash`, `UniqueStash`, `FlaskStash`, `GemStash`,
`QuadStash`, `PremiumStash`, and Merchant's Tab. It marks these "PoE2 only": `SocketableStash`,
`ExpeditionStash`, `RitualStash`, `BreachStash`, `AbyssStash`, `RelicStash`. Divination, Delve,
Blight and Ultimatum are PoE1 only.

What each relevant tab holds:

| Tab | Holds | Source |
|---|---|---|
| Currency | Orbs, shards, etc.; "can hold 5000 of many currency types"; 14 general slots + 1 item slot | Shop text: poe2db [S]. General/item slots: search snippet [S], matches the user's screenshot |
| Ritual | Omens and Audience with the King | Natalia_GGG, 2025-05-15 [P], https://www.pathofexile.com/forum/view-thread/3781218 |
| Socketables | Runes, Talismans and Soul Cores; runes can be upgraded from within the tab | Same GGG post [P] |
| Abyss | Abyss omens (they belong to the Abyss affinity, not Ritual) | Forum test, user post, 0.4.0c [P], https://www.pathofexile.com/forum/view-thread/3838732 |
| Essence, Fragments, Breach (catalysts), Expedition, Delirium | Their league or mechanic items | Tab coverage of turlockmike/poe2-stash-tracker [P] and tugayilik/poe2-stash-pricing [P] |

- **Crafting currency is spread over several tabs:** Currency, Essence, Ritual + Abyss (omens),
  Socketables, Breach (catalysts) and Expedition. Some of it can also sit in general slots,
  ordinary tabs, more than one Currency tab, or the bag (inference).
- **They are paid.** Currency Stash Tab: 75 points, often 60 on sale (poe2db shop history [S]).
  Ritual and Socketables are "sold in the MTX store" (poe-vault [S]).

### Layout and how the count is drawn

Observed in the user's own pre-1.0 (June 2026) screenshots in `~/Code/poe2-mcp/Screenshots/`, all
866×900 crops [P, local]:

- Every item type has a **fixed slot**. **An empty slot shows a dimmed or greyed "ghost" of its
  item**; a filled slot has a dark-blue background and the full-colour icon.
- **The stack count is drawn as white digits with a dark outline, top-left of the slot, over the
  icon art.** A count of `1` is drawn too.
- Currency and Essence tiers (II, III) are white Roman numerals at the bottom-right.
- **Socketables has five sub-tab buttons across the top.** The Currency tab has a 7×2 block of
  general slots and one large item slot.
- Exiled Wealth's matcher relies on the same facts [P]: "Empty fixed slots show their item dimmed,
  so they count too", "slots are ~70px at 1440p". Its count reader describes the digits as "white
  digits with a dark outline in its top-left corner".

### Overflow pages and large numbers

- **Sub-pages:**
  - Socketables: 5 pages. Exiled Wealth layouts `Socketable/0..4`; turlockmike: "all five
    Socketables pages".
  - Fragments: "Tablets and Trials sub-tabs" (tugayilik [P]).
  - Breach: "Catalysts page" (turlockmike [P]).
  - Currency: I saw no sub-tab buttons.
- **Stack caps:** 5000 per slot for Currency, Essence, Ritual omens and Breach catalysts (poe2db
  shop text [S]; wiki and search snippets [S]). The overlay's own test fixture parses
  `Stack Size: 1,234/5,000` (`src-tauri/src/trade/mod.rs:1085` [P, local]).
- **Display format:**
  - Exiled Wealth's count reader [P]: "Big stacks are shortened ('39.2K')". Its templates include
    `.` and `K`, and `Value("39.2K") = 39200`.
  - Its golden test data has a count of **1907 read in full** on a Currency tab and **39200
    ("39.2K")** on an Expedition tab.
  - _Inference:_ counts are drawn in full up to at least 4 digits and abbreviated somewhere at or
    above 10,000. An abbreviated count loses precision (±50).

### Did 1.0 change these tabs?

No layout change appears in the 1.0 notes mirrors [S], apart from the Ritual and Abyss bug fixes
above. New 1.0 currencies or league items could still add slots _(inference)_. Exile-UI warns that
"game updates sometimes include changes in interfaces or textures, which makes calibration data
outdated" [P].

### Existing projects that read PoE2 stash tabs from the screen

GitHub search, 2026-12-10.

| Project | Trigger | How it reads | Notes [P] |
|---|---|---|---|
| **jcossin03/exiledwealth-scanner** (C#, Win, AGPL) | One read key, one `CopyFromScreen` per press (since 0.5.0) | Normalises the frame to **1440 px high** (stash "anchored left"). Identifies the tab by masked NCC of slot icons against layouts "from the game data". Counts by **greedy NCC template match of 12 glyphs (0-9 . K), 22 px band, ±8 px row search, min score 0.75**. "Ink" = bright and unsaturated pixels (max−min<50, min>120). Tab name read by Windows OCR | General ("open") slots not read: "naming their item is v2". Reads game config UI/DISPLAY/LANGUAGE/GAMEPAD sections because those "change how the stash renders (UI text size, language, controller UI, display mode)" |
| **turlockmike/poe2-stash-tracker** (Python/OpenCV + Electron) | **Passive** (non-compliant now, see §2) | Finds cell frames by template-matching frame *rings* with the interior masked. Layout fingerprint = set of cell offsets. "Stack counts are the bright, left-aligned glyphs in each cell's corner, matched against digit templates". Slot names by matching poe.ninja icons | "**2560×1440 at default UI scale**. Other resolutions need their layouts learned". Names unknown slots from a user Ctrl+C |
| **tugayilik/poe2-stash-pricing** (C#, Win) | One key, then **auto-hovers + Ctrl+C every item** (ToS grey area by its own admission) | Finds the stash at any resolution (tested 1280×720 to 3840×2160). Ships slot maps for Currency, Fragments, Expedition, Breach, Abyss, Essence, Delirium, Ritual and 5 Runes tabs, built from one screenshot per tab | "A few items (Simulacrum, Triskelion...) copy without a stack size", so it reads the icon number with digits "learned from your other stacks". About 5 s per full Currency tab |
| **sikorii/exile-ledger** (C#) | Screenshots | Tesseract, plus optional OpenAI "AI-assisted layout/count reading" | Has a manual correction UI |
| **attip/poe2-valuator** | Screenshot a tab | Not documented | "Counts aren't perfect yet" |
| **StashOfExile/StashOfExile2** (Python, Win + **Linux**) | One read per key press | Tesseract | On KDE Wayland its one picture per press is **`spectacle -b -n -f -o <tmp>`**, cropped, file deleted (`soe2/screenread.py`). Warns that capture through XWayland "may come out black" |
| Exile-UI **Stash-Ninja** | Omni-key | Overlays poe.ninja prices on the fixed grid; does **not** read counts. Bookmark counts are typed by hand (SPACE / ALT) | PoE1 needs "at least one stash-folder" or the grid misaligns. Tabs inside folders need an offset |

Lessons from these projects:

- **Template matching beats OCR** for the counts.
- Layouts are per tab and per sub-page, best taken from game data or one reference screenshot.
- Normalise by client height.
- UI text size, language, controller UI and stash folders shift rendering.
- General slots need a Ctrl+C or manual naming.
- Abbreviated counts (K) lose precision.
- Patches invalidate calibration.

---

## 4. Ways to get counts without screen reading

1. **Ctrl+C on a hovered stack.** The copy contains `Stack Size: N/M`; the overlay already parses
   this, including thousands separators [P, local]. Exact, and compliant at one press = one copy.
   Limits: one stack per press, and some items copy without a stack size (tugayilik README [P]).
   Best used to correct or fill single slots.
2. **Currency Exchange UI.** It has an "Owned" filter that "shows all Currency Market-tradable
   items you own" (Mobalytics [S]). Whether it **shows quantities**, and whether those include
   stash and bag, is **unverified**. A 3.25-era PoE1 forum request asked for "a toggle to show only
   the items & their quantities we own" [P, user]
   (https://www.pathofexile.com/forum/view-thread/3538501). **Check in game.** If it does show
   quantities, it is a second screen-read target with a dense, uniform grid (inference).
3. **Chat commands.** I found no command that lists currency. `/played`, `/age`, `/remaining` and
   `/help` are documented by game8 [S]. Treat "no currency command" as unverified and run `/help`
   in game.
4. **Client.txt.** Exile-UI reads it for "current character level, area & transitions, NPC
   dialogues" [P]. I know of no line that records stash or bag counts _(inference)_. It cannot
   supply holdings.
5. **Your own public listings via trade2.** Only items listed for sale, through an undocumented
   endpoint, with POESESSID. Not a holdings source.
6. **Manual entry.** Always correct, works on any patch. The user's poe2-mcp already keeps a
   manual `data/stash.json` snapshot fed from screenshots (README [P, local]).
7. **Memory reading or packet sniffing.** Banned outright ("immediate account termination").

---

## 5. Capturing the game image on KDE Plasma 6 Wayland from Rust

Local stack: kwin 6.8.3, xdg-desktop-portal 1.22.1, xdg-desktop-portal-kde 6.8.3, spectacle
6.8.3, pipewire 1.6.12 (`pacman -Q`). Portal versions reported over D-Bus: Screenshot `version`
= **2**, ScreenCast = **6**. KWin `ScreenShot2.Version` = **5**.

| Option | Permission / UX cost | Latency | Notes |
|---|---|---|---|
| **KWin `org.kde.KWin.ScreenShot2.CaptureActiveWindow`** (D-Bus, pixels written raw to a pipe fd) | **None on KWin ≥ 6.8.0.** Commit `0ea31ae7` (2026-06-18, in v6.7.90+ / 6.8.x): "Drop X-KDE-DBUS-Restricted-Interfaces ... The desktop files can be modified or overriden by the user, which makes the ... checks pointless". On ≤ 6.7 the caller needed an installed `.desktop` whose `Exec` resolves to the caller's `/proc/<pid>/exe`, with `X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2` (`src/utils/serviceutils.h` @ v6.7.0), else error `org.kde.KWin.ScreenShot2.Error.NoAuthorized` | **Measured here: 17–27 ms** for a 5120×1440 active window (29.5 MB raw, QImage format 18, RGBA8888 premultiplied). `CaptureActiveScreen` 16–17 ms (format 16, RGBX8888). Pixels were discarded, not stored | Captures exactly the game window when the game has focus, which it does: the overlay is layer-shell and the key is global. Options: `native-resolution`, `include-decoration` (default false), `include-cursor`. Since 6.6, KWin hides the caller's own windows in area/screen captures (`5c5de388`). It is a KDE-private API with a version property, so check `Version` at startup. **Recommended.** |
| `CaptureWindow(handle)` | Same | Same | Needs KWin's internal window UUID, which a KWin script can supply. Only useful if the game is not focused |
| **Portal Screenshot**, `interactive=false` (ashpd `Screenshot::request().interactive(false)`) | Frontend (xdg-desktop-portal 1.22.1 `src/screenshot.c`): the first call shows an access dialog, "Allow %s to Take Screenshots? ... wants to take screenshots at any time", and stores YES/NO in the permission store. Later calls are silent. For an unsandboxed app **without a resolvable app ID**, the grant applies to "all unsandboxed apps for which an app ID can't be determined" | Not measured. Inference: hundreds of ms, because the KDE backend PNG-encodes the whole capture | KDE backend 6.8.3 (`src/screenshot.cpp`): non-interactive captures via KWin ScreenShot2 and **saves a PNG to `~/Pictures/Screenshot_<timestamp>.png`**, which the app must delete. KDE implements interface v2, so the v3 `target` option (e.g. 8 = active window) is not available here |
| **Portal ScreenCast + PipeWire** (ashpd `PersistMode::ExplicitlyRevoked` + `restore_token`, consumed with `pipewire` 0.10) | KDE backend 6.8.3 (`src/screencast.cpp`) honours `persist_mode` and returns KDE `restore_data`. A valid token restores **without a dialog**. Monitors match by output unique ID; windows by app ID + title (Levenshtein). Persistence bugs are fixed: 485697 (6.1.0), 480235 (6.1.1), 517454 (6.6.6). 492251 was closed DOWNSTREAM | Not measured. Inference: opening a session per press costs noticeably more than one KWin call; a kept-open stream gives frames at no extra cost | A kept-open stream delivers frames continuously, so the app sees the screen all the time even if it only uses a frame per press. That reads worse against "once per manual key press" (inference). Also shows a screen-sharing indicator |
| **Spectacle CLI** (`spectacle -b -n -a -o file`) | None (spectacle's `.desktop` carries the restricted-interface line anyway) | **Measured here: 564–669 ms** per capture (PNG 9.2 MB at 5120×1440; file deleted) | Simple. StashOfExile2 uses it on KDE |
| **X11 `GetImage` of the XWayland game window** (xcap `Window::capture_image` is `xorg_capture` via xcb) | None | Not measured | Inference (untested): a Proton/DXVK Vulkan game on XWayland may present outside the X pixmap, so the result can be black or stale. StashOfExile2 warns "may come out black". Test before relying on it |
| xcap `Monitor::capture_image` on Wayland | Inherits the portal costs above | — | xcap 0.9.11 tries GNOME Shell D-Bus, then the **portal Screenshot** (deletes the PNG afterwards), then wlroots screencopy. KWin has no wlr-screencopy, so on KDE it is the portal path |

Rust crates [P, crates.io 2026-12-10]:

- `zbus` 6.6.0, for direct KWin D-Bus with an fd argument.
- `ashpd` 0.14.3: Screenshot, ScreenCast with `PersistMode` and `restore_token`.
- `pipewire` 0.10.1.
- `xcap` 0.9.11.
- `libwayshot` 0.10.0 (wlroots only).

Scale note _(inference)_: with an output scale other than 1.0 and XWayland apps "scaled by the
system", the captured window size can differ from the game's render size. Pass
`native-resolution=true` and use the returned `scale`. The local capture reported `scale` 1.0.

---

## 6. Reading the counts

- **Template matching (recommended).** The font is fixed, the glyph set is small (`0-9 . K`), and
  the positions are known.
  - Normalised cross-correlation on an "ink" mask (bright, low-saturation pixels) ignores the icon
    art behind the digits. A small vertical search absorbs ±px slot jitter. This is Exiled
    Wealth's design [P].
  - It is deterministic and costs microseconds per slot.
  - Accuracy depends on templates cut **at the same scale**: re-cut per UI text size and
    resolution class, or resample the frame to a reference height first.
  - Add a minimum-score threshold and an "uncertain" state the user confirms with a hover-copy.
- **Tesseract** [P] (https://tesseract-ocr.github.io/tessdoc/ImproveQuality.html):
  - Wants "a DPI of at least 300", "dark text on light background" in 4.x, and is hurt by missing
    or huge borders.
  - Use PSM 7 or 8 and `tessedit_char_whitelist` for digits.
  - About 20 px white-on-art digits need upscale + invert + binarise + crop per slot.
    Workable but slower and less predictable (inference). sikorii/exile-ledger needed an optional
    LLM fallback for counts.
- **`ocrs`** 0.14.0 [P] (https://github.com/robertknight/ocrs): "currently in an early preview.
  Expect more errors than commercial OCR engines", Latin-only, ML models. It handles screenshots
  with less preprocessing. Overkill for known-position digits (inference); possibly useful for tab
  names.
- **Slot occupancy test.** A filled slot is a dark-blue cell with a saturated icon; an empty slot
  is a desaturated ghost (user screenshots [P, local]). A cheap colour test skips empty slots.
- **Calibrating positions per resolution:**
  1. Scale by client height. Exiled Wealth normalises to 1440 px because the stash panel is
     anchored left and scales with height [P].
     _Inference for this user:_ the monitor is 5120×1440, the same height as Exiled Wealth's
     reference, and a 32:9 width does not move a left-anchored panel.
  2. Get the slot maps from game data, as Exiled Wealth does via its backend, or from **one
     reference screenshot per tab and sub-page**, as tugayilik's `make-layouts.ps1` does.
  3. Refine with a small offset search, matching slot icons or cell-frame rings at runtime
     (Exiled Wealth `TabMatcher` ±2 px coarse to fine; turlockmike frame rings).
  4. Handle stash folders (grid offset) and UI text size, language and controller UI (Exiled
     Wealth reads these from `production_Config.ini`). Under Proton that file sits in the Wine
     prefix's `Documents/My Games/Path of Exile 2/` (inference).
  5. Re-verify after each patch.

---

## 7. Verdict: most robust, ToS-safe way to know the player's crafting currency (ranked)

1. **Hybrid, recommended.**
   - **"Read tab" key:** one KWin `CaptureActiveWindow` per press. Identify the tab by icon or
     ghost matching, read counts by template matching. Store per league with a timestamp ("read
     5 min ago").
   - **"Copy stack" key:** the existing single Ctrl+C. It names general slots and fixes uncertain
     or abbreviated (K) counts.
   - **Manual edit** for everything else.
   - ToS: fits the current wording to the letter: user-initiated, one read per press, user
     informed, no input automation. Same model as Exiled Wealth 0.5+, StashOfExile2 and Exile-UI.
   - Engineering: moderate (layouts per tab and sub-page, digit templates, patch upkeep).
   - The crafting helper only needs a handful of currencies (inference). Ask only for the tabs a
     planned craft uses, rather than full net worth.
2. **Hover-and-copy only, plus manual entry.** No new capture or recognition code, and the
   clearest compliance (it is today's price-check key). The cost is one press per stack. Fine for
   "do I have enough Exalts, Essences or Omens for this craft?" checks.
3. **Manual entry or import only.** Zero risk, always stale. The current poe2-mcp model.
4. **Trade-site self-listing scrape.** Only covers listed items and depends on an undocumented
   endpoint plus a session cookie. Not recommended.
5. **Official OAuth API.** Not available for PoE2 stashes or bags, and registration is closed.
   Re-check the docs changelog after 1.0 and each league.

**Do not build:**

- an auto-hover + Ctrl+C sweep (breaks three macro and overlay rules);
- passive or continuous screen polling, or auto-detecting that the stash is open;
- any input triggered by a screen result;
- memory reading.

---

## Method notes

- I ran two local timing probes on the user's desktop: KWin ScreenShot2 (pixels read and
  discarded) and spectacle (files deleted at once). I did **not** call the Screenshot portal,
  because it would have opened a permission dialog.
- The shared headless browser (`mcp__browser__*`) showed another session's page
  (craftofexile.com) after I navigated, so I stopped using it.
- poe2wiki.net and poewiki.net sit behind Anubis bot protection. I respected that and used other
  sources.
- mobalytics.gg returned 403.
- **No page contained text addressed to an AI agent.**
- GitHub results included repos named like cheats or bots ("Path-of-Exile-2-Bot-Farmer-2026",
  "...cheat-2026-poe2-bot-esp-tools"). I did not open them.

### Searches run

WebSearch:

1. `Path of Exile 2 stash API account:stashes PoE2 support developer`
2. `Path of Exile 2 1.0 launch December 2026 API stash tab third-party tools`
3. `Path of Exile 2 1.0 release date December 11 2026`
4. `Lailloken UI Path of Exile screen reading GGG allowed README`
5. `GGG third-party tool policy "once per manual key press" screen reading overlay macro forum`
6. `GGG updated tool policy screen reading November 2026 overlay "once per manual key press"`
7. `pathofexile.com forum third party tool policy update screen reading overlays 3.30 Lailloken betrayal continuous scan`
8. `Novynn PoE2 stash API public stash tab API Path of Exile 2 when`
9. `Path of Exile 2 1.0 patch notes stash tabs currency tab changes`
10. `"Path of Exile 2" "1.0.0" patch notes forum pathofexile.com` (extended)
11. `Path of Exile 2 specialty stash tabs list currency essence fragment socketable delirium ritual abyss omen stash tab`
12. `PoE2 currency stash tab maximum stack size per slot 5000 currency tab capacity`
13. `PoE2 Ritual stash tab omens storage Expedition stash tab Breach stash tab layout slots`
14. `Path of Exile 2 currency exchange shows how many you have in stash ...`
15. `X-KDE-DBUS-Restricted-Interfaces org.kde.KWin.ScreenShot2 desktop file authorization CaptureWindow`
16. `xdg-desktop-portal-kde screencast persist_mode restore token support Plasma 6`
17. `Path of Exile 2 chat commands list /itemlevel /played /kills /passives /remaining`
18. `poe.ninja PoE2 profile stash value net worth "stash" character exposes account`
19. `"currency exchange" path of exile "owned" tab shows quantity you have in stash item picker`
20. `GGG "Path of Exile 2" developer API stash endpoint announcement 2026 OAuth PoE2 stashes` (extended)

GitHub repository search (API): `poe2 ocr`, `poe2 stash`, `path of exile 2 stash`,
`poe stash ocr`, `poe2 currency tracker`, `poe2 screen capture`,
`path of exile ocr stack size`, `poe2 wealth`, `poe2 net worth`.

### URLs read

GGG (primary):

- https://www.pathofexile.com/developer/docs
- https://www.pathofexile.com/developer/docs/reference
- https://www.pathofexile.com/developer/docs/authorization
- https://www.pathofexile.com/developer/docs/changelog
- http://web.archive.org/web/20261104223625/https://www.pathofexile.com/developer/docs
- https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy
- https://www.pathofexile.com/forum/view-thread/3495649
- https://pathofexile.com/forum/view-thread/3637217
- https://www.pathofexile.com/forum/view-thread/3781218
- https://www.pathofexile.com/forum/view-thread/3838732
- https://www.pathofexile.com/forum/view-thread/3657474
- https://www.pathofexile.com/forum/view-forum/2212
- https://www.pathofexile.com/forum/view-thread/4023062
- https://pathofexile2.com/community/post/683 (unrenderable)

Secondary:

- https://github.com/jackietieu/path-of-exile-2-1.0-patch-notes-en
- https://vaal.tools/patch-notes/1.0.0/
- https://www.poe2way.com/patch-notes/1.0.0
- https://exilesbase.com/poe2/patch-notes/1.0.0
- https://poe2db.tw/us/Stash
- https://poe2db.tw/us/Currency_Stash_Tab
- https://poe-vault.com/poe2/news/private-leagues-and-new-stash-tabs-now-live-in-poe2

poe.ninja (primary):

- https://poe.ninja/docs/api

Tool projects (primary):

- https://github.com/Lailloken/Exile-UI: README, wiki (Stash-Ninja, Screen-checks,
  Enchant-Finder, Map-Tracker), releases v1.65.2 to v1.66.5
- https://github.com/jcossin03/exiledwealth-scanner: README, `Recognition/*.cs`,
  `GameConfig.cs`, golden tests, PR #10
- https://github.com/turlockmike/poe2-stash-tracker
- https://github.com/tugayilik/poe2-stash-pricing
- https://github.com/StashOfExile/StashOfExile2: README, `linux/README.md`,
  `soe2/screenread.py`
- https://github.com/micahriggan/poe2stash
- https://github.com/sikorii/exile-ledger
- https://github.com/attip/poe2-valuator
- https://github.com/PartyPenguin/ExileOracle
- https://github.com/0xTosz/stashler
- https://github.com/robertknight/ocrs
- https://github.com/nashaofu/xcap: `src/linux/*`

OCR (primary):

- https://tesseract-ocr.github.io/tessdoc/ImproveQuality.html

KDE / freedesktop (primary):

- https://raw.githubusercontent.com/flatpak/xdg-desktop-portal/1.22.1/src/screenshot.c
- https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/v6.8.3/src/screenshot.cpp
- https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/v6.8.3/src/screenshotdialog.cpp
- https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/raw/v6.8.3/src/screencast.cpp
- https://invent.kde.org/plasma/kwin/-/raw/v6.8.3/src/plugins/screenshot/org.kde.KWin.ScreenShot2.xml
- https://invent.kde.org/plasma/kwin/-/raw/v6.8.3/src/plugins/screenshot/screenshotdbusinterface2.cpp
- KWin commit `0ea31ae7` and its tags (via the invent.kde.org API)
- https://invent.kde.org/plasma/kwin/-/raw/v6.7.0/src/utils/serviceutils.h
- bugs.kde.org REST: bugs 492251, 485697, 517454, 480235

Crates (primary):

- crates.io API: ashpd, xcap, pipewire, ocrs, zbus, libwayshot, imageproc
- ashpd 0.14.3 source

Local (primary):

- `/home/olund/Code/poe2-overlay/docs/research/RESEARCH.md`
- `/home/olund/Code/poe2-overlay/src-tauri/src/clipboard.rs`
- `/home/olund/Code/poe2-overlay/src-tauri/src/trade/mod.rs`
- `/home/olund/Code/poe2-mcp/README.md`, `Screenshots/*.png`, `data/stash.json`
- `/usr/share/applications/org.kde.spectacle.desktop` and the portal and plasmashell `.desktop`
  files
- `/usr/share/dbus-1/interfaces/org.freedesktop.portal.Screenshot.xml`
