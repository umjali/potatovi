//! Landing on demand (local, 2026-11-27; `VICTORY_LAND_ON_DEMAND=1`, off by
//! default): what shaders wrote to a copy in the card's memory goes into
//! title memory only when someone touches it.
//!
//! Why: a probe (`crate::readprobe`) counted, in the house of the open
//! world, 8,000-10,000 blocks of 64 KiB a second landed into title memory
//! by the relay, of which the title touched about 1% before the next
//! landing; the rest was written over again untouched. Landing is most of
//! the relay's work (some 87 ms a frame on all threads).
//!
//! How: where a piece would be merged into title memory through a view of
//! our own of its pages (`crate::land`, `VICTORY_LAND_BESIDE`), only the
//! copy's CPU side (`held`) takes the card's bytes, and the runs of dwords
//! that changed are noted here for the piece's 64 KiB block. The block's
//! title views (the title's address and every other view of its pages,
//! `crate::inplace::shown_elsewhere`) are made inaccessible. The first
//! access by any thread in user mode faults ([`fault`], from the guards'
//! handler in `crate::watch`): the noted runs are copied from `held` into
//! title memory through our view, noted as a landing (the journal, as
//! `crate::watch::landed_beside` does for an ordinary one), the views get
//! their protection back, and the access goes on. A later landing of a
//! block still pending only adds runs (`held` keeps the newest bytes).
//!
//! What the kernel touches does not fault into the handler: the callers that
//! hand title memory to it ([`land_range`]) land first, as do the guards
//! before they change a block's protection, and a change of mapping.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use crate::shadow::Shadow;

const BLOCK: usize = 64 << 10;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_LAND_ON_DEMAND").is_some_and(|v| v == "1");
        if on {
            tracing::info!("landing on demand (VICTORY_LAND_ON_DEMAND=1): what shaders wrote goes into title memory when it is touched");
        }
        on
    })
}

/// The bytes of a pending block one copy holds: a bit per byte of the
/// block, and where the block's first byte would be in the copy's CPU side
/// (only marked bytes are read there). A landing of the same block again
/// sets bits, it adds nothing (a list of runs grew without end: 30 GB).
struct Held {
    copy: Arc<Shadow>,
    base: usize,
    marks: Box<[u64; BLOCK / 64]>,
}

/// A pending block: what each copy holds of it, in the order they were
/// noted, and the regions made inaccessible with their protection before.
#[derive(Default)]
struct Block {
    /// The block's title address.
    start: usize,
    held: Vec<Held>,
    closed: Vec<(usize, usize, u32)>,
}

