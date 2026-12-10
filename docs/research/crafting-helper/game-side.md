> **Provenance.** Agent-written research report, 2026-12-10, from web sources (GGG developer docs, patch notes, forum, poe2db, RePoE, PoB, GitHub projects) and local reads/measurements. Web-derived and unverified unless a quote is marked otherwise; every claim carries its source. Summarised in [../CRAFTING-HELPER.md](../CRAFTING-HELPER.md).

# PoE2 crafting helper: game-side feasibility (researched 2026-12-10, the day before 1.0)

Scope: can a Linux overlay that already reads the advanced Ctrl+Alt+C copy and prices items via trade2 and poe.ninja tell the user (1) whether the hovered item is a viable crafting base and (2) which crafting item they own to use next?

**Data freshness warning.** The official 1.0.0 patch notes are published (dated 2026-12-07/08) and I read them in full. The 1.0 *client data* (mod tiers, item levels, new bases) has not been datamined yet. On 2026-12-10, poe2db's front page is labelled "Version 1.0.0", but its currency pages still show pre-1.0 text: the Fluxes still "Transforms all ... modifiers" and Celestial Alloy still gives "(5—8)% increased Attack Speed", both of which 1.0 changes ([poe2db currency](https://poe2db.tw/us/Stackable_Currency), [1.0 notes](https://pathofexile2.com/community/post/683)). RePoE-fork reports game version 0.5.5.10 ([repoe-fork.github.io/poe2](https://repoe-fork.github.io/poe2/)). So every tier table and item-level threshold below is **0.5.x data**. 1.0 values will only exist after the client ships. Where a statement describes pre-1.0 (0.x) behaviour, it says so.

---

## TL;DR

