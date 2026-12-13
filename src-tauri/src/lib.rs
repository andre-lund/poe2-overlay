//! PoE2 Overlay — a Wayland-native Path of Exile 2 trade overlay for KDE Plasma.
//!
//! Architecture (see `docs/adr/0001-*.md`): the overlay draws over a fullscreen
//! Proton game by promoting the Tauri GTK window to a `wlr-layer-shell` surface
//! on the OVERLAY layer (`overlay`), reads the hovered item by synthesizing
//! Ctrl+C into the game and reading the clipboard (`hotkey` + clipboard), and
//! prices it against the GGG trade2 API + poe.ninja (`trade`). The pieces are
//! stubbed here and wired per the active plan (T2-T4).

mod capture;
mod cheatsheet;
mod clipboard;
mod craft;
mod danger;
mod hotkey;
mod mod_table;
mod overlay;
mod trade;

use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// Hide the overlay surface. The card's ✕ control (and Esc) invoke this; the price
/// check shows it again on the next Ctrl+Alt+D.
#[tauri::command]
fn hide_overlay(window: WebviewWindow) {
    let _ = window.hide();
}

/// Re-price the last-checked item with the overlay's edited filters + selected league
/// (T5 toggles + league selector). Always `Ok` — pricing failures arrive as a
/// `PriceResult` with an error/rate-limited status, not a command error.
#[tauri::command]
async fn requery(
    pricing: State<'_, trade::Pricing>,
    league: String,
    parsed_stats: Vec<trade::ParsedStat>,
    base_properties: Vec<trade::BaseProp>,
) -> Result<trade::PriceResult, ()> {
    Ok(pricing.requery(league, parsed_stats, base_properties).await)
}

/// The regex cheat-sheet content for the overlay panel (T8, ADR-0006).
#[tauri::command]
fn get_cheatsheet() -> cheatsheet::Cheatsheet {
    cheatsheet::cheatsheet()
}

/// One category of the price sheet for the overlay panel (T9): poe.ninja prices for
/// the active league. Async — one poe.ninja round-trip (zero GGG quota). Unknown
/// categories fall back to the default (Runes).
#[tauri::command]
async fn get_price_sheet(
    pricing: State<'_, trade::Pricing>,
    category: String,
) -> Result<trade::PriceSheet, ()> {
    Ok(pricing.price_sheet(&category).await)
}

/// League and currency rates for the status line (plan 0004 T2), for the tools that
/// carry no pricing payload (waystone, regex, idle).
#[tauri::command]
async fn get_market(pricing: State<'_, trade::Pricing>) -> Result<trade::Market, ()> {
    Ok(pricing.market().await)
}

/// Switch league from the status line's picker (plan 0004 T2) without a price check:
/// the next check, sheet and requery use it. Returns the market for the new league.
#[tauri::command]
async fn set_league(
    pricing: State<'_, trade::Pricing>,
    league: String,
) -> Result<trade::Market, ()> {
    pricing.set_league(Some(league));
    Ok(pricing.market().await)
}

/// Write a cheat-sheet pattern to the X11 clipboard so the user can paste it into the
/// game's Ctrl-F box. `Err` if the X11 clipboard isn't available (regex copy disabled).
#[tauri::command]
fn copy_to_clipboard(clip: State<'_, clipboard::Clip>, text: String) -> Result<(), String> {
    clip.copy(&text)
}

/// The Craft tool on the last item checked (plan 0005 T7), for opening it from the rail.
#[tauri::command]
fn craft_current(app: AppHandle, craft: State<'_, craft::CraftState>) -> craft::CraftResult {
    craft.current(mod_table::get(&app).as_deref())
}

/// Replace the wish-list entries of the last item's slot and judge it again.
#[tauri::command]
fn craft_set_list(
    app: AppHandle,
    craft: State<'_, craft::CraftState>,
    entries: Vec<craft::EntryIn>,
) -> craft::CraftResult {
    craft.set_entries(mod_table::get(&app).as_deref(), entries)
}

/// Store the last item as its slot's worn piece (a ring: in place of `replace`) and seed
/// the list from it.
#[tauri::command]
fn craft_set_worn(
    app: AppHandle,
    craft: State<'_, craft::CraftState>,
    replace: Option<usize>,
) -> craft::CraftResult {
    craft.set_worn(mod_table::get(&app).as_deref(), replace)
}

/// Select, create or rename (the active) wish-list profile.
#[tauri::command]
fn craft_profile(
    app: AppHandle,
    craft: State<'_, craft::CraftState>,
    action: craft::ProfileAction,
    name: String,
) -> craft::CraftResult {
    craft.profile(mod_table::get(&app).as_deref(), action, &name)
}

/// Mod families that roll on the last item's slot, matching every word of `query`.
#[tauri::command]
fn craft_search(app: AppHandle, craft: State<'_, craft::CraftState>, query: String) -> Vec<craft::FamilyView> {
    craft.search(mod_table::get(&app).as_deref(), &query)
}

