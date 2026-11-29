//! Host memory for the textures the title fills, and for their staging
//! buffers, cut from blocks made once.
//!
//! Each such texture had an allocation of its own and its staging buffer
//! another. On an RX 7900 XTX an allocation takes about 310 microseconds
//! whatever its size, on one thread (`texture::allocation_costs`), and a
//! texture cut from a block 6: the pass that makes the textures shaders
//! pick by index (`draw.rs` `heap_textures`) got through 350-500 of the
//! 24,000 queued when the world loads in each of its 250 ms turns, some
//! forty seconds of a world without its textures.
//! `VICTORY_TEXTURE_POOL=0` makes every one an allocation of its own again.
//!
//! A piece given back is used again only two seconds later (nothing the card
//! was told before that is still running: Windows resets a card that takes
//! that long over one submission), and by then no list names it (the owners' rule, as for allocations of their own): a
//! texture's piece comes back when the last reference to the host texture
//! goes (an object of ours the texture holds says so), a staging buffer's
//! when the last list that recorded its copy is reset.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// Bytes of a texture VRAM block by default (64 MiB); `VICTORY_TEXTURE_BLOCK_MB`
/// may set a smaller power of two (16 or 32) on <= 6 GiB GPUs so evicted
/// textures actually empty blocks and return VRAM to D3D12 instead of leaving
/// ~680 MiB of fragmented holes.
const BLOCK: u64 = 64 << 20;
/// Bytes of a staging upload block (Shared GPU Memory): 16 MiB instead of 64 MiB
/// so ~48 MiB of live texture uploads pin ~64-96 MiB instead of 384-640 MiB.
const STAGING_BLOCK: u64 = 16 << 20;

fn texture_block_bytes() -> u64 {
    static BYTES: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BYTES.get_or_init(|| {
        match std::env::var("VICTORY_TEXTURE_BLOCK_MB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
        {
            Some(mb) if mb.is_power_of_two() && (16..=64).contains(&mb) => mb << 20,
            _ => BLOCK,
        }
    })
}
/// Bytes of a small-texture VRAM block (4 MiB) for textures `<= SMALL_TEXTURE_MAX`.
/// Keeps the ~85% small textures (<= 256 KiB) out of 16 MiB blocks so single
/// persistent icons/mips never trap 15+ MiB of dead VRAM holes, and evicted
/// small textures empty whole 4 MiB heaps 4x faster.
const SMALL_TEXTURE_BLOCK: u64 = 4 << 20;
/// Largest texture allocation (bytes) routed to `SMALL_TEXTURES`.
const SMALL_TEXTURE_MAX: u64 = 256 << 10;

fn texture_split() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TEXTURE_SPLIT").is_none_or(|v| v != "0"))
}

/// Blocks with nothing in them that are kept under memory pressure (1 = 16 MiB).
const SPARE: usize = 1;
/// Empty small-texture blocks kept under memory pressure (1 = 4 MiB).
const SMALL_SPARE: usize = 1;
/// Empty small-texture blocks kept with headroom (2 = 8 MiB).
const SMALL_SPARE_KEPT: usize = 2;
/// Empty staging blocks kept under memory pressure (1 = 16 MiB of Shared GPU Memory).
const STAGING_SPARE: usize = 1;
/// The same while the card has room ([`room`]): 4 GiB of them on >6 GiB cards.
const SPARE_KEPT: usize = 64;
/// Empty texture blocks kept on <=6 GiB VRAM cards (1 = 16 MiB).
const SPARE_KEPT_SMALL_VRAM: usize = 1;
/// The same of blocks of staging buffers, which are the PC's memory: run
/// crash-1 held 5.2 GB of them.
const STAGING_KEPT: usize = 8;
/// Empty staging blocks kept on <=6 GiB VRAM cards (2 = 128 MiB).
const STAGING_KEPT_SMALL_VRAM: usize = 2;
/// How many empty texture blocks are kept now.
static SPARES: AtomicUsize = AtomicUsize::new(SPARE);
/// How many empty small-texture blocks are kept now.
static SMALL_SPARES: AtomicUsize = AtomicUsize::new(SMALL_SPARE);
/// How many empty staging blocks (Shared GPU Memory) are kept now.
static STAGING_SPARES: AtomicUsize = AtomicUsize::new(STAGING_SPARE);

/// Sets how many empty blocks stay, by the card's VRAM and WDDM Shared GPU
/// Memory usage, and immediately reclaims any rested empty blocks past the
/// new limit so 6 GB VRAM / 16 GB RAM GPUs never hoard 640-862 MB of idle
/// blocks. Asked once a second.
pub(crate) fn room(memory: Option<[u64; 4]>) {
    let pressure = crate::residency::pressured();
    let keep = crate::host::keep_freed() && !pressure;
    let tex_spares = spares(memory, keep);
    let small_spares = if tex_spares > SPARE { SMALL_SPARE_KEPT } else { SMALL_SPARE };
    let stg_spares = if crate::residency::critical_commit() {
        0
    } else if pressure {
        staging_spares(memory, false).min(1)
    } else {
        staging_spares(memory, keep)
    };
    SPARES.store(tex_spares, Ordering::Relaxed);
    SMALL_SPARES.store(small_spares, Ordering::Relaxed);
    STAGING_SPARES.store(stg_spares, Ordering::Relaxed);
    let t = now();
    lock(&TEXTURES).rested_with(t, tex_spares);
    lock(&SMALL_TEXTURES).rested_with(t, small_spares);
    lock(&STAGING).rested_with(t, stg_spares);
}