- **1.0 crafting** (primary source: [1.0.0 patch notes](https://pathofexile2.com/community/post/683)) builds on the 0.3 to 0.5 system rather than replacing it:
  - The league adds a treasury-dropped **reforging material** that replaces "unwanted modifiers with random fractured modifiers". GGG has not named it officially.
  - Fracturing Orbs now need "at least 4 Fracturable Modifiers", and Desecrated mods cannot be fractured.
  - Fluxes now change **one** random resistance mod.
  - The item-quality hard cap rises to 50%.
  - Many mod pools change: gem-level mods move to prefixes, 18 new weapon suffixes are added, new Sword, Dagger and Trap bases arrive, and some values are explicitly "not been finalised".
- **Spawn weights are not in the game files.** The datamined weights are placeholder 0/1 flags (PoB PoE2 `ModItem.lua`: 3,322 values of `1` and 3,774 of `0`, nothing else). All public "weights" (poe2db, Craft of Exile) are **community estimates**. They came from recombinator experiments (the recombinator was removed in 0.5.0) and from trade-listing parsing ([poe2db weightings](https://poe2db.tw/us/weightings), [CoE weightings](https://craftofexile.com/weightings?game=poe2)).
- **Pool data is easy, fast and machine-readable**: affix name, tier order, required level, group, prefix/suffix and allowed tags.
  - RePoE-fork JSON was exported about one day after 0.5.5h (inference from file dates).
  - PoB `ModItem.lua` was exported 3 days after 0.5.0 and 6 days after 0.5.5.
  - GGG itself publishes only passive trees: "We do not officially provide access to any in-game data outside of our supported APIs" ([GGG data docs](https://www.pathofexile.com/developer/docs/data)).
- **Item text is enough for the viability half.** The advanced copy gives prefix/suffix, source (Crafted/Desecrated), affix name, `Tier: N`, tags, value with range, item level and Corrupted/Sanctified/Mirrored flags. "Tier 1" means the best tier for that item class. Combine that with mod data and you can derive open prefixes and suffixes, crafted and desecrated slot usage, and "is this the best tier this item level allows". I checked this against poe2db for a real fixture.
- **The user's owned currency cannot be read via the official API for PoE2.** The docs say "Account Stashes (PoE1 only)", and the Character `inventory` field is "PoE1 only" ([API reference](https://www.pathofexile.com/developer/docs/reference)).
- **Competing advisors already exist**, all web or Windows: craftgaz (paste the item, get the "single best next step"), Dads of Exile, Craft of Exile (calculator, simulator and emulator), Eh_PiC (open source), exile-advisor (Windows). None models the *specific currency items the user owns*. craftgaz takes "Cash on hand" in divines.
- **Verdict: tractable as two layers.**
  - (a) A deterministic viability and legal-moves engine, which is high confidence.
  - (b) Odds and EV ranking of the next step, which is approximate. It is bounded by estimated weights (worst right at the 1.0 launch, for new mods and new weapon classes), by valuing hypothetical items, and by getting the owned-currency list without an API.

---

## 1. Crafting system in 1.0 versus 0.4/0.5

### 1a. What 1.0.0 changes (primary: [pathofexile2.com/community/post/683](https://pathofexile2.com/community/post/683); the forum thread [4023062](https://www.pathofexile.com/forum/view-thread/4023062) says the notes moved there)

New league mechanic (Conquerors of Wraeclast):
- "Conquer castles to uncover their treasury rooms. Alongside piles of gold and useful items, you'll often find a new type of crafting material that lets you reforge your gear, replacing unwanted modifiers with random fractured modifiers which are then locked onto the item even when doing other crafts." The same text appears on [pathofexile2.com/fullrelease](https://pathofexile2.com/fullrelease) under "Reforge Your Items".
- **The material's name, cost and exact targeting are not official.** Secondary sites disagree. Overgear and EloBoost name "Crimson Iron / Scarlet Hide / Vermilion Gold" and "Blood Vials". Waypost and poe2launch say the names are unconfirmed ([search summary: overgear](https://overgear.com/guides/poe-2/conquerors-of-wraeclast-league/), [eloboost24](https://eloboost24.eu/blog/poe-2-10-crafting-guide-crimson-iron-blood-vials-and-the-new-crafting-system), [waypost](https://waypost.gg/poe-2/conquerors-of-wraeclast); I did not open these, so the names are unverified).
- *Inference:* the wording "replacing unwanted modifiers" suggests the player picks which mod to replace while the new mod is random. This must be confirmed in game.
- "The Reforging Bench has been renamed to the Forgemaster's Bench." Pre-1.0, this bench ran 3-to-1 recipes (3 of a rune, essence, liquid emotion or waystone tier into 1 of the next tier) per [poe2db Reforging Bench](https://poe2db.tw/us/Reforging_Bench).

Currency and rule changes (all quoted from the 1.0 notes):
- Fracturing: "Fracturing Orbs can now only be used on a Rare item with at least 4 Fracturable Modifiers (previously 4 Modifiers)." "Desecrated Modifiers now state that they cannot be Fractured."
- Flux: "Chilling, Blazing, Crackling and Void Fluxes now transform a single random modifier to their corresponding type, and can no longer create multiple modifiers of the same type."
- Alloys: "The Celestial Alloy now grants 5-8% increased Critical Hit Chance when used on Martial Weapons (previously 5-8% increased Attack Speed)." "Omen of Sinistral Crystallisation and Omen of Dextral Crystallisation now state that they also work with Alloys."
- Essences: "Essence of the Breach now applies +20% to Maximum Quality as a Fractured Modifier." Doryani's Archaic Corruption now has "13% chance when Corrupting Essences to Corrupt them an additional time."
- Quality: "The hard cap on item quality is now 50% (previously 40%)."
- Jewels: the "+1 Prefix/Suffix Modifier(s) Allowed" mods from Ancient (Potent) Liquid Contempt "are now considered Fractured Modifiers".
- Display: "Item modifiers which are both Crafted and Fractured are now better visually differentiated."
- Bug fix: "Sanctification was modifying item values to between 80% and 120% ... instead of the intended 78%–122%."
- Omen availability: "Amanamu's Void Omens now only have a chance to drop ... All Abyssal Omens now scale with quantity modifiers but have a lower base chance to drop." The four Chaotic waystone Omens "are no longer obtainable".
- Gems: "The Hooded One can now reshape your skill and support gems in exchange for gold".
- New socketables: "Added new Socketable: Soul Core of Vizoma" (spelled "Vezoma" in a fan mirror) and "Added 7 new Aldur's Legacy Runes". Legacy runes become Socket-Bound.

Mod-pool changes that matter for a mod database:
- Gem-level mods on Staves, Wands and Foci become prefixes with lower caps. For example, "Staff modifiers can now grant up to +4 levels to all Spell Gems (previously +6), and these modifiers are now prefixes instead of suffixes."
- Caster-weapon damage prefixes become "more" damage mods: "The values of these modifiers have not been finalised". "Additional Suffix modifiers will be added to Staves, Wands and Foci. The details ... have not been finalised."
- "Added 18 new Suffix Modifiers that can roll on Weapons." "Added a new set of Prefix Modifiers that can roll on Belts ..."
- New base classes: "Added over 20 One Hand Sword base item types", "over 20 Two Hand Sword", "over 20 Dagger", "over 20 Trap". Also "Added over 120 new base item types". "Shields have been split into three different item classes: Tower Shields, Crest Shields, and Targes."
- Many tier value retunes. Examples: Body Armour life T1 is now "+225-250 (previously +200-214)"; martial-weapon crit becomes local "increased" crit; crit damage leaves Gloves; jewel ranges are narrowed. Many lines add "Existing items are not affected" or "can be updated with a Divine Orb". *Inference:* legacy items keep old ranges, so matching item text to mod rows must use affix name and tier, not the value range. See §4.

### 1b. What 0.3 to 0.5 established (pre-1.0 state, still the base of 1.0)

- **0.3.0** ([thread 3826682](https://www.pathofexile.com/forum/view-thread/3826682)):
  - "Added the following new Currency Orbs ...: Greater/Perfect Orb of Transmutation/Augmentation, Greater/Perfect Chaos, Regal, Exalted ... These Greater and Perfect Orbs each have their own minimum modifier levels."
  - "Added a new type of currency, Hinekora's Lock".
  - Essence rework: "Essences now have 4 tiers: Lesser, Normal, Greater, and Perfect", "Essences now add a specific modifier", "Perfect Essences and Essences obtained through Corruption remove a random modifier and augments a Rare item with a new guaranteed modifier."
  - Desecration, introduced with the Abyss league: bones add "hidden Abyssal modifiers. Using the Well of Souls ... you can reveal the Desecrated modifier and choose to transform it by selecting one of three different options."
  - Quality and sockets: "Items found in very high level areas ... can now have up to 30% quality. Quality currency still cannot apply more than 20% Quality to an item" and rare extra-socket rolls.
  - "Omens can now stack". Five omens became unobtainable then: Greater Annulment and Sinistral/Dextral Alchemy and Coronation.
- **0.4.0** ([thread 3883495](https://www.pathofexile.com/forum/view-thread/3883495)): "Abyss has been added to the core game" (desecration is now core). "Rune Sockets have been renamed to Augment Sockets" and "Socketables [renamed] to Augments". Omen of Homogenising Exaltation and Coronation were "disabled from dropping".
- **0.5.0** ([thread 3932540](https://www.pathofexile.com/forum/view-thread/3932540)):
  - "**All crafted modifiers are now guaranteed, but items can only have 1 crafted modifier at a time. Desecrated modifiers no longer count as crafted modifiers, but items are limited to 1 Desecrated modifier.**"
  - "Greater Orbs of Transmutation and Greater Orbs of Augmentation now have a minimum Modifier Level of 44 (previously 55)".
  - "**The Recombinator has been disabled.**"
  - "Some items and content now require you to specialise in them through Atlas Passive Skills including Exceptional Items, Fracturing Orbs".
  - Fate of the Vaal moved to core: Vaal infusers for four item classes, "All Infusers can only be used on items at or above 20% Quality".
  - "Catalysts can no longer drop from Monsters, these are now solely obtained from the Genesis Tree."
  - "Added 13 new Alloy currency items ... These items add various new crafted modifiers to items by replacing an existing modifier, similar to Perfect Essences."
  - Liquid Emotions craft jewel mods "similarly to greater essences".
  - "Sanctifying an item now multiplies each modifier value based on the current value".
  - "Omen of Corruption can no longer be obtained". Homogenising omens are "only [on] the Currency Exchange in Standard Leagues".
- **0.2.1** ([thread 3787044](https://www.pathofexile.com/forum/view-thread/3787044)): "Item modifier tier numbering has been reversed so that smaller numbers represent stronger modifiers, with 1 being the best available modifier of that type."

### 1c. Current catalogue (descriptions quoted from poe2db, which still shows 0.5.x data; "1.0 delta" from the notes)

The determinism column is my **inference** from the quoted text.

| Item | Effect (quoted) | Random vs deterministic |
|---|---|---|
| Orb of Transmutation / Greater / Perfect | "Upgrades a Normal item to a Magic item with 1 modifier"; "Minimum Modifier Level: 44" / "70" | Random mod (floor on mod level) |
| Orb of Augmentation / Greater / Perfect | "Augments a Magic item with a new random modifier"; min mod level 44 / 70 | Random |
| Regal Orb / Greater / Perfect | "Upgrades a Magic item to a Rare item, adding 1 modifier"; min 35 / 50 | Random |
| Orb of Alchemy | "Upgrades a Normal or Magic item to a Rare item with 4 random modifiers" | Random |
| Exalted Orb / Greater / Perfect | "Augments a Rare item with a new random modifier"; min 35 / 50 | Random |
| Chaos Orb / Greater / Perfect | "Removes a random modifier and augments a Rare item with a new random modifier"; min 35 / 50 | Random (both halves) |
| Orb of Annulment | "Removes a random modifier from an item" | Random |
| Divine Orb | "Randomises the numeric values of modifiers on an item" | Random values |
| Fracturing Orb | "Fracture a random modifier on a rare item with at least 4 modifiers, locking it in place." (1.0: ≥4 *fracturable*) | Random choice of mod |
| Hinekora's Lock | "Allows an item to foresee the result of the next Currency item used on it / Modifying the item in any way removes the ability to foresee" | Deterministic preview |
| Vaal Orb | "Modifies an item unpredictably and Corrupts it" | Random and terminal |
| Architect's Orb | "Modifies a Corrupted Equipment or Jewel item unpredictably or destroys it" | Random, can destroy |
| Orbs of Sacrifice (4) | "Upgrades a Corruption Enchantment on a Rare ... and removes a random Modifier" | Mixed |
| Vaal Infusers (4) | quality "exceeding maximum quality by up to 10% with a chance of Corrupting it" | Random corruption risk |
| Essence (Lesser/Normal/Greater) | "Upgrades a Magic item to a Rare item, adding a guaranteed modifier" (specific mod per essence and item type) | Deterministic mod |
| Perfect / Corrupted Essences (Hysteria, Delirium, Horror, Insanity, Abyss, Breach) | "Removes a random modifier and augments a Rare item with a new guaranteed modifier" | Guaranteed add, random removal |
| Alloys (13, from 0.5) | "Removes a random modifier and augments a Rare item with a new guaranteed modifier" (slot-specific) | Guaranteed add, random removal |
| Fluxes (Blazing/Chilling/Crackling/Void) | 0.5: "Transforms all ... Resistance modifiers"; **1.0: "transform a single random modifier"** | Random (1.0) |
| Desecration bones (Gnawed/Preserved/Ancient Jawbone, Rib, Collarbone; Cranium; Vertebrae; Altered Collarbone) | "Desecrates a Rare Weapon or Quiver" etc.; Gnawed "Maximum Item Level: 64"; Ancient "Minimum Modifier Level: 40" | Hidden mod, then pick 1 of 3 at the Well of Souls (partly controlled) |
| Liquid Emotions (jewels) | "Removes a random modifer and Augments a Rare ... Jewel with a new guaranteed Crafted modifier" | Guaranteed add, random removal |
| Catalysts | Quality on jewellery; only from the Genesis Tree since 0.5 | Shifts odds (see Omen of Catalysing Exaltation) |
| Artificer's Orb | "Adds an Augment Socket to a Martial Weapon, wand, staff or Armour" | Deterministic |
| Runes / Soul Cores / Idols (Augments) | Socketed fixed stats | Deterministic; Orb of Extraction recovers "non Socket-Bound Augments" |
| Jeweller's Orbs | "Sets a Skill Gem to have 3/4/5 Support Gem Sockets" (0.5: also item-granted skills) | Deterministic |
| Mirror of Kalandra | "Creates a Mirrored copy of an item" | Deterministic, terminal |
| Reforging material (1.0 league) | "replacing unwanted modifiers with random fractured modifiers" | New mod random and fractured |

Currency rows come from [poe2db Stackable_Currency](https://poe2db.tw/us/Stackable_Currency) and essences from [poe2db Essence](https://poe2db.tw/us/Essence).

**Omens** ([poe2db Omen](https://poe2db.tw/us/Omen)) restrict randomness; they don't remove it:
- Sinistral/Dextral **Exaltation** ("add only prefix/suffix modifiers").
- Sinistral/Dextral **Annulment** ("remove only prefix/suffix").
- Sinistral/Dextral **Erasure** (Chaos removes only prefix/suffix).
- **Whittling** ("Chaos Orb will remove the lowest level modifier").
- **Greater Exaltation** ("add two random modifiers").
- Sinistral/Dextral **Crystallisation** (Perfect/Corrupted Essence, and Alloys in 1.0, "remove only Prefix/Suffix").
- Sinistral/Dextral **Necromancy** (Desecration prefix/suffix only).
- **Sovereign / Liege / Blackblooded** (guarantee an Ulaman, Amanamu or Kurgal desecrated mod).
- **Abyssal Echoes** ("reroll the options once").
- **Light** ("Annulment will remove only Desecrated modifiers").
- **Putrefaction** ("replace all modifiers ... up to 6 Unrevealed modifiers and Corrupting the item").
- **Catalysing Exaltation** ("consume all Catalyst Quality to increase the chance of the corresponding type").
- **Blessed** (Divine rerolls implicits only).
- **Sanctification** ("Divine Orb used on a Rare item will Sanctify it").
- Sinistral/Dextral Alchemy and Coronation, Greater Annulment, Homogenising Exaltation and Coronation: obtainability limited (see 1b).

*Inference:* an advisor needs a per-league "obtainable" flag, not just the item list.

---

## 2. Mod data: pools, tiers, item level and weights

**How pools work (from the data):** each mod row has:
- `generation_type` (prefix/suffix);
- `required_level`, which is compared with item level;
- `groups` (mod family);
- `spawn_weights` as tag/weight pairs against base-item tags such as `ring`, `str_armour` and `default`.

For an example, see the RePoE-fork `mods.json` entry for `Strength1`, "of the Brute", `required_level: 1`, tags `ring`, `amulet`, … `default: 0` ([repoe-fork.github.io/poe2/mods.json](https://repoe-fork.github.io/poe2/mods.json)). PoB carries the same fields (`level`, `group`, `weightKey`, `weightVal`) ([ModItem.lua](https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/dev/src/Data/ModItem.lua)).

Tiers are per item class. The same family has a different tier count on each class:
- Body Armour (int) life runs T13 "Hale" (ilvl 1) to T1 "Prime" (ilvl 80, +(200—214)) ([poe2db Body_Armours_int](https://poe2db.tw/us/Body_Armours_int#ModifiersCalc)).
- Bucklers top out at T1 "Vigorous" (ilvl 70, +(175—189)), and "Athlete's" is T3 there ([poe2db Bucklers](https://poe2db.tw/us/Bucklers#ModifiersCalc)).
- Players complained about this in EA: "the best Life tier is 13 on body armour but 9 on gloves" ([forum 3665378](https://www.pathofexile.com/forum/view-thread/3665378)).

Item-level gates differ per family. On int body armour (0.5 data): hybrid ES% T1 ilvl 78, ES T1 ilvl 79, Life T1 ilvl 80, Fire Res T1 ilvl 82 ([poe2db Body_Armours_int](https://poe2db.tw/us/Body_Armours_int#ModifiersCalc)). On bucklers, Chaos Res T1 "of Bameth" is ilvl 81 ([poe2db Bucklers](https://poe2db.tw/us/Bucklers#ModifiersCalc)).

Affix caps (PoB logic): magic items have 2 affixes, rares 6, and rare jewels 4. Bases can shift the caps (`prefixes.limit` and `suffixes.limit`) ([PoB Item.lua](https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/dev/src/Classes/Item.lua), lines ~1776–1793). Examples:
- Penumbra Amulet/Ring: "+2 Prefix Modifiers allowed / -2 Suffix Modifiers allowed" ([poe2db Modifiers](https://poe2db.tw/us/Modifiers)).
- Loathsome Mire amulets: "-1 suffix or -1 prefix" ([0.5.0](https://www.pathofexile.com/forum/view-thread/3932540)).

**Spawn weights are not in the client.**
- PoB's generated file is headed "-- Item data (c) Grinding Gear Games". Every `weightVal` in it is 0 or 1. I counted 3,322 ones and 3,774 zeros, with no other values (local count over the [file](https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/dev/src/Data/ModItem.lua)). RePoE-fork `spawn_weights` are likewise all `1`/`0`.
- poe2db: "Weight information cannot be obtained from game file. Following weight information compiled by Krakenbul, the author of Prohibited Library Discord". Recombinable bases were measured "using recombinators". Charms, Jewels, Tablets and Waystones use parsed trade listings. Desecrated mods were "queried from Trade" ([poe2db weightings](https://poe2db.tw/us/weightings)). Every poe2db mod table carries the banner "Modifier weight information cannot be obtained from game files." Yet it shows numbers such as 1000 for life and 250 for chaos res ([poe2db Rings](https://poe2db.tw/us/Rings#ModifiersCalc), [Bucklers](https://poe2db.tw/us/Bucklers#ModifiersCalc)).
- Craft of Exile says the client doesn't expose weightings and credits Krakenbul and the Prohibited Library for the recombinator method. It describes trade parsing plus "a normalization script", says results "are not perfect and may contain errors", and says data will be re-collected "after major patches when feasible" ([CoE weightings](https://craftofexile.com/weightings?game=poe2)). Its main page says "Current weightings values have been extrapolated using a special methods" ([craftofexile.com/?game=poe2](https://www.craftofexile.com/?game=poe2)).
- *Inference:* 0.5.0 disabled the recombinator, so recombinator-measured weights cannot be refreshed. Weights for 1.0's new mods (18 weapon suffixes, the "more" damage caster prefixes, new belt prefixes, new jewel mods) and the new Sword, Dagger and Trap classes can only come from trade-listing statistics. Those need weeks of listings and are biased toward high-value items, which CoE acknowledges.

**Machine-readable sources**

| Source | What | Weights | Licence / terms | Update cadence (evidence) |
|---|---|---|---|---|
| GGG | Only passive-tree exports ([poe2-skilltree-export](https://github.com/grindinggear/poe2-skilltree-export)); "We do not officially provide access to any in-game data outside of our supported APIs." ([docs/data](https://www.pathofexile.com/developer/docs/data)) | none | GGG ToS | n/a |
| RePoE-fork (PoE2) | JSON: `mods`, `mods_by_base`, `base_items`, `stat_translations`, `item_classes`, `tags`, … ([index](https://repoe-fork.github.io/poe2/)) | 0/1 flags only | Repo licence "Other/NOASSERTION" (GitHub API); README: GGG data "contents of all data files obviously belong to them" ([repo](https://github.com/repoe-fork/repoe)) | Index says game version 0.5.5.10. `mods.min.json` Last-Modified 2026-11-19 02:14 GMT, a day after the 0.5.5h notes of 2026-11-18 ([forum index](https://www.pathofexile.com/forum/view-forum/2212)). Likely automated; inference. |
| Path of Building PoE2 | `src/Data/ModItem.lua`, bases, stat descriptions | 0/1 flags only | Code MIT ([repo](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2)); data "(c) Grinding Gear Games" | "Add new 0.5 Data" 2026-06-01 (0.5.0 launched 2026-05-29 per [digitalcitizen](https://www.digitalcitizen.life/path-of-exile-2-gets-its-final-major-early-access-patch-on-may-29/), secondary). "Export 0.5.5 data" 2026-09-10 (0.5.5 notes 2026-09-03, first hotfix 2026-09-04 per the forum index). Point exports: 0.5.1 Jun 5, 0.5.2 Jun 13, 0.5.3 Jun 20, 0.5.4 Jun 25 (GitHub commits API). |
| poe2db.tw | Per-class mod tables (tier, name, ilvl, weight, %), currency, omens, essences | Community (Krakenbul / trade) | "Wikis Content is available under CC BY-NC-SA 3.0 unless otherwise noted" (footer). No API. | 1.0 front page is up, but data is still 0.5 on 2026-12-10. No dated changelog found ([DataHistory](https://poe2db.tw/us/DataHistory) has no dates). |
| Craft of Exile | Calculator, simulator and emulator. Main site "CURRENT PATCH Early-Access 0.5.0". Beta "up to date for the Forbidden Rites patch". | Community | "not affiliated with or endorsed by GGG"; no data licence stated | Main site still on 0.5.0 on 2026-12-10 |
| Krakenbul "Mods Weight SpreadSheets" | Linked from poe2db weightings | Source of the community weights | Unknown | Unknown |

*Inference on licensing:* the overlay is GPL-3.0 (repo `LICENSE`). poe2db's CC BY-NC-SA and the NC clause are awkward to bundle into a GPL app that can be used commercially. RePoE and PoB data are GGG-owned but used throughout the tool ecosystem. Weights should be fetched or user-supplied, or permission obtained, rather than vendored.

---

## 3. Existing tools

| Tool | What it does | Next step from the user's own inventory? |
|---|---|---|
| **Craft of Exile** (PoE2) | Calculator, Simulator and Emulator. Beta: "Emulate directly in the crafting interfaces", "Build complex calculator requirements ... query for open affixes", "Simulate entire crafting processes", "Inventory: Save items to inventory" (saved items, not currency) ([main](https://www.craftofexile.com/?game=poe2), [beta](https://beta.craftofexile.com/)). Patch 0.5.0 on main. | No. Its saved-items inventory does not hold currency. |
| **poe2db "Modifiers Calc"** | Per-class mod pool with tiers, ilvl and weight percentages, tag filters (Ulaman/Amanamu/Kurgal, Fire, Life…) and add-mod buttons. This is my observation of the page UI ([Rings](https://poe2db.tw/us/Rings#ModifiersCalc)). | No |
| **craftgaz** | Paste a Ctrl+Alt+C item. It "answers with the single best next step, what it is worth right now", plus finish budget, cost spread and craft-vs-buy. Inputs include "Cash on hand" (in divines). "Mechanics are modelled from datamined data and the Craft of Exile dataset"; "Prices are asking-price estimates". Patch 0.5+ ([home](https://craftgaz.com/home/), [advisor](https://craftgaz.com/advisor/)). | Partly: a total budget, not a list of specific owned currency items |
| **Dads of Exile** | Paste an item and it calls "your next essence, omen and slam" with keep and stop mods. "Hit odds are modeled from poe2db weights where marked, otherwise assumed." PoE2 0.5 ([dadsofexile.com/craft](https://dadsofexile.com/craft)). | Not addressed |
| **Eh_PiC crafting tools** | Local Python. The advisor "finds the cheapest next step for an item and plans multi-step crafts". Uses poe.ninja, poe2db and the trade site; GPL-3.0 code ([GitHub](https://github.com/UndoubtedlyEpic/Eh_PiC-crafting-tools)). | Not stated |
| **exile-advisor** | Windows. "Ctrl+C an item for a build-aware verdict (upgrade, craft or sell, and why)". "A learning aid, not an oracle." PolyForm Noncommercial ([GitHub](https://github.com/MrAnderson-101/exile-advisor)). | No |
| **POE2WAY simulator** | Practice crafting. Spend totalled at Currency Exchange prices. "They are community estimates, not values published by Grinding Gear Games" ([poe2way](https://www.poe2way.com/craft/en)). | No |
| **Craft Simulation** | Planner with "odds, the tries and the cost". Mod data from poe2db (CC BY-NC-SA) ([craftsimulation.com](https://craftsimulation.com/)). | Not stated |
| **Exiled Exchange 2** | Price-check overlay. Its item-check widget has hotkeys to open the wiki, poe2db (`#ModifiersCalc`) and **Craft of Exile with the clipboard imported**: `https://craftofexile.com/?game=poe2&eimport=${encodedClipboard}` (source: `renderer/src/web/item-check/hotkeyable-actions.ts`, [repo](https://github.com/Kvan7/Exiled-Exchange-2), MIT, v0.16.3 2026-09-06). No crafting advice. | No |

**Gaps we could fill** (inference):
1. Hover-triggered and in-overlay on Linux. Every advisor above is a website or a Windows app.
2. Reason over the *specific* currency, omens, essences and bones the user owns, not a divine budget.
3. Be 1.0-correct on day one for rules (crafted and desecrated slots, the ≥4 fracturable rule, single-mod Flux), even before weights exist.
4. Combine with our existing trade2 pricing to say "sell now versus craft".

A cheap first step is a "Open in Craft of Exile" deep link, as EE2 does.

---

## 4. Item text (advanced copy)

Primary evidence comes from real clipboard captures in this repo: `src-tauri/src/trade/fixtures/bow_torment_thirst.txt` and `buckler_doom_bastion.txt`. Format:

```
Item Level: 81
--------
{ Prefix Modifier "Athlete's" (Tier: 3) — Life }
+136(120-149) to maximum Life
{ Desecrated Prefix Modifier "Mercenary's" (Tier: 5) — Damage, Physical, Attack }
38(35-44)% increased Physical Damage
+97(73-97) to Accuracy Rating
{ Crafted Suffix Modifier "of Ease" (Tier: 4) — Attack, Speed }
9(8-10)% increased Attack Speed
```

**Shown:**
- Prefix or suffix.
- Source marker: `Desecrated` or `Crafted`. The existing `parse.rs` also handles a `fractured` header word.
- Affix name and `Tier: N`.
- Mod tags.
- Each stat's current value with its (min-max) range. Hybrid mods show several lines under one header.
- Item level, quality, sockets, rune lines and implicits.
- Flag lines `Corrupted`, `Mirrored`, `Unidentified`, `Sanctified` (`parse.rs` `FLAG_LINES`; the waystone fixture shows `Corrupted`).

Tier semantics: "smaller numbers represent stronger modifiers, with 1 being the best available modifier of that type" ([0.2.1](https://www.pathofexile.com/forum/view-thread/3787044)). It is class-relative, per §2.

**Not shown:**
- The mod's required level.
- How many tiers exist.
- The mod group ID.
- Spawn weight.
- The format of an unrevealed desecrated mod. I did not find a capture; it needs an in-game sample.

**Derivable with mod data (checked against the buckler fixture, ilvl 81):**
- "Athlete's (Tier: 3)" matches poe2db Bucklers T3 "Athlete's", req ilvl 60. T2 Fecund (65) and T1 Vigorous (70) are both ≤ 81, so this is **not** the best tier for its ilvl.
- "of the Phantom (Tier: 1)" is Dex T1 at req 74, so it **is** top tier.
- "of Expulsion (Tier: 3)" is Chaos Res T3. T1 "of Bameth" needs ilvl 81 and the item is 81, so it is not top ([poe2db Bucklers](https://poe2db.tw/us/Bucklers#ModifiersCalc)).
- The fixture's "Adroit (Tier: 2) +197(182-204)" does **not** match poe2db's current Adroit T2 range "+(208—234)". *Inference:* this is a legacy item from before the 0.5 armour/evasion increase ([0.5.0](https://www.pathofexile.com/forum/view-thread/3932540)). It confirms that matching must key on (item class, affix name, tier), not on ranges.

**Open affix counts** (inference with high confidence): count Prefix and Suffix headers against the rarity cap (§2) plus base-specific limits. Also track:
- crafted slot used (max 1) and desecrated slot used (max 1) ([0.5.0](https://www.pathofexile.com/forum/view-thread/3932540));
- number of fracturable mods, for the Fracturing Orb's ≥4 rule ([1.0](https://pathofexile2.com/community/post/683)).

**Other notes:**
- The Ctrl+Alt+C copy can fail for some players ([forum 3545023](https://pathofexile.com/forum/view-thread/3545023)).
- Plain Ctrl+C lacks the tier and source annotations; Exiled Exchange 2's quick-start describes Ctrl+C only ([EE2 quick start](https://kvan7.github.io/Exiled-Exchange-2/quick-start)).
- *Inference:* the advisor must require the advanced copy.

---

## 5. Base viability: what makes a base worth crafting

From primary data:
- **Item level** (0.5 data; 1.0 may shift it). On int body armour, every T1 needs 78–82 (Life 80, Fire Res 82). On bucklers, Chaos Res T1 needs 81 ([poe2db](https://poe2db.tw/us/Body_Armours_int#ModifiersCalc), [Bucklers](https://poe2db.tw/us/Bucklers#ModifiersCalc)). *Inference:* the threshold is the max `required_level` over the target families for that base. Compute it, don't hard-code 82.
- **Currency floors interact with ilvl.** Greater and Perfect orbs add only mods with level ≥35/50 (Regal, Exalt, Chaos) or ≥44/70 (Transmute, Augment). Gnawed bones need "Maximum Item Level: 64" and Ancient bones have "Minimum Modifier Level: 40" ([poe2db currency](https://poe2db.tw/us/Stackable_Currency)). *Inference:* a Perfect Exalt on an item whose ilvl is below the top tier of a family can still only roll up to the ilvl cap, so a low-ilvl base wastes Perfect orbs.
- **Base type** decides the pool through tags such as `str_armour`, `int_armour`, `ring` and `default` ([PoB ModItem.lua](https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/dev/src/Data/ModItem.lua)). Some bases change affix caps (Penumbra/Tenebrous). 1.0 adds 120+ bases and changes base level requirements, e.g. "The following base types now have a level requirement of 61 (previously 65)" ([1.0](https://pathofexile2.com/community/post/683)).
- **Quality:**
  - Currency caps at 20%.
  - High-level drops reach up to 30% ([0.3.0](https://www.pathofexile.com/forum/view-thread/3826682)).
  - Vaal infusers go 10% over max but only "on items at or above 20% Quality", with a corruption chance ([0.5.0](https://www.pathofexile.com/forum/view-thread/3932540), [poe2db](https://poe2db.tw/us/Stackable_Currency)).
  - The hard cap is 50% in 1.0.
  - Catalyst quality on jewellery feeds Omen of Catalysing Exaltation.
- **Sockets:** Artificer's Orb adds an Augment Socket. Rare extra-socket rolls happen in high-tier maps ([0.3.0](https://www.pathofexile.com/forum/view-thread/3826682)). Exceptional items are gated behind Atlas specialisation ([0.5.0](https://www.pathofexile.com/forum/view-thread/3932540)). The poe2wiki definition of Exceptional, "over 20% quality (max 30%) or an additional augment socket", ilvl 78+, comes from a search snippet only; the wiki blocked automated access.
- **State flags:**
  - Corrupted: "Vaal Orb ... should be the final step" and corruption blocks crafting, per a Maxroll community guide ([Maxroll](https://maxroll.gg/poe2/resources/path-of-exile-2-crafting-overview)). Only Architect's Orb and Orbs of Sacrifice act on corrupted items ([poe2db](https://poe2db.tw/us/Stackable_Currency)).
  - Sanctified: created by Omen of Sanctification plus a Divine Orb. It multiplies values by 78–122%. **Whether a sanctified item can still be crafted was not confirmed** (the poe2db page 404'd).
  - Fractured: locked mods. Plan around them.
  - Mirrored: terminal (*inference* from the Mirror description).
- **Existing mods.** Community heuristics (secondary, label as such):
  - "most endgame crafting is performed on item level 82+ bases" (search summary of community guides, not opened).
  - Maxroll's sequence: Transmute → Aug → Regal → Exalt, or Alchemy; Annul or Chaos to fix; Vaal last ([Maxroll](https://maxroll.gg/poe2/resources/path-of-exile-2-crafting-overview)).
  - The Timesaver 0.5 guide (an RMT seller, so biased): "Slam your Essence for the one mod you must have (the crafted slot is now spent)", then desecrate with Necromancy omens, Exalt to fill, Divine last ([timesaver](https://timesaver.gg/blog/poe2-0-5-crafting-guide)).
  - *Inference:* a base is worth crafting when it is not Corrupted, Mirrored or (probably) Sanctified; its ilvl ≥ the top-tier gate of the target families; it has open slots on the side the target mods need; the crafted and desecrated slots are free if the plan needs them; and it already holds ≥1–2 desirable mods at or near the top tier for its ilvl, ideally fracturable or fractured.
- **Unidentified tier.** The API exposes `unidentifiedTier` ([API reference](https://www.pathofexile.com/developer/docs/reference)). Players report higher is better on unidentified drops ([forum 4016382](https://www.pathofexile.com/forum/view-thread/4016382)). This is a possible signal for identify-or-not, but not documented officially.

---

## 6. Verdict

**Tractable, if split in two.**

1. **Viability and legal moves: high confidence. Needs only item text plus RePoE or PoB data, no weights.**
   - Parse the item and map (class, affix name, tier) to a mod row.
   - Report per-mod "tier N of M, best possible at this ilvl = T_k".
   - Report open prefixes and suffixes, crafted and desecrated slot usage, fracture eligibility, and state blockers.
   - From the user's owned list, enumerate currencies and omens whose preconditions hold. Examples: Greater Exalt needs a Rare with a free slot; Perfect Essence needs a Rare and a free crafted slot; Fracturing needs ≥4 fracturable mods; Gnawed bones need ilvl ≤64.
   - This is a rules engine. Its main maintenance cost is keeping up with patch notes.
2. **Ranking the next step: approximate.**
   - Single-step odds for a user-chosen target, e.g. "Perfect Exalt + Dextral Exaltation omen: X% to hit T1–T2 Chaos Res". This needs weights.
   - Multi-step EV needs weights, outcome valuations and a stochastic planner (Monte Carlo, as craftgaz and Craft of Exile do).

**The hard parts, in order:**
1. **Weights.** They are not in the client. Community weights came from the now-removed recombinator and from trade parsing. At the 1.0 launch, new mods and the new Sword, Dagger and Trap classes will have no measured weights. Some 1.0 values are officially "not been finalised". Any probability shown must be labelled an estimate. Licensing for bundling poe2db or CoE weights is unclear (NC).
2. **Owned currency input.** There is no PoE2 stash or inventory API ("Account Stashes (PoE1 only)"; Character `inventory` "PoE1 only"). Options: manual entry, or capturing Ctrl+C on currency stacks. *Inference:* the stack copy should include a stack size, but this is unverified in PoE2. Unofficial endpoints carry ToS risk.
3. **Valuing outcomes.**
   - "Viable" depends on a target, which comes from a build or the market. Pricing a hypothetical rare via trade2 is noisy and rate-limited.
   - Currency costs can come from poe.ninja or the public currency exchange API, whose `realm` accepts `poe2` ([API reference](https://www.pathofexile.com/developer/docs/reference)).
4. **Decision complexity.** Omen and currency combinations, desecration pick-1-of-3 reveals, fracture timing, and the new reforge mechanic (exact semantics unknown until launch) make full EV optimisation combinatorial. A greedy one-step ranker is feasible.
5. **Data churn.** 1.0 data appears only after the client ships. Past lag: RePoE about 1 day, PoB 3–7 days. Expect hotfix-driven value changes in the first weeks.

**Recommendation** (inference): ship layer 1 first. It is deterministic and testable against fixtures, and it fills a real gap on Linux in the overlay. Add a "show pool" view with weights clearly marked as community estimates, and an EE2-style "Open in Craft of Exile" deep link for heavy simulation. Defer EV planning until the 1.0 weights have been re-collected by the community.

---

## Process notes

**Injection check.** None of the fetched pages had text addressed to an AI or agent. All fetched content was treated as data.

**Access problems:**
- A curl probe of `pathofexile2.com/internal-api/...` was **denied by the permission check**. I did not retry it. I read the public 1.0 patch-notes page by rendering it in the session's headless browser instead.
- poe2wiki.net (Anubis) refused automated access, and I did not try to get around it.
- One Mobalytics guide returned 403.

**Searches run:**
1. Path of Exile 2 1.0 patch notes crafting changes
2. "Path of Exile 2" 1.0 "Conquerors of Wraeclast" crafting
3. pathofexile.com forum "1.0.0" patch notes Path of Exile 2
4. Path of Exile 2 "Content Update 0.5.0" patch notes crafting
5. Path of Exile 2 0.4.0 patch notes crafting changes essences omens
6. "Content Update 0.5.0" Return of the Ancients forum pathofexile.com view-thread
7. "Content Update 0.4.0" Last of the Druids patch notes pathofexile.com
8. PoE2 1.0 treasury reforging crafting material name fractured modifiers Conquerors
9. Path of Exile 2 modifier spawn weights not in game files datamined poe2db weights estimated
10. repoe-fork poe2 github mods.json spawn_weights
11. Path of Exile 2 crafting simulator advisor tool 2026 next step recommend
12. Exiled Exchange 2 item info mod tiers poe2db wiki link features crafting
13. Path of Exile 2 Ctrl+Alt+C advanced item description "Prefix Modifier" "Tier" format
14. Path of Exile 2 patch notes modifier tiers "Tier 1" highest reversed advanced item description
15. "0.2.1 Patch Notes" Path of Exile 2 forum modifier tiers reversed
16. PoE2 0.5.5 unidentified items tier display "tier 5" armour drop system exceptional items
17. "Content Update 0.3.0" "The Third Edict" patch notes forum view-thread
18. PoE2 "Exceptional" items quality sockets atlas passive what are exceptional items crafting base
19. Path of Exile 2 1.0 FAQ GGG announcement reforging fractured modifiers crafting December 2026
20. GGG Jonathan Rogers Path of Exile 2 crafting philosophy interview …
21. PoE2 0.5 crafting guide base item level 82 essence desecrate fracture omen exalt method profit
22. Path of Exile 2 0.5.5 release date September 2026 patch launch

**URLs read:**
- Official patch notes and GGG pages:
  - https://pathofexile2.com/community/post/683 (1.0.0 notes, browser-rendered)
  - https://www.pathofexile.com/forum/view-thread/4023062
  - https://www.pathofexile.com/forum/view-forum/2212
  - https://www.pathofexile.com/forum/view-thread/3932540 (0.5.0)
  - https://www.pathofexile.com/forum/view-thread/3883495 (0.4.0)
  - https://www.pathofexile.com/forum/view-thread/3826682 (0.3.0)
  - https://www.pathofexile.com/forum/view-thread/3787044 (0.2.1)
  - https://www.pathofexile.com/forum/view-thread/4000864 (0.5.5)
  - https://pathofexile2.com/fullrelease
  - https://www.pathofexile.com/developer/docs/game
  - https://www.pathofexile.com/developer/docs/data
  - https://www.pathofexile.com/developer/docs/reference
- Forum threads: https://www.pathofexile.com/forum/view-thread/3678333, …/3665378, …/4016382
- poe2db:
  - https://poe2db.tw/us/Stackable_Currency
  - https://poe2db.tw/us/Omen
  - https://poe2db.tw/us/Essence
  - https://poe2db.tw/us/Reforging_Bench
  - https://poe2db.tw/us/Rings#ModifiersCalc
  - https://poe2db.tw/us/Body_Armours_int#ModifiersCalc
  - https://poe2db.tw/us/Bucklers#ModifiersCalc
  - https://poe2db.tw/us/weightings
  - https://poe2db.tw/us/Modifiers
  - https://poe2db.tw/us/
  - https://poe2db.tw/us/DataHistory
  - https://poe2db.tw/us/Sanctified (404)
- Data repos:
  - https://repoe-fork.github.io/poe2/
  - https://repoe-fork.github.io/poe2/mods.json (first 3 KB, plus headers)
  - https://github.com/repoe-fork/repoe
  - https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2
  - raw `src/Data/ModItem.lua` and `src/Classes/Item.lua`
  - GitHub commits API for ModItem.lua
- Craft of Exile: https://www.craftofexile.com/?game=poe2, https://beta.craftofexile.com/, https://craftofexile.com/weightings?game=poe2
- Tools:
  - https://craftgaz.com/home/
  - https://craftgaz.com/advisor/
  - https://dadsofexile.com/craft
  - https://github.com/UndoubtedlyEpic/Eh_PiC-crafting-tools
  - https://github.com/MrAnderson-101/exile-advisor
  - https://www.poe2way.com/craft/en
  - https://craftsimulation.com/
  - https://github.com/Kvan7/Exiled-Exchange-2 (plus `hotkeyable-actions.ts` and `WidgetItemCheck.vue` via the gh API)
  - https://kvan7.github.io/Exiled-Exchange-2/
  - https://kvan7.github.io/Exiled-Exchange-2/quick-start
- Community guides:
  - https://maxroll.gg/poe2/resources/path-of-exile-2-crafting-overview
  - https://timesaver.gg/blog/poe2-0-5-crafting-guide (RMT seller)
  - https://github.com/jackietieu/path-of-exile-2-1.0-patch-notes-en (fan mirror, superseded by the official page)
- Blocked or failed: https://www.poe2wiki.net/wiki/Reforging_Bench, https://www.poe2wiki.net/wiki/Modifier (Anubis), https://mobalytics.gg/poe-2/profile/perra/guides/poe2-crafting-guide (403)
- Local, read-only: `/home/olund/Code/poe2-overlay/src-tauri/src/trade/fixtures/*.txt`, `/home/olund/Code/poe2-overlay/src-tauri/src/trade/parse.rs`, `/home/olund/Code/poe2-overlay/LICENSE`