/// "Refresh now": download the mod data again and judge the last item against it.
#[tauri::command]
async fn craft_refresh_data(
    app: AppHandle,
    pricing: State<'_, trade::Pricing>,
    craft: State<'_, craft::CraftState>,
) -> Result<craft::CraftResult, ()> {
    let outcome = mod_table::refresh_now(&app, &pricing.client()).await;
    let table = mod_table::get(&app);
    let mut result = craft.current(table.as_deref());
    result.notice = Some(match (outcome, &table) {
        (Ok(()), Some(t)) => format!("Downloaded the mod data for game version {}.", t.game_version),
        (Ok(()), None) => "Downloaded the mod data.".into(),
        (Err(e), _) => format!("Download failed ({e}); the mod data in use stays."),
    });
    Ok(result)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be the FIRST plugin. KDE's Ctrl+Alt+D shortcut launches
        // `poe2-overlay --price-check`; this forwards that to the running
        // instance and exits the second one (ADR-0002).
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|a| a == "--price-check") {
                let app = app.clone();
                // Off the event-loop thread — price_check sleeps.
                std::thread::spawn(move || hotkey::price_check(&app));
            } else if argv.iter().any(|a| a == "--craft-check") {
                // The Craft tool (plan 0005 T7): KDE's Ctrl+Alt+E launches
                // `poe2-overlay --craft-check`. Off the event-loop thread, as above.
                let app = app.clone();
                std::thread::spawn(move || hotkey::craft_check(&app));
            } else if argv.iter().any(|a| a == "--read-tab") {
                // The read-tab key (plan 0005 T8, ADR-0009): KDE's Ctrl+Alt+R launches
                // `poe2-overlay --read-tab`; one capture per press. Off the event-loop thread.
                let app = app.clone();
                std::thread::spawn(move || hotkey::read_tab(&app));
            } else if argv.iter().any(|a| a == "--hide") {
                // Compositor-level dismiss (ADR-0003): KDE forwards `--hide` here.
                // KWin owns the shortcut, so it always reaches us even if the
                // OVERLAY surface were grabbing all pointer/keyboard input — the
                // guaranteed escape from any input-trap, plus the normal close key.
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            } else if argv.iter().any(|a| a == "--runes") {
                // Category price sheet (T9): not item-driven — the game offers no
                // clipboard copy on reward tooltips, so this is opened deliberately via
                // Ctrl+Alt+F (the binding freed by the dormant regex sheet). Opens on
                // the default category (Runes); the panel's tabs switch categories.
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.emit("show-runes", ());
                    if !w.is_visible().unwrap_or(false) {
                        let _ = w.show();
                    }
                }
            }
            // The `--regex` cheat-sheet trigger (T8, ADR-0006) stays disabled: its
            // Ctrl+Alt+F binding now opens the rune sheet. The cheat-sheet itself is
            // reachable from the overlay's tool rail (plan 0004 T10); the frontend still
            // listens for `show-regex`, so re-adding a `--regex` branch here and an
            // installer shortcut restores the hotkey.
        }))
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            hide_overlay,
            requery,
            get_cheatsheet,
            get_price_sheet,
            get_market,
            set_league,
            copy_to_clipboard,
            craft_current,
            craft_set_list,
            craft_set_worn,
            craft_profile,
            craft_search,
            craft_refresh_data
        ])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("main window missing from tauri.conf.json");
            // Promote to a layer-shell OVERLAY surface while still hidden. The
            // window stays hidden until a price check shows it; ✕/Esc hides it.
            overlay::init_layer_shell(&window)?;
            // Build the input-synth device once and keep it warm in state (Linux:
            // uinput; other platforms stub until plan 0002 T3).
            match hotkey::build_synth() {
                Ok(synth) => {
                    app.manage(synth);
                }
                Err(e) => eprintln!("[hotkey] input synth unavailable ({e}); item copy disabled"),
            }
            // Warm pricing client + caches kept in state across checks (T4, ADR-0004).
            let pricing = trade::Pricing::new();
            // The Craft tool's mod table, loaded or downloaded in the background on the
            // same client (plan 0005 T2).
            mod_table::start(app.handle(), pricing.client());
            app.manage(pricing);
            // The wish lists, in the app data folder (plan 0005 T4, T7).
            app.manage(craft::CraftState::load(app.path().app_data_dir().ok()));
            // KWin's screenshot interface, checked once (plan 0005 T8); a failure is what the
            // read-tab key reports.
            let screen = capture::Capturer::probe();
            if let Err(e) = &screen {
                eprintln!("[capture] unavailable: {e}");
            }
            app.manage(capture::Screen(screen));
            // Persistent X11 clipboard owner for the regex cheat-sheet write (T8, ADR-0006).
            match clipboard::Clip::build() {
                Ok(clip) => {
                    app.manage(clip);
                }
                Err(e) => eprintln!("[clipboard] cannot open X11 clipboard ({e}); regex copy disabled"),
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running PoE2 Overlay");
}
