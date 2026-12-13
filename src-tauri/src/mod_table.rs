//! The item engine's mod table in Tauri state (plan 0005 T2, ADR-0008). At startup the
//! cached table is loaded from the app's cache folder and, when it is a day old or
//! missing, downloaded again in the background; a failed download keeps the cached one.
//! The Craft tool reads it (T7), and its "Refresh now" downloads it again.

use item_engine::{store, ModTable};
use std::sync::{Arc, RwLock};
use tauri::{AppHandle, Manager};

/// The table in use, `None` until the first load or download succeeds.
#[derive(Default)]
pub struct ModData(RwLock<Option<Arc<ModTable>>>);

/// The table in use; `None` before the first load or download.
pub fn get(app: &AppHandle) -> Option<Arc<ModTable>> {
    app.try_state::<ModData>()?.0.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Download the mod data now, the Craft tool's "Refresh now" (T7). A failure keeps the
/// table in use.
pub async fn refresh_now(app: &AppHandle, client: &reqwest::Client) -> Result<(), String> {
    let dir = app.path().app_cache_dir().map_err(|e| format!("no cache folder ({e})"))?;
    let table = store::refresh(client, &dir, now()).await?;
    *app.state::<ModData>().0.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(table));
    Ok(())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Put [`ModData`] in state and load or refresh it off the setup thread.
pub fn start(app: &AppHandle, client: reqwest::Client) {
    app.manage(ModData::default());
    let dir = match app.path().app_cache_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("[mods] no cache folder ({e}); mod table disabled");
            return;
        }
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let now = now();
        let cached = store::load(&dir);
        let table = match cached {
            Some(t) if store::is_fresh(&t, now) => Some(t),
            cached => match store::refresh(&client, &dir, now).await {
                Ok(t) => Some(t),
                Err(e) => {
                    eprintln!("[mods] mod data download failed ({e}); keeping the cached table");
                    cached
                }
            },
        };
        match &table {
            Some(t) => eprintln!(
                "[mods] mod table for game version {}: {} classes, {} mods, {} essences",
                t.game_version,
                t.classes.len(),
                t.mods.len(),
                t.essences.len()
            ),
            None => eprintln!("[mods] no mod table yet"),
        }
        *app.state::<ModData>().0.write().unwrap_or_else(|e| e.into_inner()) = table.map(Arc::new);
    });
}
