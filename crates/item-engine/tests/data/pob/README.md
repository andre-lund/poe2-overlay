# Path of Building sample (plan 0005 T2)

`Essence.sample.lua` is seven whole entry lines, with the file's header and closing brace, cut from
Path of Building PoE2's generated `src/Data/Essence.lua` on the `dev` branch
(<https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2>, the 1.0 export of 2026-12-11,
downloaded 2026-12-12). Item data belongs to Grinding Gear Games. It is a test input for the
converter, not data the engine ships: the app downloads the full file.

Read against `../repoe/`, each entry tests one case:

| Essence | Case |
|---|---|
| Lesser Essence of the Body | Buckler mod `IncreasedLife3` resolves; its 11 other class keys are not in the sample's item classes |
| Lesser Essence of Enhancement | Buckler mod `EssenceDisplayDefences1` is display-only (neither prefix nor suffix) |
| Lesser Essence of Electricity | Bow mod `LocalAddedLightningDamage2` resolves |
| Lesser Essence of Abrasion | Bow mod `LocalAddedPhysicalDamage2` is not in the sample's mods, so the essence is left out |
| Essence of Ruin | a normal essence (plan 0005 T5): buckler and ring mod `ChaosResist2` resolves |
| Essence of Hysteria | a corrupted essence (T5): ring mod `ManaRegeneration5` resolves, buckler mod `LocalBlockChance2` is not in the sample's mods |
| Essence of the Abyss | names no mods, so it is left out |
