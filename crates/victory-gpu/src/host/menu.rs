//! PotatoVI F1 in-game settings menu.
//!
//! Press `F1` while the game window is focused to show/hide the menu:
//! - `Up`/`Down` select an item or action
//! - `Left`/`Right` (or `Enter` on an item) cycle values
//! - `Enter` on an action saves, restarts, resets, or closes
//! - `Esc` or `F1` closes the menu
//!
//! Items marked `LIVE` apply immediately on the next frame without restarting.
//! All other items are saved to `VICTORY_MENU_FILE` (`potatovi-settings.txt`)
//! and applied on the next launch (or immediately via `SAVE AND RESTART NOW`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_INSERT, VK_LEFT, VK_OEM_3, VK_OEM_7, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::{Host, HostList, transition};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const COLUMNS: u32 = 62;
const ROWS: usize = 22;
const LINES: u32 = ROWS as u32 + 5;
const RIM: u32 = 4;
const UPLOADS: usize = 4;

struct Item {
    var: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    live: bool,
}

const ON_OFF: &[(&str, &str)] = &[("1", "ON"), ("0", "OFF")];
const UNSET_ON: &[(&str, &str)] = &[("", "OFF"), ("1", "ON")];

#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // LIVE settings (verified atomic/mutex setters: apply immediately on next frame)
    Item { var: "VICTORY_PANEL", label: "HUD DEBUG PANEL (F3)", values: ON_OFF, live: true },
    Item { var: "VICTORY_FPS_LINE", label: "MINI FPS BAR", values: ON_OFF, live: true },
    Item { var: "VICTORY_AMBIENT", label: "INDIRECT LIGHT (GI)", values: &[("0.8", "EST 0.8"), ("0.5", "EST 0.5"), ("1", "EST 1.0"), ("constant:0.1", "CONST 0.1"), ("constant:0.2", "CONST 0.2"), ("", "OFF")], live: true },
    Item { var: "VICTORY_AMBIENT_SPECULAR", label: "REFLECTION GLOW FIX", values: &[("1", "ON (1.0)"), ("0.6,0.2", "SOFT (0.6)"), ("0", "OFF")], live: true },
    Item { var: "VICTORY_AMBIENT_AIR", label: "INDOOR FOG CAP (GI)", values: &[("1.5", "1.5 (NIGHT OK)"), ("0", "OFF"), ("1.2", "1.2"), ("0.8", "0.8 (TIGHT)")], live: true },
    Item { var: "VICTORY_TEXTURE_ROOM_PERCENT", label: "VRAM TEXTURE LIMIT", values: &[("94", "94% (6GB)"), ("90", "90%"), ("88", "88%"), ("86", "86%"), ("80", "80%")], live: true },
    Item { var: "VICTORY_PIPELINE_WAIT_MS", label: "SHADER COMPILE WAIT", values: &[("500", "500 MS"), ("250", "250 MS"), ("100", "100 MS"), ("0", "0 MS")], live: true },
    Item { var: "VICTORY_TEXBACK_ASYNC", label: "ASYNC TEX READBACK", values: ON_OFF, live: true },
    // RESTART settings (saved to potatovi-settings.txt; require SAVE AND RESTART NOW)
    Item { var: "VICTORY_MENU_PRESET", label: "PRESET PROFILE", values: &[("low", "LOW (6GB)"), ("mid", "MID (540P)"), ("high", "HIGH (SERIES X)")], live: false },
    Item { var: "VICTORY_MENU_CONSOLE", label: "CONSOLE TARGET", values: &[("series-s", "SERIES S"), ("series-x", "SERIES X")], live: false },
    Item { var: "VICTORY_DLSS", label: "NVIDIA DLSS (RTX)", values: ON_OFF, live: false },
    Item { var: "VICTORY_DLSS_MODE", label: "DLSS SCALE MODE", values: &[("ultraperformance", "360P TO 1080P"), ("performance", "540P TO 1080P"), ("balanced", "626P TO 1080P"), ("quality", "720P TO 1080P"), ("dlaa", "1080P DLAA")], live: false },
    Item { var: "VICTORY_RENDER_SCALE", label: "3D RENDER SCALE", values: &[("", "BY DLSS / AUTO"), ("0.5", "0.50 (540P)"), ("0.3334", "0.33 (360P)"), ("0.6667", "0.67 (720P)")], live: false },
    Item { var: "VICTORY_LOD_BIAS", label: "TEXTURE MIP BIAS", values: &[("1.0", "1.0 (SAFE)"), ("", "0 (NATIVE)"), ("2.0", "2.0 (LOW)"), ("3.0", "3.0 (POTATO)")], live: false },
    Item { var: "VICTORY_MAX_TEX_DIM", label: "MAX TEX DIM (WARN)", values: &[("", "FULL (SAFE)"), ("1024", "1024PX"), ("512", "512PX"), ("256", "256PX")], live: false },
    Item { var: "VICTORY_DYNAMIC_SLOTS", label: "DESCRIPTOR DYN SLOTS", values: &[("262144", "262K (SAFE)"), ("393216", "393K"), ("524288", "524K (MAX)")], live: false },
    Item { var: "VICTORY_WINDOWS_BAR_MB", label: "REBAR VRAM WINDOWS", values: &[("384", "384 MB (6GB)"), ("512", "512 MB"), ("1024", "1024 MB"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_WINDOW_KB", label: "MEM WINDOW GRID", values: &[("4096", "4096 KB (SAFE)"), ("1024", "1024 KB"), ("512", "512 KB"), ("256", "256 KB")], live: false },
    Item { var: "VICTORY_LOW_DRAW_DISTANCE", label: "LOW DRAW DISTANCE", values: UNSET_ON, live: false },
    Item { var: "VICTORY_CARD_BUFFERS_MB", label: "GPU BUFFER CACHE", values: &[("384", "384 MB (6GB)"), ("512", "512 MB"), ("640", "640 MB"), ("768", "768 MB")], live: false },
    Item { var: "VICTORY_RT_MISS", label: "SKIP RAY TRACING", values: ON_OFF, live: false },
    Item { var: "VICTORY_AUTO_WARM", label: "AUTO WARM ON BOOT", values: ON_OFF, live: false },
    Item { var: "VICTORY_D3D12_DRED", label: "DRED CRASH TRACE", values: &[("light", "LIGHT"), ("0", "OFF")], live: false },
];

const ACTIONS: [&str; 4] = [
    "SAVE AND RESTART NOW",
    "SAVE FOR NEXT START",
    "RESET TO LOW DEFAULTS",
    "CLOSE",
];

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("VICTORY_FPS_LINE").is_none_or(|v| v != "0")))
}

fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    #[cfg(feature = "diagnostics")]
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    Some(format!("POTATOVI  FPS: {fps:.1}  (F1 MENU)"))
}

fn index_of(item: &Item, value: &str) -> Option<usize> {
    item.values.iter().position(|(v, _)| *v == value)
}

/// 5x7 uppercase bitmap font supporting all menu labels, symbols, and numbers.
#[rustfmt::skip]
const fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        b'1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        b'3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        b'4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        b'5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        b'6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        b'7' => [0b11111, 0b00001, 0b00010, 0b00010, 0b00100, 0b00100, 0b00100],
        b'8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        b'9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        b'A' => [0b00100, 0b01010, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001],
        b'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        b'C' => [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111],
        b'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        b'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        b'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        b'G' => [0b01111, 0b10000, 0b10000, 0b10011, 0b10001, 0b10001, 0b01111],
        b'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        b'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        b'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        b'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        b'N' => [0b10001, 0b11001, 0b11001, 0b10101, 0b10011, 0b10011, 0b10001],
        b'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        b'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        b'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        b'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        b'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        b'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        b'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        b'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        b'.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        b',' => [0, 0, 0, 0, 0b00100, 0b00100, 0b01000],
        b':' => [0, 0b00100, 0b00100, 0, 0b00100, 0b00100, 0],
        b'/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        b'-' => [0, 0, 0, 0b11111, 0, 0, 0],
        b'_' => [0, 0, 0, 0, 0, 0, 0b11111],
        b'+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        b'=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        b'*' => [0, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0],
        b'<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        b'>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        b'(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        b')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        b'%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        b'!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        b' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

fn colours(format: DXGI_FORMAT) -> Option<[&'static [u8]; 2]> {
    Some(match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM => [&[0, 0, 0, 0xFF], &[0xFF; 4]],
        DXGI_FORMAT_R10G10B10A2_UNORM => [&[0, 0, 0, 0xC0], &[0xFF; 4]],
        DXGI_FORMAT_R16G16B16A16_FLOAT => [
            &[0, 0, 0, 0, 0, 0, 0, 0x3C],
            &[0, 0x3C, 0, 0x3C, 0, 0x3C, 0, 0x3C],
        ],
        _ => return None,
    })
}