struct State {
    blocks: HashMap<usize, Block>,
    /// Blocks of other views, to the block they show.
    alias: HashMap<usize, usize>,
    /// Blocks landed lately: a thread that faulted on one while another
    /// landed it goes on once the address can be used again.
    recent: HashSet<usize>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Pending blocks (a fault is looked into only while there are any).
static PENDING: AtomicUsize = AtomicUsize::new(0);
/// Since the last line: blocks deferred, landed by a fault, landed by a
/// caller (kernel, guards, mapping), runs noted.
static STATS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The runs `runs` (title address, bytes, address in `copy`'s CPU side) of
/// one 64 KiB block were taken into `copy`'s CPU side and not into title
/// memory: they wait there until the block is touched.
pub(crate) fn defer(block: usize, runs: &[(usize, usize, usize)], copy: &Arc<Shadow>) {
    if runs.is_empty() {
        return;
    }
    let mut guard = state();
    let s = guard.get_or_insert_with(|| State { blocks: HashMap::new(), alias: HashMap::new(), recent: HashSet::new() });
    let entry = s.blocks.entry(block).or_default();
    if entry.closed.is_empty() && entry.held.is_empty() {
        // New: the title's views of it are closed.
        let mut closed = close(block * BLOCK, BLOCK);
        for (at, others) in crate::inplace::shown_elsewhere(block * BLOCK, (block + 1) * BLOCK) {
            let _ = at;
            for other in others {
                closed.extend(close(other, BLOCK));
                s.alias.insert(other / BLOCK, block);
            }
        }
        entry.closed = closed;
        entry.start = block * BLOCK;
        PENDING.fetch_add(1, Relaxed);
        STATS[0].fetch_add(1, Relaxed);
    }
    let start = block * BLOCK;
    let i = match entry.held.iter().position(|h| Arc::ptr_eq(&h.copy, copy)) {
        Some(i) => i,
        None => {
            let (title, _, held) = runs[0];
            entry.held.push(Held { copy: copy.clone(), base: held.wrapping_sub(title - start), marks: Box::new([0; BLOCK / 64]) });
            entry.held.len() - 1
        }
    };
    let marks = &mut entry.held[i].marks;
    for &(title, len, _) in runs {
        for b in title - start..(title - start + len).min(BLOCK) {
            marks[b / 64] |= 1 << (b % 64);
        }
    }
    // Nothing of the block could be closed (not mapped at the title's
    // address, or a protection that is not ours to change): a read of it
    // would not fault, so it lands now, as without the switch.
    if entry.closed.is_empty() {
        if let Some(now) = s.blocks.remove(&block) {
            PENDING.fetch_sub(1, Relaxed);
            s.alias.retain(|_, b| *b != block);
            land(now);
            STATS[2].fetch_add(1, Relaxed);
        }
    }
    STATS[3].fetch_add(runs.len(), Relaxed);
    drop(guard);
    say();
}

/// Makes the committed regions of `[at, at + len)` inaccessible; returns
/// them with their protection before.
fn close(at: usize, len: usize) -> Vec<(usize, usize, u32)> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_NOACCESS, VirtualProtect, VirtualQuery,
    };
    let (mut p, end, mut closed) = (at, at + len, Vec::new());
    while p < end {
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        if unsafe { VirtualQuery(p as *const _, &mut info, size_of_val(&info)) } == 0 {
            break;
        }
        let region_end = (info.BaseAddress as usize + info.RegionSize).min(end);
        if info.State == MEM_COMMIT && info.Protect != 0 && info.Protect != PAGE_NOACCESS {
            let mut old = 0;
            // SAFETY: committed title memory; only its protection changes.
            if unsafe { VirtualProtect(p as *const _, region_end - p, PAGE_NOACCESS, &mut old) } != 0 {
                closed.push((p, region_end - p, old));
            }
        }
        p = region_end.max(p + 4096);
    }
    closed
}

/// Lands a pending block, taken out of the state (with the state's lock
/// held: a thread that faults on it meanwhile waits, then goes on).
fn land(block: Block) {
    use windows_sys::Win32::System::Memory::VirtualProtect;
    let mut pages: Vec<usize> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let start = block.start;
    let mut opened = false;
    for held in &block.held {
        // The marked bytes, as runs.
        let runs = marked_runs(&held.marks[..]);
        for (off, len) in runs {
            let title = start + off;
            // Through our view of the pages, which stays writable; without
            // one (the mapping changed), the title's address, opened.
            let into = match crate::inplace::beside(title, len) {
                Some(into) => {
                    pages.extend(title / 4096..=(title + len - 1) / 4096);
                    spans.push((title, len));
                    into
                }
                None => {
                    if !opened {
                        reopen(&block.closed);
                        opened = true;
                    }
                    title
                }
            };
            // SAFETY: marked bytes of the block, which the landing took into
            // the copy's CPU side (kept alive by `held.copy`) at `base + off`.
            unsafe { std::ptr::copy_nonoverlapping(held.base.wrapping_add(off) as *const u8, into as *mut u8, len) };
        }
    }
    if !spans.is_empty() {
        pages.sort_unstable();
        pages.dedup();
        let _ = crate::watch::landed_beside(&pages, &spans);
    }
    // (Again for the ones written through our view: back as they were.)
    for &(at, len, old) in &block.closed {
        let mut was = 0;
        // SAFETY: regions closed by `close`.
        unsafe { VirtualProtect(at as *const _, len, old, &mut was) };
    }
}

/// The runs of set bits of `marks` (bit `b` of word `b / 64` is byte `b`), as
/// `(first, length)` in order. Local (2026-11-28): a word at a time; it went
/// bit by bit, up to 65,536 steps a block, inside the title's page mappings
/// (`XMemMapPhysicalPages`), which the title calls holding a lock its other
/// threads spin on.
fn marked_runs(marks: &[u64]) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (w, &word) in marks.iter().enumerate() {
        let mut bits = word;
        let mut at = 0u32;
        while bits != 0 {
            let skip = bits.trailing_zeros();
            bits = bits.checked_shr(skip).unwrap_or(0);
            at += skip;
            let ones = bits.trailing_ones();
            let from = w * 64 + at as usize;
            match runs.last_mut() {
                Some(last) if last.0 + last.1 == from => last.1 += ones as usize,
                _ => runs.push((from, ones as usize)),
            }
            bits = bits.checked_shr(ones).unwrap_or(0);
            at += ones;
        }
    }
    runs
}

