//! Downloads the mod data and keeps the converted table in a cache folder the caller
//! names (plan 0005 T2). No game data is checked in or shipped (ADR-0008): a patch needs
//! a new download, not a release. The caller decides when to call [`refresh`] by asking
//! [`is_fresh`], and keeps the table it has when a refresh fails.

use crate::convert::{self, Sources};
use crate::table::{ModTable, SCHEMA};
use std::path::Path;
use std::time::Duration;

/// The cached table's file name inside the cache folder.
pub const FILE_NAME: &str = "mod-table.json";

/// A table is downloaded again once it is a day old.
const MAX_AGE_SECS: u64 = 24 * 60 * 60;

const REPOE: &str = "https://repoe-fork.github.io/poe2/";
/// `dev`, not `master`: on 2026-12-12 `master` still had the pre-1.0 item classes.
const ESSENCES: &str =
    "https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/dev/src/Data/Essence.lua";

/// Per-file limit, above a shared client's own timeout: `mods.min.json` is about 0.8 MB
/// compressed.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);

/// The cached table, or `None` when there is none, it cannot be read, or an older
/// release wrote it in another shape.
pub fn load(dir: &Path) -> Option<ModTable> {
    let bytes = std::fs::read(dir.join(FILE_NAME)).ok()?;
    serde_json::from_slice::<ModTable>(&bytes).ok().filter(|t| t.schema == SCHEMA)
}

/// Write the table to the cache folder through a temporary file and a rename, so a crash
/// mid-write leaves the previous table whole.
pub fn save(dir: &Path, table: &ModTable) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(table)?)?;
    std::fs::rename(tmp, dir.join(FILE_NAME))
}

/// Whether `table` is under a day old at `now` (Unix seconds).
pub fn is_fresh(table: &ModTable, now: u64) -> bool {
    now.saturating_sub(table.fetched_at) < MAX_AGE_SECS
}

/// Download every source, convert and save. All or nothing: on any failure the cached
/// file is untouched and the error says which step failed.
pub async fn refresh(client: &reqwest::Client, dir: &Path, now: u64) -> Result<ModTable, String> {
    let sources = download(client).await?;
    let table = convert::build(&sources, now)?;
    save(dir, &table).map_err(|e| format!("saving {}: {e}", dir.join(FILE_NAME).display()))?;
    Ok(table)
}

/// Fetch the six source files. About 1.1 MB compressed.
pub async fn download(client: &reqwest::Client) -> Result<Sources, String> {
    let repoe = |file: &str| format!("{REPOE}{file}");
    Ok(Sources {
        version: get(client, &repoe("version.txt")).await?,
        mods: get(client, &repoe("mods.min.json")).await?,
        mods_by_base: get(client, &repoe("mods_by_base.min.json")).await?,
        base_items: get(client, &repoe("base_items.min.json")).await?,
        item_classes: get(client, &repoe("item_classes.min.json")).await?,
        essences: get(client, ESSENCES).await?,
    })
}

async fn get(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let fail = |e: reqwest::Error| format!("{url}: {e}");
    client
        .get(url)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(fail)?
        .text()
        .await
        .map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn table(fetched_at: u64) -> ModTable {
        ModTable {
            schema: SCHEMA,
            game_version: "1.0.0.2.4".into(),
            fetched_at,
            classes: BTreeMap::new(),
            mods: BTreeMap::new(),
            essences: BTreeMap::new(),
        }
    }

    /// A fresh folder under the system temp dir, removed first if a past run left it.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("item-engine-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn saves_and_loads_the_same_table() {
        let dir = scratch("roundtrip");
        assert_eq!(load(&dir), None, "no file yet");
        save(&dir, &table(7)).unwrap();
        assert_eq!(load(&dir), Some(table(7)));
        assert!(!dir.join(format!("{FILE_NAME}.tmp")).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ignores_a_table_of_another_schema_or_shape() {
        let dir = scratch("schema");
        let mut old = table(7);
        old.schema = SCHEMA + 1;
        save(&dir, &old).unwrap();
        assert_eq!(load(&dir), None);
        std::fs::write(dir.join(FILE_NAME), br#"{"schema": 1, "mods": []}"#).unwrap();
        assert_eq!(load(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_table_is_fresh_for_one_day() {
        let t = table(1_000_000);
        assert!(is_fresh(&t, 1_000_000));
        assert!(is_fresh(&t, 1_000_000 + MAX_AGE_SECS - 1));
        assert!(!is_fresh(&t, 1_000_000 + MAX_AGE_SECS));
        assert!(is_fresh(&t, 0), "a clock behind the download date counts as fresh");
    }

    /// Live: downloads the real sources and converts them. Run with
    /// `cargo test -- --ignored live_sources_convert`.
    #[tokio::test]
    #[ignore = "live network"]
    async fn live_sources_convert() {
        let client = reqwest::Client::new();
        let t = convert::build(&download(&client).await.unwrap(), 0).unwrap();
        eprintln!(
            "game {} | {} classes | {} mods | {} essences | {} KB",
            t.game_version,
            t.classes.len(),
            t.mods.len(),
            t.essences.len(),
            serde_json::to_vec(&t).unwrap().len() / 1024
        );
        let bucklers = &t.classes["Bucklers"];
        assert_eq!(bucklers.bases["Bladeguard Buckler"].len(), 1);
        assert!(t.essences.len() > 70);
        let changed: Vec<&String> = t
            .classes
            .values()
            .flat_map(|c| &c.bases)
            .filter(|(_, v)| v.iter().any(|b| b.prefix_limit_change != 0 || b.suffix_limit_change != 0))
            .map(|(name, _)| name)
            .collect();
        eprintln!("bases with affix limit changes: {changed:?}");
        assert!(changed.contains(&&"Penumbra Ring".to_string()));
        assert!(t.essences.values().flat_map(|e| e.mods.values()).all(|id| t.mods.contains_key(id)));
        let mut kinds = BTreeMap::new();
        for e in t.essences.values() {
            *kinds.entry(format!("{:?}", e.kind)).or_insert(0) += 1;
        }
        eprintln!("essences by kind: {kinds:?}");
        // A magic buckler wanting chaos resistance: the Ruin essences add it for certain.
        let buckler = crate::Item {
            class: "Bucklers".into(),
            base: "Bladeguard Buckler".into(),
            rarity: crate::Rarity::Magic,
            item_level: 81,
            affixes: vec![crate::Affix {
                side: crate::Side::Suffix,
                source: crate::Source::Regular,
                name: Some("of the Phantom".into()),
                tier: Some(1),
            }],
            corrupted: false,
            mirrored: false,
            unidentified: false,
            sanctified: false,
        };
        let want = crate::wish::Entry {
            family: "ChaosResistance".into(),
            need: crate::wish::Need::Must,
            min_tier: None,
        };
        let list = crate::wish::SlotList { entries: vec![want], worn: vec![] };
        let m = crate::moves::moves(&t, &buckler, &list).unwrap();
        let certain: Vec<&str> = m
            .helps
            .iter()
            .filter(|h| h.group == crate::moves::Group::Certain)
            .map(|h| h.item.as_str())
            .collect();
        eprintln!("certain chaos resistance on a magic buckler: {certain:?}");
        assert!(certain.contains(&"Essence of Ruin"), "{certain:?}");
        for slot in crate::wish::Slot::ALL {
            for class in slot.classes() {
                assert!(t.classes.contains_key(*class), "{slot:?}: no class {class}");
            }
        }
    }
}