/// Polls keys on a lightweight 10 ms thread so short presses are never missed at low FPS.
fn keys() -> &'static Mutex<Vec<u16>> {
    static KEYS: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 10] = [
                VK_F1, VK_INSERT, VK_OEM_3, VK_OEM_7, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE,
            ];
            let mut was = [false; WATCHED.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] {
                        keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
                    }
                    was[i] = down;
                }
            }
        });
        Mutex::new(Vec::new())
    })
}

const fn size(scale: u32) -> (u32, u32) {
    ((COLUMNS * CELL.0 + 2 * RIM) * scale, (LINES * CELL.1 + 2 * RIM) * scale)
}

fn lit(lines: &[String], x: u32, y: u32) -> bool {
    let (Some(x), Some(y)) = (x.checked_sub(RIM), y.checked_sub(RIM)) else {
        return false;
    };
    if x % CELL.0 >= GLYPH.0 || y % CELL.1 >= GLYPH.1 || x / CELL.0 >= COLUMNS {
        return false;
    }
    let Some(&c) = lines.get((y / CELL.1) as usize).and_then(|l| l.as_bytes().get((x / CELL.0) as usize)) else {
        return false;
    };
    (glyph(c.to_ascii_uppercase())[(y % CELL.1) as usize] >> (GLYPH.0 - 1 - x % CELL.0)) & 1 != 0
}

fn painted(lines: &[String], scale: u32, colours: [&[u8]; 2], pitch: usize) -> Vec<u8> {
    let (width, height) = size(scale);
    let bytes = colours[0].len();
    let mut out = vec![0; pitch * height as usize];
    for y in 0..height / scale {
        let top = pitch * (y * scale) as usize;
        for x in 0..width / scale {
            let colour = colours[usize::from(lit(lines, x, y))];
            for i in 0..scale {
                let at = top + (x * scale + i) as usize * bytes;
                out[at..at + bytes].copy_from_slice(colour);
            }
        }
        for i in 1..scale as usize {
            out.copy_within(top..top + pitch, top + i * pitch);
        }
    }
    out
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    used: bool,
}

// SAFETY: free-threaded D3D12 resources, written only under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        let (width, height) = size(scale);
        let pitch = (width * colours(format)?[0].len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a default-heap buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, uploads, card: card?, turn: 0, fresh: false, used: false })
    }

    fn write(&mut self, lines: &[String]) {
        let Some(colours) = colours(self.format) else { return };
        let picture = painted(lines, self.scale, colours, self.pitch as usize);
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: mapped upload buffer of exact size, rotated across UPLOADS slots.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }
}

pub(super) struct Menu {
    values: Vec<String>,
    started: Vec<String>,
    at: usize,
    note: String,
    changed: bool,
    painted: Option<String>,
    buffers: Option<Buffers>,
    failed: bool,
}