fn reopen(closed: &[(usize, usize, u32)]) {
    use windows_sys::Win32::System::Memory::VirtualProtect;
    for &(at, len, old) in closed {
        let mut was = 0;
        // SAFETY: regions closed by `close`.
        unsafe { VirtualProtect(at as *const _, len, old, &mut was) };
    }
}

/// From the guards' handler: an access violation at `at`. Whether it was a
/// pending block's (landed now, or by another thread meanwhile): then the
/// access goes on.
pub(crate) fn fault(at: usize) -> bool {
    if !on() || PENDING.load(Relaxed) == 0 && !recently(at / BLOCK) {
        return false;
    }
    let block = at / BLOCK;
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };
    let primary = s.alias.get(&block).copied().unwrap_or(block);
    match s.blocks.remove(&primary) {
        Some(pending) => {
            PENDING.fetch_sub(1, Relaxed);
            s.alias.retain(|_, b| *b != primary);
            s.recent.insert(primary);
            s.recent.insert(block);
            land(pending);
            STATS[1].fetch_add(1, Relaxed);
            true
        }
        // Landed by another thread while this one waited for the lock.
        None => s.recent.contains(&block) && usable(at),
    }
}

fn recently(block: usize) -> bool {
    state().as_ref().is_some_and(|s| s.recent.contains(&block))
}

/// Whether `at` can be read now.
fn usable(at: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery};
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    if unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) } == 0 {
        return false;
    }
    info.Protect != 0 && info.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
}

/// Lands every pending block of `[at, at + len)` (its title address or
/// another view): before the kernel touches it, before the guards change a
/// block's protection, before a mapping there changes.
pub(crate) fn land_range(at: usize, len: usize) {
    if !on() || PENDING.load(Relaxed) == 0 || len == 0 {
        return;
    }
    let (first, last) = (at / BLOCK, (at + len - 1) / BLOCK);
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return;
    };
    for block in first..=last {
        let primary = s.alias.get(&block).copied().unwrap_or(block);
        if let Some(pending) = s.blocks.remove(&primary) {
            PENDING.fetch_sub(1, Relaxed);
            s.alias.retain(|_, b| *b != primary);
            land(pending);
            STATS[2].fetch_add(1, Relaxed);
        }
    }
}

/// Every 5 s, and the recent blocks forgotten.
fn say() {
    static SINCE: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let at = *since.get_or_insert_with(std::time::Instant::now);
    if at.elapsed().as_secs() < 5 {
        return;
    }
    let s = at.elapsed().as_secs_f64();
    let n = |i: usize| STATS[i].swap(0, Relaxed) as f64 / s;
    let (deferred, by_fault, by_caller, runs) = (n(0), n(1), n(2), n(3));
    // Of the pending blocks, how many have their title view closed (a block
    // nothing could be closed of would be read stale without a fault).
    let (pending, open) = state().as_ref().map_or((0, 0), |s| (s.blocks.len(), s.blocks.values().filter(|b| b.closed.is_empty()).count()));
    tracing::info!(
        "landing on demand, a second: {deferred:.0} blocks deferred ({runs:.0} runs), landed when touched {by_fault:.0}, landed for the kernel, the guards or a mapping {by_caller:.0}; pending now {pending}, of them {open} with nothing closed"
    );
    *since = Some(std::time::Instant::now());
    if let Some(s) = state().as_mut() {
        s.recent.clear();
    }
}

#[cfg(test)]
mod runs_tests {
    use super::marked_runs;

    /// Same runs as reading the bits one at a time, across words too.
    #[test]
    fn runs_of_marked_bytes() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        for round in 0..300 {
            let mut marks = vec![0u64; 16];
            for m in marks.iter_mut() {
                seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
                *m = match round % 4 { 0 => seed, 1 => seed & (seed >> 3), 2 => u64::MAX, _ => seed & 0xff00 };
            }
            let mut slow: Vec<(usize, usize)> = Vec::new();
            let mut b = 0;
            while b < 16 * 64 {
                if marks[b / 64] >> (b % 64) & 1 == 0 { b += 1; continue; }
                let from = b;
                while b < 16 * 64 && marks[b / 64] >> (b % 64) & 1 == 1 { b += 1; }
                slow.push((from, b - from));
            }
            assert_eq!(marked_runs(&marks), slow, "round {round}");
        }
    }
}
