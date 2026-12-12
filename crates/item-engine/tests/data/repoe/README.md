# RePoE samples (plan 0005 T1, T3)

Cut from RePoE-fork's PoE2 export, game version 1.0.0.2.4
(<https://repoe-fork.github.io/poe2/>, files dated 2026-12-12 02:58 GMT). Game data belongs to
Grinding Gear Games. These are test inputs for the mod-table converter and the item state, not data
the engine ships: the app downloads the full files.

The four files are one consistent subset around item fixtures in `src-tauri/src/trade/fixtures/`,
plus one ring base:

| Class (`Item Class:`) | `item_classes` key | Base | Case |
|---|---|---|---|
| Bucklers | `Buckler` | Bladeguard Buckler (`FourShieldDex8Cruel`) | `buckler_doom_bastion.txt` (T1) |
| Bows | `Bow` | Artillery Bow (`FourBow9`) | `bow_torment_thirst.txt` (T1) |
| Sceptres | `Sceptre` | Shrine Sceptre (four base ids, four tag sets, one pool) | `sceptre_skull_song.txt` (T3) |
| Waystones | `Map` | Waystone (Tier 15) | `waystone_profane_bearings.txt` (T3) |
| Rings | `Ring` | Penumbra Ring (implicit +2 prefixes / -2 suffixes allowed) | affix limits (T3) |

- `item_classes.sample.json`, `base_items.sample.json`: those classes and bases, whole.
- `mods_by_base.sample.json`: each base's tag-set entries, with their `bases` lists whole and their
  `prefix`/`suffix` pools cut to the mod families the case needs (every tier kept). The buckler and
  bow entries also keep one `corrupted` family to show that pool's shape.
- `mods.sample.json`: every mod record those entries name and the bases' implicits, whole, plus
  `EssenceDisplayDefences1`, the display-only mod Lesser Essence of Enhancement adds to bucklers
  (`../pob/`, added in T2).

Each fixture mod's copied tier is its rank by required level, highest first, within its family in
the base's entry. The waystone's "Flaming" is a 0.5 suffix with no 1.0 match.
