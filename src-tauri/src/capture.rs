//! Screen capture for the "read tab" key (plan 0005 T8, ADR-0009).
//!
//! One press of KDE's `Ctrl+Alt+R` (`--read-tab`) takes one capture of the active window, the
//! game, and keeps it in memory: no file is written, and nothing is captured without a press. A
//! failed or black capture is reported, never retried: GGG allows one screen read per manual key
//! press. The capture sits behind the per-OS `platform` module: Linux = KWin's
//! `org.kde.KWin.ScreenShot2.CaptureActiveWindow` over D-Bus, its pixels read raw from a pipe;
//! other systems = a stub until plan 0002.

use std::time::Instant;

use serde::Serialize;

pub use platform::Capturer;

/// One captured window as packed RGB rows: 3 bytes a pixel, no padding.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Frame {
    /// No channel brighter than near-black anywhere: what a capture that missed the game's
    /// picture gives.
    pub fn is_blank(&self) -> bool {
        self.rgb.iter().all(|&c| c <= 8)
    }
}

/// The startup probe's outcome: a capturer, or why the read-tab key can't capture.
pub struct Screen(pub Result<Capturer, String>);

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ReadStatus {
    Ok,
    /// The capture came out black.
    Blank,
    /// No capture on this system (the startup probe failed).
    Unavailable,
    Failed,
}

/// The `read-tab-result` event (ADR-0004 contract, camelCase).
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ReadTabResult {
    pub status: ReadStatus,
    pub message: String,
    pub width: u32,
    pub height: u32,
    pub millis: u32,
}

impl Screen {
    /// Take the one capture this key press allows and say what it got. The frame is dropped
    /// here until the tab reader (T9) reads it.
    pub fn read_tab(&self) -> ReadTabResult {
        let capturer = match &self.0 {
            Ok(c) => c,
            Err(e) => return report(Err((ReadStatus::Unavailable, e.clone())), 0),
        };
        let start = Instant::now();
        let frame = capturer.active_window();
        let millis = start.elapsed().as_millis() as u32;
        report(frame.map_err(|e| (ReadStatus::Failed, e)), millis)
    }
}

fn report(got: Result<Frame, (ReadStatus, String)>, millis: u32) -> ReadTabResult {
    let (status, message, width, height) = match got {
        Ok(f) if f.is_blank() => (
            ReadStatus::Blank,
            format!(
                "The capture of the game window ({}×{}) came out black. Press the key again with the \
                 game in focus; if it stays black, the capture can't see the game.",
                f.width, f.height
            ),
            f.width,
            f.height,
        ),
        Ok(f) => (
            ReadStatus::Ok,
            format!(
                "Captured the game window: {}×{} in {millis} ms. Reading the tab's items is not built yet.",
                f.width, f.height
            ),
            f.width,
            f.height,
        ),
        Err((status, message)) => (status, message, 0, 0),
    };
    ReadTabResult { status, message, width, height, millis }
}

/// Packed RGB from a raw `QImage` buffer as KWin writes it: `stride` bytes a row and `format` a
/// `QImage::Format` value. Only the 32-bit formats KWin gives are read.
fn to_rgb(raw: &[u8], width: u32, height: u32, stride: u32, format: u32) -> Result<Vec<u8>, String> {
    let (w, h, stride) = (width as usize, height as usize, stride as usize);
    if w == 0 || h == 0 || stride < w * 4 {
        return Err(format!("KWin sent a {width}×{height} frame with {stride} bytes a row."));
    }
    if raw.len() < stride * h {
        return Err(format!("The frame stopped at {} of {} bytes.", raw.len(), stride * h));
    }
    let pixel: fn(&[u8; 4]) -> [u8; 3] = match format {
        // RGB32, ARGB32, ARGB32_Premultiplied: one native-endian 0xAARRGGBB word a pixel.
        4..=6 => |p| {
            let v = u32::from_ne_bytes(*p);
            [(v >> 16) as u8, (v >> 8) as u8, v as u8]
        },
        // RGBX8888, RGBA8888, RGBA8888_Premultiplied: bytes in R, G, B, A order. The game
        // window is opaque, so premultiplied colour is the colour.
        16..=18 => |p| [p[0], p[1], p[2]],
        _ => return Err(format!("KWin sent image format {format}, which is not read.")),
    };
    let mut rgb = Vec::with_capacity(w * h * 3);
    for row in raw.chunks_exact(stride).take(h) {
        for p in row[..w * 4].as_chunks::<4>().0 {
            rgb.extend_from_slice(&pixel(p));
        }
    }
    Ok(rgb)
}

