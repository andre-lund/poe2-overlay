// Prevents an extra console window on Windows in release (irrelevant on Linux,
// but the Tauri convention — leave it).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Critical for the overlay on native Wayland (see ADR-0001): GDK_BACKEND=wayland
    // forces GTK onto a real Wayland display so the gtk-layer-shell surface works
    // (otherwise GTK may attach via XWayland and the layer-shell promotion silently
    // no-ops). Set before any GTK/WebKit init; the launcher/.desktop also exports it.
    // WebKit's DMABUF renderer stays on (plan 0003 T8): with it off, the card
    // collapsed to a strip over the fullscreen game. Linux-only: WebView2 on Windows
    // needs none of this.
    #[cfg(target_os = "linux")]
    std::env::set_var("GDK_BACKEND", "wayland");

    poe2_overlay_lib::run()
}