impl Menu {
    pub(super) fn new() -> Menu {
        let _ = keys();
        if std::env::var_os("VICTORY_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let values: Vec<String> = ITEMS.iter().map(|i| {
            let v = get(i.var);
            if v.is_empty() && matches!(i.var, "VICTORY_TEXBACK_ASYNC" | "VICTORY_FPS_LINE" | "VICTORY_AUTO_WARM") {
                "1".to_owned()
            } else if v.is_empty() && matches!(i.var, "VICTORY_PANEL" | "VICTORY_RT_MISS") {
                "0".to_owned()
            } else {
                v
            }
        }).collect();
        Menu {
            started: values.clone(),
            values,
            at: 0,
            note: String::new(),
            changed: true,
            painted: None,
            buffers: None,
            failed: false,
        }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    fn lines(&self) -> Vec<String> {
        let total = ITEMS.len() + ACTIONS.len();
        let first = self.at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        let mut out = vec![
            "POTATOVI V9.0 DLSS MENU        F1 OR ESC CLOSES".to_owned(),
            "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER RUNS".to_owned(),
            String::new(),
        ];
        for row in first..(first + ROWS).min(total) {
            let cursor = if row == self.at { '>' } else { ' ' };
            let line = if let Some(item) = ITEMS.get(row) {
                let value = &self.values[row];
                let shown = index_of(item, value).map_or(value.to_ascii_uppercase(), |i| item.values[i].1.to_owned());
                let mark = if *value != self.started[row] {
                    if item.live { " *LIVE" } else { " *RESTART" }
                } else if item.live {
                    " LIVE"
                } else {
                    ""
                };
                format!("{cursor} {:<22} < {shown} >{mark}", item.label)
            } else {
                format!("{cursor} {}", ACTIONS[row - ITEMS.len()])
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.push(if self.note.is_empty() {
            "LIVE = INSTANT. * = SAVE AND RESTART TO APPLY".to_owned()
        } else {
            self.note.clone()
        });
        out
    }

    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values.len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let next = if now < 0 {
            if step > 0 { 0 } else { n - 1 }
        } else {
            (now + step).rem_euclid(n)
        };
        self.values[i] = item.values[next as usize].0.to_owned();
        if item.live {
            self.apply_live(i);
        }
        self.note.clear();
    }

    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        // SAFETY: only live-polled VICTORY_* settings are updated here on the presenter thread.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            "VICTORY_PANEL" => {
                #[cfg(feature = "diagnostics")]
                super::panel::shown().store(value != "0" && !value.is_empty(), Ordering::Relaxed);
            }
            "VICTORY_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "VICTORY_AMBIENT" => crate::ambient::set_live(value),
            "VICTORY_AMBIENT_SPECULAR" => crate::ambient::set_specular_live(value),
            "VICTORY_AMBIENT_AIR" => crate::ambient::set_air_live(value),
            "VICTORY_TEXTURE_ROOM_PERCENT" => crate::resource::set_room_percent_live(value),
            "VICTORY_PIPELINE_WAIT_MS" => crate::pipeline::set_wait_budget_live(value),
            "VICTORY_TEXBACK_ASYNC" => crate::texback::set_async_live(value != "0"),
            _ => {}
        }
    }

    fn save(&mut self) -> bool {
        let Some(path) = std::env::var_os("VICTORY_MENU_FILE") else {
            self.note = "NO SETTINGS FILE: START WITH POTATOVI.BAT".to_owned();
            return false;
        };
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                if l.is_empty() || l.starts_with('#') {
                    return None;
                }
                l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
            })
            .filter(|(k, _)| k.starts_with("VICTORY_"))
            .collect();
        // If the user switched PRESET PROFILE in this session, drop stale
        // preset-managed overrides from older files so the new preset applies
        // cleanly (while keeping anything explicitly changed in this session).
        let preset_changed = ITEMS
            .iter()
            .enumerate()
            .any(|(i, item)| item.var == "VICTORY_MENU_PRESET" && self.values[i] != self.started[i]);
        if preset_changed {
            kept.retain(|(k, _)| {
                !matches!(
                    k.as_str(),
                    "VICTORY_RENDER_SCALE"
                        | "VICTORY_LOD_BIAS"
                        | "VICTORY_MAX_TEX_DIM"
                        | "VICTORY_TEXTURE_ROOM_PERCENT"
                        | "VICTORY_CARD_BUFFERS_MIN_MB"
                        | "VICTORY_CARD_BUFFERS_MIN_KB"
                )
            });
        }
        for (i, item) in ITEMS.iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            kept.push((item.var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by PotatoVI F1 menu (empty value = unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                tracing::info!(path = %Path::new(&path).display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = "SAVED. LIVE APPLIED, OTHERS ON NEXT START".to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = "COULD NOT SAVE THE SETTINGS FILE".to_owned();
                false
            }
        }
    }

    /// Safely relaunches the unified PowerShell launcher via `-File` (no shell interpolation).
    fn restart(&mut self) {
        use std::os::windows::process::CommandExt;
        let Some(play) = std::env::var_os("VICTORY_MENU_PLAY") else {
            self.note = "SAVED. RESTART POTATOVI.BAT YOURSELF".to_owned();
            return;
        };
        let play_path = Path::new(&play);
        let is_ps1 = play_path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
        if !is_ps1 || !play_path.is_file() {
            self.note = "INVALID LAUNCHER PATH. RESTART YOURSELF".to_owned();
            return;
        }
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .arg(play_path)
            .args(["-DelaySeconds", "2", "-Hidden"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        match cmd.spawn() {
            Ok(_) => {
                tracing::info!(launcher = %play_path.display(), "settings menu: restarting PotatoVI");
                // SAFETY: terminating our own process cleanly after spawning the relauncher.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = "SAVED, BUT RESTART FAILED".to_owned();
            }
        }
    }

    fn reset(&mut self) {
        if let Some(path) = std::env::var_os("VICTORY_MENU_FILE") {
            let _ = std::fs::remove_file(path);
        }
        self.note = "RESET! LOW DEFAULTS APPLY ON NEXT START".to_owned();
    }

    pub(super) fn frame(&mut self) {
        let pressed = std::mem::take(&mut *keys().lock().unwrap_or_else(|e| e.into_inner()));
        if pressed.is_empty() {
            return;
        }
        let total = ITEMS.len() + ACTIONS.len();
        for vk in pressed {
            let open = Self::open();
            let toggle_key = vk == VK_F1 || vk == VK_INSERT || vk == VK_OEM_3 || vk == VK_OEM_7;
            if toggle_key || (open && vk == VK_ESCAPE) {
                let next_open = !open && toggle_key;
                crate::SETTINGS_MENU_OPEN.store(next_open, Ordering::Relaxed);
                tracing::info!(open = next_open, vk, "settings menu toggled");
                self.note.clear();
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            match vk {
                VK_UP => self.at = (self.at + total - 1) % total,
                VK_DOWN => self.at = (self.at + 1) % total,
                VK_LEFT if self.at < ITEMS.len() => self.change(self.at, -1),
                VK_RIGHT if self.at < ITEMS.len() => self.change(self.at, 1),
                VK_RETURN if self.at < ITEMS.len() => self.change(self.at, 1),
                VK_RETURN => match self.at - ITEMS.len() {
                    0 => {
                        if self.save() {
                            self.restart();
                        }
                    }
                    1 => {
                        self.save();
                    }
                    2 => self.reset(),
                    _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
                },
                _ => {}
            }
            self.changed = true;
        }
    }

    pub(super) fn draw(
        &mut self,
        host: &Host,
        list: &HostList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
    ) {
        if self.failed {
            return;
        }
        let open = Self::open();
        let line = if open { None } else { fps_line() };
        if !open && line.is_none() {
            return;
        }
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let scale = (height / 540).max(1);
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        if self.painted != line {
            self.painted = line.clone();
            self.changed = true;
        }
        let lines = if self.changed {
            Some(line.as_ref().map_or_else(|| self.lines(), |l| vec![l.clone()]))
        } else {
            None
        };
        let Some(buffers) = &mut self.buffers else { return };
        if let Some(lines) = lines {
            self.changed = false;
            buffers.write(&lines);
        }
        let (w, h) = match &line {
            Some(l) => ((l.len() as u32 * CELL.0 + 2 * RIM) * scale, (CELL.1 + 2 * RIM) * scale),
            None => size(scale),
        };
        let (x, y) = if line.is_some() {
            (24u32.min(width.saturating_sub(1)), 12u32.min(height.saturating_sub(1)))
        } else {
            ((width.saturating_sub(w.min(width))) / 2, (height.saturating_sub(h.min(height))) / 2)
        };
        let (w, h) = (w.min(width.saturating_sub(x)), h.min(height.saturating_sub(y)));
        let list = &list.list;
        // SAFETY: an open copy list and live resources; `part` lies inside both.
        unsafe {
            if std::mem::take(&mut buffers.fresh) {
                if std::mem::replace(&mut buffers.used, true) {
                    list.ResourceBarrier(&[transition(
                        &buffers.card,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                    )]);
                }
                list.CopyResource(&buffers.card, &buffers.uploads[buffers.turn].0);
                list.ResourceBarrier(&[transition(
                    &buffers.card,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffers.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: format,
                            Width: size(scale).0,
                            Height: size(scale).1,
                            Depth: 1,
                            RowPitch: buffers.pitch,
                        },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_fits_and_has_glyphs() {
        let mut menu = Menu {
            values: ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect(),
            started: Vec::new(),
            at: 0,
            note: String::new(),
            changed: false,
            painted: None,
            buffers: None,
            failed: false,
        };
        menu.started = menu.values.clone();
        for at in 0..ITEMS.len() + ACTIONS.len() {
            menu.at = at;
            for line in menu.lines() {
                assert!(line.len() <= COLUMNS as usize, "too wide: {line}");
                for c in line.bytes() {
                    assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "missing glyph in `{line}`: {}", c as char);
                }
            }
        }
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = Menu {
            values: ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect(),
            started: Vec::new(),
            at: 0,
            note: String::new(),
            changed: false,
            painted: None,
            buffers: None,
            failed: false,
        };
        menu.started = menu.values.clone();
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }
}