/// KWin's screenshot interface over D-Bus.
#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashMap;
    use std::io::{PipeReader, Read};
    use std::os::fd::AsFd;
    use std::sync::mpsc;
    use std::time::Duration;

    use zbus::blocking::{connection, proxy, Proxy};
    use zbus::proxy::CacheProperties;
    use zbus::zvariant::{Fd, OwnedValue, Value};

    use super::{to_rgb, Frame};

    /// KWin answers in about 20 ms here (research, 2026-12-10); past this the capture failed.
    const TIMEOUT: Duration = Duration::from_secs(3);
    /// `CaptureActiveWindow` came with version 2 of the interface.
    const MIN_VERSION: u32 = 2;

    pub struct Capturer {
        proxy: Proxy<'static>,
    }

    impl Capturer {
        /// Check KWin's screenshot interface once, at startup.
        pub fn probe() -> Result<Capturer, String> {
            let missing = |e: zbus::Error| {
                format!("Screen capture needs KDE Plasma 6's KWin, which didn't answer ({e}).")
            };
            let conn = connection::Builder::session()
                .and_then(|b| b.method_timeout(TIMEOUT).build())
                .map_err(missing)?;
            let proxy: Proxy<'static> = proxy::Builder::new(&conn)
                .destination("org.kde.KWin")
                .and_then(|b| b.path("/org/kde/KWin/ScreenShot2"))
                .and_then(|b| b.interface("org.kde.KWin.ScreenShot2"))
                .and_then(|b| b.cache_properties(CacheProperties::No).build())
                .map_err(missing)?;
            let version: u32 = proxy.get_property("Version").map_err(missing)?;
            if version < MIN_VERSION {
                return Err(format!(
                    "KWin's screenshot interface is version {version}; the read-tab key needs \
                     {MIN_VERSION} or later."
                ));
            }
            eprintln!("[capture] KWin ScreenShot2 version {version}");
            Ok(Capturer { proxy })
        }

        /// One capture of the active window. KWin answers with the frame's size and format,
        /// then writes its pixels to the pipe from another thread.
        pub fn active_window(&self) -> Result<Frame, String> {
            let (reader, writer) = std::io::pipe().map_err(|e| format!("No pipe for the capture ({e})."))?;
            let options = HashMap::from([("native-resolution", Value::from(true))]);
            let results: HashMap<String, OwnedValue> = self
                .proxy
                .call("CaptureActiveWindow", &(options, Fd::from(writer.as_fd())))
                .map_err(call_error)?;
            // KWin writes through its own copy of the pipe: ours goes, so the read ends with KWin's.
            drop(writer);
            let kind = results.get("type").and_then(|v| <&str>::try_from(v).ok());
            if kind != Some("raw") {
                return Err(format!("KWin sent a {} capture, not a raw one.", kind.unwrap_or("typeless")));
            }
            let num = |key: &str| {
                results
                    .get(key)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(|| format!("KWin's answer has no {key}."))
            };
            let (width, height) = (num("width")?, num("height")?);
            let (stride, format) = (num("stride")?, num("format")?);
            let raw = read_pipe(reader, stride as usize * height as usize)?;
            Ok(Frame { width, height, rgb: to_rgb(&raw, width, height, stride, format)? })
        }
    }

    /// Read `len` bytes of KWin's write, giving up after [`TIMEOUT`] so a stalled write can't
    /// hold the hotkeys; the reader thread then ends when KWin closes the pipe.
    fn read_pipe(reader: PipeReader, len: usize) -> Result<Vec<u8>, String> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut raw = Vec::with_capacity(len);
            let read = reader.take(len as u64).read_to_end(&mut raw).map(|_| raw);
            let _ = tx.send(read);
        });
        match rx.recv_timeout(TIMEOUT) {
            Ok(Ok(raw)) => Ok(raw),
            Ok(Err(e)) => Err(format!("Reading the capture failed ({e}).")),
            Err(_) => Err("KWin didn't send the capture in time.".into()),
        }
    }

    fn call_error(e: zbus::Error) -> String {
        match &e {
            zbus::Error::MethodError(name, _, _)
                if name.as_str() == "org.kde.KWin.ScreenShot2.Error.NoActiveWindow" =>
            {
                "No window is active: click into the game, then press the key again.".into()
            }
            _ => format!("KWin's capture failed ({e})."),
        }
    }
}

/// No capture yet off Linux: the Windows port adds its own (plan 0002).
#[cfg(not(target_os = "linux"))]
mod platform {
    use super::Frame;

    pub struct Capturer;