fn spares(memory: Option<[u64; 4]>, keep: bool) -> usize {
    const SMALL_VRAM: u64 = 6 << 30;
    match memory {
        Some([budget, used, shared_budget, shared_used])
            if keep
                && u128::from(used) * 100 < u128::from(budget) * 85
                && (shared_budget == 0 || u128::from(shared_used) * 100 < u128::from(shared_budget) * 70) =>
        {
            if budget <= SMALL_VRAM { SPARE_KEPT_SMALL_VRAM } else { SPARE_KEPT }
        }
        _ => SPARE,
    }
}

fn staging_spares(memory: Option<[u64; 4]>, keep: bool) -> usize {
    const SMALL_VRAM: u64 = 6 << 30;
    match memory {
        Some([budget, used, shared_budget, shared_used])
            if keep
                && u128::from(used) * 100 < u128::from(budget) * 80
                && (shared_budget == 0 || u128::from(shared_used) * 100 < u128::from(shared_budget) * 65) =>
        {
            if budget <= SMALL_VRAM { STAGING_KEPT_SMALL_VRAM } else { STAGING_KEPT }
        }
        _ => STAGING_SPARE,
    }
}

/// Milliseconds until a piece given back is used again (1.0 s: safely past any
/// in-flight GPU work while returning freed 4 MiB / 16 MiB blocks 2.5x faster).
const REST: u64 = 1000;

fn now() -> u64 {
    crate::host::now_ms()
}

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TEXTURE_POOL").is_none_or(|v| v != "0"))
}

