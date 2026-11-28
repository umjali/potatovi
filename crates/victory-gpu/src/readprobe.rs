//! Diagnostics (local, 2026-11-27): how much of what shaders wrote and the
//! relay put into title memory is touched by anyone before the next landing
//! (`VICTORY_READ_PROBE=1`; diagnostics builds only).
//!
//! The question behind it: the relay fetches every piece a submission's
//! shaders changed and puts it into title memory (`crate::land`), some 36 MB
//! a frame more with the ray tracing on, because nothing says whether the
//! title's processor reads them. If it reads little of it, the pieces could
//! be put in only when it does (read on demand).
//!
//! How: the 4 KiB pages of the 64 KiB blocks landed in are given the
//! system's one-shot guard (`PAGE_GUARD`) when a landing is done; the first
//! access to each raises a guard-page exception, which is counted here (by
//! whether the code that touched it is ours, `victory.exe`, or the title's)
//! and let go on (the system has taken the guard off that page). A block is
//! counted once a round. A protection change of the write guards in between
//! takes the probe's guard off, so the counts are a lower bound of touches.
//! shortcut: a kernel call that reads or writes a guarded page fails; this is
//! for measuring runs only.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

const BLOCK: usize = 64 << 10;
const PAGE: usize = 4096;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_READ_PROBE").is_some_and(|v| v == "1"))
}

/// Blocks landed in since the last arming.
static PENDING: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// Blocks armed, and whether touched since (0 no, 1 by us, 2 by the title).
static ARMED: Mutex<Option<HashMap<usize, u8>>> = Mutex::new(None);
/// Since the last line: blocks armed, touched by the title, touched by us,
/// re-armed while still untouched (never read before the next landing).
static STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Shaders' bytes went into title memory at `[at, at + len)`.
pub(crate) fn landed(at: usize, len: usize) {
    if !on() || len == 0 {
        return;
    }
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    p.extend(at / BLOCK..=(at + len - 1) / BLOCK);
}

/// A landing is done: its blocks get the guard.
pub(crate) fn arm() {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualProtect, VirtualQuery,
    };
    if !on() {
        return;
    }
    let mut blocks = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    if blocks.is_empty() {
        return say();
    }
    blocks.sort_unstable();
    blocks.dedup();
    let mut armed = ARMED.lock().unwrap_or_else(|e| e.into_inner());
    let armed = armed.get_or_insert_with(HashMap::new);
    for block in blocks {
        if armed.insert(block, 0) == Some(0) {
            STATS[3].fetch_add(1, Relaxed);
        }
        STATS[0].fetch_add(1, Relaxed);
        let mut page = block * BLOCK;
        while page < (block + 1) * BLOCK {
            // SAFETY: plain data filled in by the query.
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: a valid out pointer of the right size.
            if unsafe { VirtualQuery(page as *const _, &mut info, size_of_val(&info)) } == 0 {
                break;
            }
            let end = (info.BaseAddress as usize + info.RegionSize).min((block + 1) * BLOCK);
            if info.State == MEM_COMMIT && info.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0 && info.Protect != 0 {
                let mut old = 0;
                // SAFETY: committed title memory; only the guard bit is added.
                unsafe { VirtualProtect(page as *const _, end - page, info.Protect | PAGE_GUARD, &mut old) };
            }
            page = end.max(page + PAGE);
        }
    }
    say();
}

/// A guard-page exception at `at` raised by code at `pc`: whether it was one
/// of the probe's (then the caller lets the access go on).
pub(crate) fn hit(at: usize, pc: usize) -> bool {
    if !on() {
        return false;
    }
    let block = at / BLOCK;
    let mut armed = ARMED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(state) = armed.as_mut().and_then(|a| a.get_mut(&block)) else {
        return false;
    };
    if *state == 0 {
        let title = !ours(pc);
        *state = if title { 2 } else { 1 };
        STATS[if title { 1 } else { 2 }].fetch_add(1, Relaxed);
    }
    true
}

/// Whether `pc` lies in our own executable.
fn ours(pc: usize) -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::ProcessStatus::{GetModuleInformation, MODULEINFO};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    static RANGE: OnceLock<(usize, usize)> = OnceLock::new();
    let (from, to) = *RANGE.get_or_init(|| {
        // SAFETY: plain queries about our own module.
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let mut info: MODULEINFO = std::mem::zeroed();
            GetModuleInformation(GetCurrentProcess(), module, &mut info, size_of::<MODULEINFO>() as u32);
            (info.lpBaseOfDll as usize, info.lpBaseOfDll as usize + info.SizeOfImage as usize)
        }
    });
    (from..to).contains(&pc)
}

/// Every 5 s: what was armed and what of it was touched.
fn say() {
    static SINCE: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let at = *since.get_or_insert_with(std::time::Instant::now);
    if at.elapsed().as_secs() < 5 {
        return;
    }
    let s = at.elapsed().as_secs_f64();
    let n = |i: usize| STATS[i].swap(0, Relaxed) as f64 / s;
    let (armed, title, us, never) = (n(0), n(1), n(2), n(3));
    tracing::info!(
        "read probe (VICTORY_READ_PROBE), blocks of 64 KiB a second: landed in {armed:.0}; touched before the next landing by the title {title:.0} ({:.0}%), by us {us:.0}; landed in again untouched {never:.0}",
        if armed > 0.0 { 100.0 * title / armed } else { 0.0 }
    );
    *since = Some(std::time::Instant::now());
}