    impl Capturer {
        pub fn probe() -> Result<Capturer, String> {
            Err("Screen capture on this system comes with the Windows port (plan 0002).".into())
        }

        pub fn active_window(&self) -> Result<Frame, String> {
            Err("Screen capture on this system comes with the Windows port (plan 0002).".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, rgb: Vec<u8>) -> Frame {
        Frame { width, height, rgb }
    }

    #[test]
    fn rgba_rows_with_padding_become_packed_rgb() {
        // 2×2 RGBA8888_Premultiplied (format 18), each row padded by 4 bytes, as QImage aligns.
        let raw = [
            [10, 20, 30, 255, 40, 50, 60, 255, 0xEE, 0xEE, 0xEE, 0xEE],
            [70, 80, 90, 255, 1, 2, 3, 255, 0xEE, 0xEE, 0xEE, 0xEE],
        ]
        .concat();
        let rgb = to_rgb(&raw, 2, 2, 12, 18).unwrap();
        assert_eq!(rgb, [10, 20, 30, 40, 50, 60, 70, 80, 90, 1, 2, 3]);
    }

    #[test]
    fn argb32_words_are_read_in_native_byte_order() {
        // ARGB32 (format 5): one 0xAARRGGBB word a pixel, stored native-endian.
        let raw = [0xFF10_2030u32.to_ne_bytes(), 0x80AA_BBCCu32.to_ne_bytes()].concat();
        assert_eq!(to_rgb(&raw, 2, 1, 8, 5).unwrap(), [0x10, 0x20, 0x30, 0xAA, 0xBB, 0xCC]);
    }

    #[test]
    fn unknown_formats_short_frames_and_narrow_rows_are_refused() {
        let raw = vec![0; 16];
        assert_eq!(
            to_rgb(&raw, 2, 2, 8, 13).unwrap_err(),
            "KWin sent image format 13, which is not read."
        );
        assert_eq!(to_rgb(&raw, 2, 3, 8, 18).unwrap_err(), "The frame stopped at 16 of 24 bytes.");
        assert_eq!(to_rgb(&raw, 2, 2, 4, 18).unwrap_err(), "KWin sent a 2×2 frame with 4 bytes a row.");
    }

    #[test]
    fn a_black_frame_is_blank_and_a_dark_one_is_not() {
        assert!(frame(2, 1, vec![0, 0, 0, 8, 3, 0]).is_blank());
        assert!(!frame(2, 1, vec![0, 0, 0, 0, 9, 0]).is_blank());
    }

    #[test]
    fn the_report_says_what_was_captured_in_camel_case() {
        let ok = report(Ok(frame(2, 1, vec![200; 6])), 21);
        assert_eq!(ok.status, ReadStatus::Ok);
        assert_eq!(
            ok.message,
            "Captured the game window: 2×1 in 21 ms. Reading the tab's items is not built yet."
        );
        let json = serde_json::to_value(&ok).unwrap();
        assert_eq!(json, serde_json::json!({
            "status": "ok", "message": ok.message, "width": 2, "height": 1, "millis": 21
        }));

        let black = report(Ok(frame(2, 1, vec![0; 6])), 21);
        assert_eq!((black.status, black.width), (ReadStatus::Blank, 2));
        assert!(black.message.starts_with("The capture of the game window (2×1) came out black."));

        let gone = Screen(Err("Screen capture needs KDE Plasma 6's KWin.".into())).read_tab();
        let gone_says = (gone.status, gone.message.as_str());
        assert_eq!(gone_says, (ReadStatus::Unavailable, "Screen capture needs KDE Plasma 6's KWin."));
        assert_eq!(serde_json::to_value(gone.status).unwrap(), "unavailable");
    }

    /// The live check (plan 0005 T8): one capture of whatever window is active, kept in memory.
    /// The pixels are dropped unread; nothing lands where KDE's screenshot tools save.
    /// `cargo test capture -- --ignored` in a KDE Plasma session.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn kwin_captures_the_active_window_into_memory_only() {
        let pictures = std::env::var("HOME").map(|h| std::path::PathBuf::from(h).join("Pictures")).unwrap();
        let listing = || std::fs::read_dir(&pictures).map(|d| d.count()).unwrap_or(0);
        let before = listing();
        let capturer = Capturer::probe().expect("KWin's screenshot interface");
        let frame = capturer.active_window().expect("a capture");
        eprintln!("captured {}×{}", frame.width, frame.height);
        assert!(frame.width > 0 && frame.height > 0);
        assert_eq!(frame.rgb.len(), frame.width as usize * frame.height as usize * 3);
        assert_eq!(listing(), before);
    }
}