/// How many blocks of textures are made ahead, so that one has been there
/// for a while when its first piece is taken (`VICTORY_RIPE_BLOCKS`, 12;
/// 0: none, and new blocks are used at once, as before).
///
/// A page fault of lists already on the card, in a texture made the same
/// tenth of a second as the first piece of a block made for it, lost the
/// device in runs n08 and n11 (2026-11-25): the title gives a slot that
/// those lists read by index a new texture. Why the card does not have the
/// new block's addresses yet is not known (n11 waited for `MakeResident`;
/// `indirect::tests::new_blocks_under_readers` never loses it). A block that
/// every submission begun before its making has left behind ([`Ripe`]) has
/// no such lists: pieces are cut from those first.
fn ahead() -> usize {
    static AHEAD: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *AHEAD.get_or_init(|| std::env::var("VICTORY_RIPE_BLOCKS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(12))
}

/// Submissions begun and finished ([`crate::host::submissions`]), and how
/// many blocks to make ahead (0: every block is ripe at once).
#[derive(Clone, Copy)]
struct Ripe {
    started: u64,
    finished: u64,
    ahead: usize,
}

impl Ripe {
    const ALL: Ripe = Ripe { started: 0, finished: 0, ahead: 0 };

    fn now() -> Ripe {
        let (started, finished) = crate::host::submissions();
        // Not more than are kept ([`room`]): they would go and be made again.
        Ripe { started, finished, ahead: ahead().min(SPARES.load(Ordering::Relaxed)) }
    }

    fn is<B>(self, block: &Block<B>) -> bool {
        self.ahead == 0 || block.made <= self.finished
    }
}

/// Pieces cut from blocks that were not ripe, for want of a ripe one.
static UNRIPE: AtomicU64 = AtomicU64::new(0);

/// The free ranges of a block: start and length, never two that touch.
struct Ranges(BTreeMap<u64, u64>);

impl Ranges {
    fn new(size: u64) -> Ranges {
        Ranges(BTreeMap::from([(0, size)]))
    }

    /// The lowest place for `len` bytes at a multiple of `align`.
    fn take(&mut self, len: u64, align: u64) -> Option<u64> {
        let (start, size, at) = self.0.iter().find_map(|(&start, &size)| {
            let at = start.next_multiple_of(align);
            (at + len <= start + size).then_some((start, size, at))
        })?;
        self.0.remove(&start);
        if at > start {
            self.0.insert(start, at - start);
        }
        if at + len < start + size {
            self.0.insert(at + len, start + size - at - len);
        }
        Some(at)
    }

    fn give(&mut self, mut start: u64, mut len: u64) {
        if let Some((&before, &size)) = self.0.range(..start).next_back()
            && before + size == start
        {
            self.0.remove(&before);
            (start, len) = (before, len + size);
        }
        if let Some(size) = self.0.remove(&(start + len)) {
            len += size;
        }
        self.0.insert(start, len);
    }

    fn whole(&self, size: u64) -> bool {
        self.0.get(&0) == Some(&size)
    }
}

/// A part of a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    block: usize,
    start: u64,
    len: u64,
}

struct Block<B> {
    memory: B,
    free: Ranges,
    /// The end of the highest piece ever taken: above it the memory is as
    /// it was made (zeros).
    used_to: u64,
    /// The newest submission begun when it was made ([`Ripe`]).
    made: u64,
    /// When that was (ms).
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    since: u64,
}

struct Pool<B> {
    /// `None`: a block let go, its place to be used again.
    blocks: Vec<Option<Block<B>>>,
    /// Pieces given back, and when each may be used again.
    resting: VecDeque<(u64, Piece)>,
    /// The empty blocks it was last told to keep, and the most it keeps.
    spare: usize,
    most: usize,
    /// Bytes per block in this pool.
    block_size: u64,
    /// Atomic cap consulted by [`rested`].
    limit: &'static AtomicUsize,
    /// Prefer partially occupied blocks over empty ones (upload pool only).
    pack: bool,
}

impl<B: Clone> Pool<B> {
    #[cfg(test)]
    const fn new(most: usize) -> Pool<B> {
        Pool::with_limit(most, BLOCK, &SPARES)
    }

    const fn with_limit(most: usize, block_size: u64, limit: &'static AtomicUsize) -> Pool<B> {
        Pool { blocks: Vec::new(), resting: VecDeque::new(), spare: 0, most, block_size, limit, pack: false }
    }

    /// Resolved bytes per block (`0` means lazy `texture_block_bytes()`).
    fn bsize(&mut self) -> u64 {
        if self.block_size == 0 {
            self.block_size = texture_block_bytes();
        }
        self.block_size
    }

    /// A piece of `len` bytes and the memory it lies in, and whether that
    /// part was ever used before; `make` makes a block when none has room.
    fn take(&mut self, len: u64, align: u64, now: u64, make: impl FnMut() -> Option<B>) -> Option<(Piece, B, bool)> {
        self.take_ripe(len, align, now, Ripe::ALL, make)
    }

    /// The same from a block that is ripe, if one has room; `make` makes one
    /// ahead too, when few are empty.
    fn take_ripe(
        &mut self,
        len: u64,
        align: u64,
        now: u64,
        ripe: Ripe,
        mut make: impl FnMut() -> Option<B>,
    ) -> Option<(Piece, B, bool)> {
        let bsize = self.bsize();
        // With blocks made ahead, what would be an allocation of its own (and
        // new when the card first reads it) lies in one of those too.
        if len == 0 || len > if ripe.ahead > 0 { bsize } else { bsize / 2 } {
            return None;
        }
        self.rested(now);
        let mut found = None;
        for occupied_only in [true, false] {
            if occupied_only && !self.pack {
                continue;
            }
            for (i, block) in self.blocks.iter_mut().enumerate() {
                if let Some(block) = block
                    && ripe.is(block)
                    && (!occupied_only || !block.free.whole(bsize))
                    && let Some(start) = block.free.take(len, align)
                {
                    found = Some((i, start));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        if found.is_none() && ripe.ahead > 0 {
            // The one that has been there the longest.
            let mut unripe: Vec<(u64, usize)> =
                self.blocks.iter().enumerate().filter_map(|(i, b)| Some((b.as_ref()?.made, i))).collect();
            unripe.sort_unstable();
            found = unripe.into_iter().find_map(|(_, i)| Some((i, self.blocks[i].as_mut()?.free.take(len, align)?)));
        }
        let (i, start) = match found {
            Some(found) => found,
            None => {
                let i = self.add(make()?, ripe.started);
                (i, self.blocks[i].as_mut()?.free.take(len, align)?)
            }
        };
        if ripe.ahead > 0 {
            if !ripe.is(self.blocks[i].as_ref()?) {
                let n = UNRIPE.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_power_of_two() {
                    tracing::info!("textures cut from blocks made while lists ran that still run: {n}");
                }
            }
            let empty = self.blocks.iter().flatten().filter(|b| b.free.whole(bsize)).count();
            if empty < ripe.ahead
                && let Some(memory) = make()
            {
                self.add(memory, ripe.started);
            }
        }
        let block = self.blocks[i].as_mut()?;
        let again = start < block.used_to;
        block.used_to = block.used_to.max(start + len);
        Some((Piece { block: i, start, len }, block.memory.clone(), again))
    }

    fn add(&mut self, memory: B, made: u64) -> usize {
        let bsize = self.bsize();
        let i = match self.blocks.iter().position(Option::is_none) {
            Some(i) => i,
            None => {
                self.blocks.push(None);
                self.blocks.len() - 1
            }
        };
        self.blocks[i] = Some(Block { memory, free: Ranges::new(bsize), used_to: 0, made, since: crate::host::now_ms() });
        i
    }

    fn give(&mut self, piece: Piece, now: u64) {
        self.resting.push_back((now + REST, piece));
    }

    /// Makes the pieces that rested long enough free, and lets go of empty
    /// blocks past `limit` (clamped by `self.most`).
    fn rested_with(&mut self, now: u64, limit: usize) {
        let bsize = self.bsize();
        let mut any = false;
        while let Some(&(ready, piece)) = self.resting.front()
            && ready <= now
        {
            self.resting.pop_front();
            if let Some(block) = self.blocks[piece.block].as_mut() {
                block.free.give(piece.start, piece.len);
                any |= block.free.whole(bsize);
            }
        }
        // (Without a piece given back too, once there is less room.)
        let most = limit.min(self.most);
        if any || most < self.spare {
            self.spare = most;
            let mut spare = 0;
            for block in &mut self.blocks {
                if block.as_ref().is_some_and(|b| b.free.whole(bsize)) {
                    spare += 1;
                    if spare > most {
                        *block = None;
                    }
                }
            }
        }
    }

    /// Makes the pieces that rested long enough free, and lets go of empty
    /// blocks past `self.limit`.
    fn rested(&mut self, now: u64) {
        let limit = self.limit.load(Ordering::Relaxed);
        self.rested_with(now, limit);
    }

    fn blocks(&self) -> usize {
        self.blocks.iter().flatten().count()
    }
}

/// A mapped upload buffer's memory.
#[derive(Clone)]
struct Upload(ID3D12Resource, *mut u8);
// SAFETY: the mapping is written by the owners of its pieces, each its own.
unsafe impl Send for Upload {}

static TEXTURES: Mutex<Pool<ID3D12Heap>> = Mutex::new(Pool::with_limit(SPARE_KEPT, 0, &SPARES));
static SMALL_TEXTURES: Mutex<Pool<ID3D12Heap>> =
    Mutex::new(Pool::with_limit(SMALL_SPARE_KEPT, SMALL_TEXTURE_BLOCK, &SMALL_SPARES));
static STAGING: Mutex<Pool<Upload>> = Mutex::new(Pool::with_limit(STAGING_KEPT, STAGING_BLOCK, &STAGING_SPARES));

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bytes of the pieces textures hold now (both large and small texture pools).
static HELD: AtomicU64 = AtomicU64::new(0);

/// Bytes of the texture blocks no texture holds: the card's memory in use
/// by us that new textures take first.
pub(crate) fn texture_room() -> u64 {
    let total = texture_blocks_total_bytes();
    total.saturating_sub(HELD.load(Ordering::Relaxed))
}

/// Bytes of the card's memory in texture blocks (large + small size-class pools).
pub(crate) fn texture_blocks_total_bytes() -> u64 {
    let large = {
        let mut tex = lock(&TEXTURES);
        tex.blocks() as u64 * tex.bsize()
    };
    let small = {
        let mut sm = lock(&SMALL_TEXTURES);
        sm.blocks() as u64 * sm.bsize()
    };
    large + small
}

/// MiB held in the small (4 MiB) texture pool.
pub(crate) fn small_blocks_mb() -> u64 {
    let mut sm = lock(&SMALL_TEXTURES);
    (sm.blocks() as u64 * sm.bsize()) >> 20
}

/// MiB held in the large (16 MiB) texture pool.
pub(crate) fn large_blocks_mb() -> u64 {
    let mut tex = lock(&TEXTURES);
    (tex.blocks() as u64 * tex.bsize()) >> 20
}

/// For the memory line: blocks of textures and of staging buffers, in MiB.
#[cfg(feature = "diagnostics")]
pub(crate) fn memory() -> [u64; 2] {
    let tex_mb = texture_blocks_total_bytes() >> 20;
    [tex_mb, lock(&STAGING).blocks() as u64 * (STAGING_BLOCK >> 20)]
}

/// Part of a block of mapped upload memory, back in the pool when dropped.
pub(crate) struct StagingPiece(Piece);

impl Drop for StagingPiece {
    fn drop(&mut self) {
        lock(&STAGING).give(self.0, now());
    }
}

/// `bytes` of upload memory, all zeros: the buffer it lies in, where in
/// that buffer, and its mapping. `None`: not pooled.
pub(crate) fn staging(host: &crate::host::Host, bytes: u64) -> Option<(StagingPiece, ID3D12Resource, u64, *mut u8)> {
    if !on() {
        return None;
    }
    // Copies from a buffer begin at multiples of 512.
    let bytes = bytes.next_multiple_of(512);
    let mut staging = lock(&STAGING);
    static PACK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    staging.pack = *PACK.get_or_init(|| std::env::var_os("VICTORY_STAGING_PACK").is_some_and(|v| v == "1"));
    let (piece, memory, again) = staging.take(bytes, 512, now(), || {
        // Only gate speculative bindless prefetch on staging-pool growth
        // headroom; table-bound textures and decoration bakes are sampled
        // immediately and would otherwise read uninitialized/reused VRAM.
        let speculative = crate::texture::PICKING.get().is_some() && !crate::texture::BAKING.get();
        if speculative && !crate::residency::allow_staging_growth(false) {
            return None;
        }
        let (buffer, data) = host.upload_buffer(STAGING_BLOCK)?;
        crate::host::name(&buffer, || "staging of textures (a block)".into());
        Some(Upload(buffer, data))
    })?;
    drop(staging);
    let owned = StagingPiece(piece);
    // SAFETY: the piece lies in the block's mapping.
    let data = unsafe { memory.1.add(piece.start as usize) };
    if again {
        // What is not detiled into it (an unmapped texture) uploads zeros,
        // as from a buffer of its own.
        // SAFETY: the piece is ours alone.
        unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
    }
    Some((owned, memory.0, piece.start, data))
}

/// An object the host texture holds and releases when it goes: its piece
/// is free then.
#[repr(C)]
struct Reclaim {
    methods: &'static [*const (); 3],
    references: AtomicU32,
    piece: Piece,
    small: bool,
}

struct Methods([*const (); 3]);
// SAFETY: function addresses only.
unsafe impl Sync for Methods {}

static RECLAIM: Methods = Methods([query as *const (), add_ref as *const (), release as *const ()]);

unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    const E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002_u32 as i32);
    // SAFETY: COM's arguments.
    unsafe {
        if out.is_null() {
            return HRESULT(0x8000_4003_u32 as i32);
        }
        if iid.as_ref().is_some_and(|iid| *iid == IUnknown::IID) {
            add_ref(this);
            *out = this;
            return HRESULT(0);
        }
        *out = std::ptr::null_mut();
    }
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    // SAFETY: one of ours, alive while a reference to it is.
    unsafe { (*this.cast::<Reclaim>()).references.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    // SAFETY: as above; the last reference frees the box it was made as.
    unsafe {
        let left = (*this.cast::<Reclaim>()).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            let gone = Box::from_raw(this.cast::<Reclaim>());
            HELD.fetch_sub(gone.piece.len, Ordering::Relaxed);
            let pool = if gone.small { &SMALL_TEXTURES } else { &TEXTURES };
            lock(pool).give(gone.piece, now());
        }
        left
    }
}

/// Textures made in the last second ([`fresh`]), and when.
static RECENT: Mutex<VecDeque<(usize, u64)>> = Mutex::new(VecDeque::new());

/// Whether `texture` was made in a block in the last second.
pub(crate) fn fresh(texture: &ID3D12Resource) -> bool {
    let raw = texture.as_raw() as usize;
    let since = now().saturating_sub(1000);
    RECENT.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().take_while(|r| r.1 >= since).any(|r| r.0 == raw)
}

fn made_now(texture: &ID3D12Resource) {
    let now = now();
    let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    while recent.front().is_some_and(|r| r.1 + 1000 < now) {
        recent.pop_front();
    }
    recent.push_back((texture.as_raw() as usize, now));
}

/// Private-data key attached to every pooled (placed) texture.
const POOLED_KEY: GUID = GUID::from_u128(0x6f0e2f0c_5a59_4b1e_9a3f_7f4d2c9be713);

/// Whether `texture` was placed in a pooled heap (and thus may alias a freed
/// piece requiring an aliasing barrier before its first upload). Textures
/// that fell back to `CreateCommittedResource` (e.g. > `VICTORY_TEXTURE_BLOCK_MB`
/// on Series X) return `false` — D3D12 forbids aliasing barriers on committed
/// resources (error 528 / `E_INVALIDARG` on `Close`).
pub(crate) fn is_pooled(texture: &ID3D12Resource) -> bool {
    if !on() {
        return false;
    }
    let mut size = 0u32;
    // SAFETY: querying presence of our private-data key with a null output
    // pointer neither writes memory nor increments the stored COM refcount.
    unsafe { texture.GetPrivateData(&POOLED_KEY, &mut size, None).is_ok() }
}

/// Makes `texture` give `piece` back when the last reference to it goes.
fn give_back_with(texture: &ID3D12Resource, piece: Piece, small: bool) {
    let made = Box::into_raw(Box::new(Reclaim {
        methods: &RECLAIM.0,
        references: AtomicU32::new(1),
        piece,
        small,
    }));
    // SAFETY: a COM object of ours with one reference, which this takes and
    // drops at the end; the texture takes its own.
    unsafe {
        let object = IUnknown::from_raw(made.cast());
        if texture.SetPrivateDataInterface(&POOLED_KEY, &object).is_err() {
            // Never given back: the piece stays taken, nothing is reused
            // under a texture that may be alive.
            std::mem::forget(object);
        }
    }
}

/// Outcome of attempting to carve a texture out of a pooled VRAM block.
pub(crate) enum PoolOutcome {
    /// Placed inside an existing or newly created block.
    Made(ID3D12Resource),
    /// Existing blocks have no hole big enough AND creating a new VRAM block
    /// is forbidden by the VRAM ceiling (`allow_new_block == false`). Caller
    /// must defer softly without falling back to `CreateCommittedResource` and
    /// without permanently marking the texture refused.
    NoBudget,
    /// Texture does not belong in a pool (pool disabled, too large, or D3D12
    /// placement error) — caller may fall back to `CreateCommittedResource`.
    Fallback,
}

/// A texture of `desc` (no target, depth or unordered access) in a block.
/// When `allow_new_block` is `false`, only already-allocated free holes inside
/// existing blocks are used (zero net new VRAM); if none fits, returns
/// [`PoolOutcome::NoBudget`].
///
/// # Safety
/// `desc` is a valid description.
pub(crate) unsafe fn texture(
    device: &ID3D12Device,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
    allow_new_block: bool,
) -> PoolOutcome {
    if !on() {
        return PoolOutcome::Fallback;
    }
    // Small textures lie at multiples of 4 KiB where the host allows it
    // (the top mip is 64 KiB at most): 64 KiB each otherwise.
    // SAFETY: the caller's description.
    let mut d = unsafe { *desc };
    d.Alignment = u64::from(D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT);
    // SAFETY: plain queries.
    let mut info = unsafe { device.GetResourceAllocationInfo(0, &[d]) };
    if info.SizeInBytes == u64::MAX || info.Alignment != d.Alignment {
        d.Alignment = 0;
        info = unsafe { device.GetResourceAllocationInfo(0, &[d]) };
    }
    if info.SizeInBytes == u64::MAX {
        return PoolOutcome::Fallback;
    }
    let use_small = texture_split() && info.SizeInBytes <= SMALL_TEXTURE_MAX;
    let target_pool = if use_small { &SMALL_TEXTURES } else { &TEXTURES };
    let tex_block = if use_small { SMALL_TEXTURE_BLOCK } else { texture_block_bytes() };
    let ripe = Ripe::now();
    let max_fit = if ripe.ahead > 0 { tex_block } else { tex_block / 2 };
    if info.SizeInBytes == 0 || info.SizeInBytes > max_fit {
        return PoolOutcome::Fallback;
    }
    #[cfg_attr(not(feature = "diagnostics"), allow(unused_variables))]
    let Some((piece, heap, again)) = lock(target_pool).take_ripe(
        info.SizeInBytes,
        info.Alignment.max(1),
        now(),
        ripe,
        || {
            if !allow_new_block {
                return None;
            }
            let desc = D3D12_HEAP_DESC {
                SizeInBytes: tex_block,
                Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES | crate::host::not_resident(),
            };
            let mut heap: Option<ID3D12Heap> = None;
            // SAFETY: plain creation.
            if let Err(e) = unsafe { device.CreateHeap(&desc, &mut heap) } {
                crate::residency::allocation_error(&e);
                tracing::warn!(error = %e, "no block of texture memory");
            }
            if let Some(h) = &heap
                && let Err(e) = crate::host::resident(device, h).and_then(|()| crate::host::mapped(device))
            {
                tracing::warn!(error = %e, "a block of texture memory is not resident");
                return None;
            }
            heap
        },
    ) else {
        return if allow_new_block { PoolOutcome::Fallback } else { PoolOutcome::NoBudget };
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: the piece is no one else's; the heap lives while a piece of
    // it is taken.
    let result = unsafe { device.CreatePlacedResource(&heap, piece.start, &d, state, None, &mut made) };
    match (result, made) {
        (Ok(()), Some(made)) => {
            HELD.fetch_add(piece.len, Ordering::Relaxed);
            give_back_with(&made, piece, use_small);
            made_now(&made);
            #[cfg(feature = "diagnostics")]
            {
                crate::book::made(&made, || "a texture in a block".into());
                crate::book::block(&heap, &made, piece.start, tex_block);
                crate::book::note(made.as_raw() as usize, || {
                    let block = lock(target_pool).blocks.get(piece.block).and_then(Option::as_ref).map(|b| (b.made, b.since));
                    let (submission, since) = block.unwrap_or_default();
                    format!(
                        "; piece {:#x}+{:#x} of {} block {} {:#x} made {:.1} s before it at submission {submission}, used before: {again}, made at submissions {:?}",
                        piece.start,
                        piece.len,
                        if use_small { "small" } else { "large" },
                        piece.block,
                        heap.as_raw() as usize,
                        now().saturating_sub(since) as f64 / 1e3,
                        crate::host::submissions()
                    )
                });
            }
            PoolOutcome::Made(made)
        }
        _ => {
            lock(target_pool).give(piece, now());
            PoolOutcome::Fallback
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_cut_aligned_and_join_again() {
        let mut r = Ranges::new(1024);
        assert_eq!(r.take(100, 64), Some(0));
        assert_eq!(r.take(100, 64), Some(128));
        assert_eq!(r.take(28, 4), Some(100));
        assert_eq!(r.take(2000, 4), None);
        r.give(128, 100);
        r.give(0, 100);
        assert!(!r.whole(1024));
        r.give(100, 28);
        assert!(r.whole(1024));
    }

    #[test]
    fn empty_blocks_stay_while_the_card_has_room() {
        let gib = 1u64 << 30;
        // Large (> 6 GiB) VRAM card with headroom
        assert_eq!(spares(Some([10 * gib, 8 * gib, 16 * gib, 4 * gib]), true), SPARE_KEPT);
        assert_eq!(spares(Some([10 * gib, 9 * gib, 16 * gib, 4 * gib]), true), SPARE);
        // Shared GPU memory pressure >= 70% shrinks texture spares too
        assert_eq!(spares(Some([10 * gib, 4 * gib, 10 * gib, 7 * gib]), true), SPARE);
        // Small (<= 6 GiB) VRAM card stays capped to 2 blocks (128 MiB)
        assert_eq!(spares(Some([5 * gib, 3 * gib, 7 * gib, 3 * gib]), true), SPARE_KEPT_SMALL_VRAM);
        assert_eq!(staging_spares(Some([5 * gib, 3 * gib, 7 * gib, 3 * gib]), true), STAGING_KEPT_SMALL_VRAM);
        // Shared >= 65% shrinks staging spares to 1 block (64 MiB)
        assert_eq!(staging_spares(Some([5 * gib, 3 * gib, 10 * gib, 7 * gib]), true), STAGING_SPARE);
        assert_eq!(spares(Some([10 * gib, 1 * gib, 0, 0]), false), SPARE);
        assert_eq!(spares(None, true), SPARE);
    }

    #[test]
    fn pieces_never_overlap_and_rest_before_they_are_used_again() {
        let mut pool: Pool<u32> = Pool::new(SPARE);
        let made = std::cell::Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Some(made.get())
        };
        let mut taken: Vec<Piece> = Vec::new();
        for i in 0..500u64 {
            let (p, _, again) = pool.take(65536 * (1 + i % 7), 65536, 0, make).unwrap();
            assert!(!again);
            assert!(taken.iter().all(|q| q.block != p.block || p.start + p.len <= q.start || q.start + q.len <= p.start));
            taken.push(p);
        }
        let blocks = pool.blocks();
        assert!(blocks >= 2);
        // Given back at 10: not used again before 10 + REST.
        let first = taken[0];
        pool.give(first, 10);
        let (p, _, _) = pool.take(first.len, 65536, 10 + REST - 1, make).unwrap();
        assert_ne!((p.block, p.start), (first.block, first.start));
        let (q, _, again) = pool.take(first.len, 65536, 10 + REST, make).unwrap();
        assert_eq!((q.block, q.start, again), (first.block, first.start, true));
        // Everything back: the empty blocks past the spare ones go.
        for p in taken.drain(1..).chain([p, q]) {
            pool.give(p, 20);
        }
        pool.rested(20 + REST);
        assert_eq!(pool.blocks(), blocks.min(SPARE));
        // Too big for a block, and a block that cannot be made.
        assert!(pool.take(BLOCK, 65536, 30, make).is_none());
        let mut none: Pool<u32> = Pool::new(SPARE);
        assert!(none.take(65536, 65536, 0, || None).is_none());
    }

    #[test]
    fn pieces_come_from_blocks_older_than_the_lists_that_run() {
        let mut pool: Pool<u64> = Pool::new(SPARE_KEPT);
        let made = std::cell::Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Some(made.get())
        };
        let at = |started, finished| Ripe { started, finished, ahead: 2 };
        let take = |pool: &mut Pool<u64>, ripe| pool.take_ripe(BLOCK / 2, 65536, 0, ripe, make).unwrap().1;
        // Nothing runs: at once, and two are made ahead, one a time.
        assert_eq!(take(&mut pool, at(0, 0)), 1);
        assert_eq!(made.get(), 2);
        assert_eq!(take(&mut pool, at(0, 0)), 1);
        assert_eq!(made.get(), 3);
        // 4 is made while submission 5 runs.
        assert_eq!(take(&mut pool, at(5, 4)), 2);
        assert_eq!(made.get(), 4);
        assert_eq!(take(&mut pool, at(5, 4)), 2);
        assert_eq!(take(&mut pool, at(6, 4)), 3);
        assert_eq!(take(&mut pool, at(6, 4)), 3);
        // None is ripe: the oldest; it is ripe once 5 has finished.
        assert_eq!(take(&mut pool, at(7, 4)), 4);
        assert_eq!(take(&mut pool, at(7, 5)), 4);
        // A whole block's worth too.
        assert_eq!(pool.take_ripe(BLOCK, 65536, 0, at(8, 7), make).unwrap().1, 5);
        // Off: the first with room, whatever its age, none ahead.
        let n = made.get();
        assert_eq!(pool.take(BLOCK / 2, 65536, 0, make).unwrap().1, 6);
        assert_eq!(made.get(), n);
        assert!(pool.take(BLOCK, 65536, 0, make).is_none());
    }

    /// A pooled texture's piece comes back when its last reference goes, not
    /// before; its staging piece begins as zeros.
    #[test]
    fn a_texture_gives_its_piece_back_when_it_goes() {
        let Some(host) = crate::host::host() else { return };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        // SAFETY: a valid description.
        let PoolOutcome::Made(t) = (unsafe { texture(&host.device, &desc, D3D12_RESOURCE_STATE_COMMON, true) }) else {
            return;
        };
        assert_eq!(crate::host::references(&t), 1, "what the texture holds is no reference to it");
        let resting = || lock(&TEXTURES).resting.len() + lock(&SMALL_TEXTURES).resting.len();
        let before = resting();
        let other = t.clone();
        drop(t);
        assert_eq!(resting(), before);
        drop(other);
        assert_eq!(resting(), before + 1);
    }

    #[test]
    fn small_pool_reclaims_4mib_blocks_independently() {
        static CAP: AtomicUsize = AtomicUsize::new(1);
        let mut small: Pool<u32> = Pool::with_limit(2, SMALL_TEXTURE_BLOCK, &CAP);
        let next = std::cell::Cell::new(0u32);
        let make = || {
            next.set(next.get() + 1);
            Some(next.get())
        };
        // Fill two 4 MiB blocks with 64 KiB small textures (64 per block = 128 total).
        let mut block1 = Vec::new();
        let mut block2 = Vec::new();
        for _ in 0..64 {
            let (p, id, _) = small.take(64 << 10, 64 << 10, 0, make).unwrap();
            assert_eq!(id, 1);
            block1.push(p);
        }
        for _ in 0..64 {
            let (p, id, _) = small.take(64 << 10, 64 << 10, 0, make).unwrap();
            assert_eq!(id, 2);
            block2.push(p);
        }
        assert_eq!(small.blocks(), 2);
        // Free block 2 completely while 1 small texture stays alive in block 1.
        for p in block2 {
            small.give(p, 10);
        }
        // Keep cap at 0 empty spares so block 2 is reclaimed immediately after REST.
        small.rested_with(10 + REST, 0);
        assert_eq!(small.blocks(), 1, "emptied 4 MiB block must return to D3D12 immediately");
        for p in block1 {
            small.give(p, 20);
        }
        small.rested_with(20 + REST, 1);
        assert_eq!(small.blocks(), 1, "one spare 4 MiB block kept");
    }

    #[test]
    fn no_new_block_reuses_holes_without_growing_heaps() {
        static CAP: AtomicUsize = AtomicUsize::new(1);
        let mut pool: Pool<u32> = Pool::with_limit(2, SMALL_TEXTURE_BLOCK, &CAP);
        let next = std::cell::Cell::new(0u32);
        let make_yes = || {
            next.set(next.get() + 1);
            Some(next.get())
        };
        // Fill 1 block completely (64 x 64 KiB).
        let mut pieces = Vec::new();
        for _ in 0..64 {
            pieces.push(pool.take(64 << 10, 64 << 10, 0, make_yes).unwrap().0);
        }
        assert_eq!(pool.blocks(), 1);
        // With allow_new_block = false (make returns None), full block refuses cleanly without growing.
        assert!(pool.take(64 << 10, 64 << 10, 0, || None).is_none());
        assert_eq!(pool.blocks(), 1);
        // Free 1 piece and wait REST: allow_new_block = false reuses the exact hole at 0 net VRAM growth!
        pool.give(pieces.pop().unwrap(), 10);
        let (reused, id, again) = pool.take(64 << 10, 64 << 10, 10 + REST, || None).unwrap();
        assert_eq!((id, again, pool.blocks()), (1, true, 1));
        assert_eq!(reused.len, 64 << 10);
    }

    #[test]
    fn staging_piece_starts_zeroed() {
        let Some(host) = crate::host::host() else { return };
        // SAFETY: the piece's mapping, 4096 bytes of it ours.
        unsafe {
            let (piece, _, at, data) = staging(host, 4096).unwrap();
            assert!(at.is_multiple_of(512));
            std::ptr::write_bytes(data, 0xAB, 4096);
            drop(piece);
            lock(&STAGING).rested(u64::MAX);
            let (_piece, _, _, data) = staging(host, 4096).unwrap();
            assert!((0..4096).all(|i| *data.add(i) == 0));
            // SAFETY: plain query.
            assert!(host.device.GetDeviceRemovedReason().is_ok());
        }
    }

    /// Only placed pooled textures report `is_pooled == true`; committed
    /// fallback textures (such as >16 MiB textures on Series X) return `false`
    /// so we never emit an illegal D3D12 aliasing barrier on them.
    #[test]
    fn is_pooled_distinguishes_placed_and_committed_textures() {
        let Some(host) = crate::host::host() else { return };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        // SAFETY: valid descriptions on live host device.
        let PoolOutcome::Made(pooled) = (unsafe { texture(&host.device, &desc, D3D12_RESOURCE_STATE_COMMON, true) }) else {
            return;
        };
        assert!(is_pooled(&pooled), "placed pooled texture must report is_pooled=true");
        let mut committed: Option<ID3D12Resource> = None;
        let heap_props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        // SAFETY: plain committed resource creation.
        unsafe {
            host.device
                .CreateCommittedResource(
                    &heap_props,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_COMMON,
                    None,
                    &mut committed,
                )
                .unwrap();
        }
        let committed = committed.unwrap();
        assert!(!is_pooled(&committed), "committed texture must report is_pooled=false");
    }
}
