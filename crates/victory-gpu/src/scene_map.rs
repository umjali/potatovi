//! Lock-free on-screen resource visibility & priority mapper (`SceneMap`).
//!
//! Tracks in O(1) per draw call which bindless descriptor slots and title
//! texture resources are actively referenced by what is on the player's screen
//! right now, classifying them into three clear priority tiers:
//!
//! - **Tier 0 (`OnScreen`):** touched by a draw call (`Table`, `RootIndexedView`,
//!   or `readable`) within the last [`ON_SCREEN_FRAMES`] frames (default 8).
//!   Gets **absolute top priority** in `TextureQueue::due()` and is **100%
//!   immune** to bindless LRU / idle eviction.
//! - **Tier 1 (`Near`):** touched within [`NEAR_FRAMES`] frames (default 120) or
//!   recently streamed by the title. Normal upload priority; evicted only after
//!   Tier 2 is drained.
//! - **Tier 2 (`OffScreen`):** untouched for `> NEAR_FRAMES` frames. Lowest
//!   upload priority and **first in line** for eviction to keep VRAM clean for
//!   the player's active view.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// Maximum bindless descriptor slot index tracked in the flat atomic table
/// (covers NVIDIA's 1,000,000-view heap with ~4 MiB of static RAM and O(1)
/// lock-free reads/writes on every draw call).
const MAX_SLOTS: usize = 1 << 20; // 1,048,576 slots (~4 MiB)

/// Frames a slot/resource stays classified as **Tier 0 (On-Screen)** after its
/// last draw reference.
pub(crate) const ON_SCREEN_FRAMES: u32 = 8;

/// Frames a slot/resource stays classified as **Tier 1 (Near)** before dropping
/// to **Tier 2 (Off-Screen / evictable first)**.
pub(crate) const NEAR_FRAMES: u32 = 120;

/// Priority tier assigned by [`SceneMap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    /// Actively drawn on the player's screen right now (highest priority, never evicted).
    OnScreen = 0,
    /// Recently visible / active neighborhood.
    Near = 1,
    /// Off-screen / previous region (lowest upload priority, evicted first).
    OffScreen = 2,
}

/// Flat lock-free table mapping `bindless_slot -> last_drawn_frame (u32)`.
/// Allocated lazily on first touch so unit tests pay zero RAM if unused.
static SLOT_FRAME: std::sync::OnceLock<Box<[AtomicU32]>> = std::sync::OnceLock::new();

/// Counters for telemetry: `[tier0_touches, tier0_promoted_in_queue, tier0_eviction_shields]`.
static STATS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn table() -> &'static [AtomicU32] {
    SLOT_FRAME.get_or_init(|| {
        let mut v = Vec::with_capacity(MAX_SLOTS);
        v.resize_with(MAX_SLOTS, || AtomicU32::new(0));
        v.into_boxed_slice()
    })
}

/// Marks bindless descriptor slot `index` as actively referenced by a draw call
/// on the current frame (`O(1)`, single relaxed atomic store, ~1 ns).
#[inline]
pub(crate) fn touch_slot(index: u32, frame: u64) {
    let i = index as usize;
    if i >= MAX_SLOTS {
        return;
    }
    let f = (frame as u32).max(1);
    let cell = &table()[i];
    if cell.load(Relaxed) != f {
        cell.store(f, Relaxed);
        STATS[0].fetch_add(1, Relaxed);
    }
}

/// Returns the last frame in which bindless slot `index` was drawn on screen
/// (`0` if never observed directly by a draw).
#[inline]
pub(crate) fn slot_last_frame(index: u32) -> u32 {
    let i = index as usize;
    if i >= MAX_SLOTS {
        return 0;
    }
    SLOT_FRAME.get().map_or(0, |t| t[i].load(Relaxed))
}

/// Classifies bindless slot `index` into [`Tier::OnScreen`], [`Tier::Near`], or
/// [`Tier::OffScreen`] relative to `frame`.
#[inline]
pub(crate) fn slot_tier(index: u32, frame: u64) -> Tier {
    let seen = slot_last_frame(index);
    classify(seen, frame as u32)
}

/// Pure tier classification helper (unit-tested).
#[inline]
pub(crate) fn classify(seen_frame: u32, now_frame: u32) -> Tier {
    if seen_frame == 0 {
        return Tier::OffScreen;
    }
    let age = now_frame.saturating_sub(seen_frame);
    if age <= ON_SCREEN_FRAMES {
        Tier::OnScreen
    } else if age <= NEAR_FRAMES {
        Tier::Near
    } else {
        Tier::OffScreen
    }
}

/// Returns `true` if bindless slot `index` is currently protected (Tier 0
/// on-screen) and must NOT be evicted.
#[inline]
pub(crate) fn is_slot_protected(index: u32, frame: u64) -> bool {
    let on_screen = slot_tier(index, frame) == Tier::OnScreen;
    if on_screen {
        STATS[2].fetch_add(1, Relaxed);
    }
    on_screen
}

/// Records how many Tier-0 on-screen slots were promoted ahead of the queue.
#[inline]
pub(crate) fn note_promoted(n: u64) {
    if n > 0 {
        STATS[1].fetch_add(n, Relaxed);
    }
}

/// Computes a fast live snapshot of tracked slots across tiers for telemetry:
/// `(on_screen_slots, near_slots, off_screen_seen_slots, promoted_total, shielded_total)`.
pub(crate) fn census(frame: u64) -> (u64, u64, u64, u64, u64) {
    let Some(t) = SLOT_FRAME.get() else {
        return (0, 0, 0, 0, 0);
    };
    let now = frame as u32;
    let (mut t0, mut t1, mut t2) = (0u64, 0u64, 0u64);
    for cell in t.iter() {
        let seen = cell.load(Relaxed);
        if seen == 0 {
            continue;
        }
        match classify(seen, now) {
            Tier::OnScreen => t0 += 1,
            Tier::Near => t1 += 1,
            Tier::OffScreen => t2 += 1,
        }
    }
    (t0, t1, t2, STATS[1].load(Relaxed), STATS[2].load(Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_on_screen_near_and_off_screen_tiers() {
        assert_eq!(classify(0, 100), Tier::OffScreen);
        assert_eq!(classify(100, 100), Tier::OnScreen);
        assert_eq!(classify(92, 100), Tier::OnScreen);
        assert_eq!(classify(91, 100), Tier::Near);
        assert_eq!(classify(1, 121), Tier::Near);
        assert_eq!(classify(1, 122), Tier::OffScreen);
    }

    #[test]
    fn touch_and_protect_work_lock_free() {
        touch_slot(12345, 500);
        assert_eq!(slot_last_frame(12345), 500);
        assert_eq!(slot_tier(12345, 504), Tier::OnScreen);
        assert!(is_slot_protected(12345, 504));
        assert_eq!(slot_tier(12345, 550), Tier::Near);
        assert!(!is_slot_protected(12345, 550));
        assert_eq!(slot_tier(12345, 700), Tier::OffScreen);
    }
}
