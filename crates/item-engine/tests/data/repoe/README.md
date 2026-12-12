# RePoE samples (plan 0005 T1)

Cut from RePoE-fork's PoE2 export, game version 1.0.0.2.4
(<https://repoe-fork.github.io/poe2/>, files dated 2026-12-12 02:58 GMT). Game data belongs to
Grinding Gear Games. These are test inputs for the mod-table converter (T2), not data the engine
ships: the app downloads the full files.

The four files are one consistent subset around two item fixtures in
`src-tauri/src/trade/fixtures/`:

| Class (`Item Class:`) | `item_classes` key | Base | Fixture |
|---|---|---|---|
| Bucklers | `Buckler` | Bladeguard Buckler (`FourShieldDex8Cruel`) | `buckler_doom_bastion.txt` |
| Bows | `Bow` | Artillery Bow (`FourBow9`) | `bow_torment_thirst.txt` |

- `item_classes.sample.json`, `base_items.sample.json`: the two classes and the two bases, whole.
- `mods_by_base.sample.json`: each base's tag-set entry, with its `bases` list whole and its
  `prefix`/`suffix` pools cut to the mod families the fixture's mods belong to (every tier kept),
  plus one `corrupted` family to show that pool's shape.
- `mods.sample.json`: every mod record those entries name, whole, plus `EssenceDisplayDefences1`,
  the display-only mod Lesser Essence of Enhancement adds to bucklers (`../pob/`, added in T2).

Each fixture mod's copied tier is its rank by required level, highest first, within its family in
the base's entry.
