# PotatoVI — Low-End PC Compatibility Fork

**English** | [Português](README.pt-BR.md)

**PotatoVI** (`umjali/potatovi`, maintained by **Jali**) is a community fork of **VIctory** — a Windows native compatibility layer that runs Xbox Series X|S (*Scarlett* / GDK) x86-64 binaries using HLE system libraries and a Direct3D 12 backend that translates RDNA 2 (GFX10) shaders to DXIL.

**Core mission:** Combine the best audited components and optimizations from across the community forks (`VIctory`, `VI-BR-PORT`, `Belobug`, `cool_fox`, `POTATO-AMD`, `VIctory-LITE`, and `VIctory-NVIDIA`) to achieve **maximum compatibility, visual stability, and playable performance on low-end / constrained hardware** — specifically targeting **6 GB VRAM GPUs, 16 GB RAM, and mid-range CPUs** (tested on Intel Core i5-13420H + NVIDIA GeForce RTX 3050 6 GB Laptop).

> **Legal & Privacy Notice:** This repository contains **no game files, assets, dumps, saves, or proprietary SDK binaries**. You must provide your own legally obtained files. Offline network isolation (`VICTORY_NO_LOOPBACK=1`) is enforced by default. Nothing here is affiliated with or endorsed by any game developer or publisher.

---

## Branches
- **`main`** — Primary **PotatoVI** low-end / NVIDIA 6 GB VRAM + DLSS branch (`v9.4.0`).
- **`POTATO-AMD`** — Companion AMD RDNA 2 branch (Ryzen 5 5600G + RX 6750 XT), source of `VICTORY_LAND_ON_DEMAND` and native mouse camera look.

---

## Key Features & Integrated Components (`v9.4.0`)

### 1. NVIDIA DLSS Super Resolution & Discrete GPU Selection
- **NVIDIA DLSS via Streamline SDK** (`crates/victory-gpu/src/streamline.rs`): true `540p → 1080p` (Performance) / `360p → 1080p` (Ultra Performance) scaling on Series S and Series X with verified single-upscaler execution (`1.00 DLSS / 0.00 FSR`) and automatic temporal history reset on severe hitches (`frame_ms > 400 ms`).
- **3-layer discrete GPU enforcement:** `IDXGIFactory6::EnumAdapterByGpuPreference(HIGH_PERFORMANCE)`, `NvOptimusEnablement` / `AmdPowerXpressRequestHighPerformance` exports, and `PotatoVI.exe` binary naming.
- **In-game F1 Settings Menu** (`crates/victory-gpu/src/host/menu.rs`): live toggles (GI, VRAM limit, shader wait budget, async texture readback) + persistent restart settings (`potatovi-settings.txt`) with clean `SAVE AND RESTART NOW`.

### 2. Low-End 6 GB VRAM & NVIDIA Geometry Stability
- **NVIDIA unaligned raw buffer twins fix** (`descriptor/host.rs` + `shadow.rs`): routes unaligned RDNA 2 `V#` raw buffer SRVs through `shadow::exact` with a **power-of-two recycling pool** (64 MiB cap) — cutting null raw buffer views by ~98% (`340 → 5/frame`, fixing disappearing geometry/props on NVIDIA) without per-frame `CreateCommittedResource` / `MakeResident` stalls.
- **6 GB VRAM survival stack:** bounded `let_go_idle()` (`504 ms max → 0.3 ms avg`), `Spans::note` real-overlap check (`96k → 51` stale invalidations), `VICTORY_KEEP_SHOWN=2`, 16 MiB texture pool blocks, and release-build **VRAM-by-kind logging** (ported from `cool_fox`).
- **Secondary RAGE pass stripper** (`VICTORY_STRIP_PASSES` in `pipeline.rs`): optional stripping of ~4,600 secondary passes (`mirror`, `shadows`, `vfx`, `puddle`, `trail`, `fx`) while preserving characters, hair, main geometry, and UI.
- **NVIDIA Wave64 spin-wait workaround:** skips `CS_DefragHeap_ComputeRelocations` (`02384a60fda6f2d0`, from `cool_fox` / `VIctory-NVIDIA`) which spins across Warp32 waves on NVIDIA GPUs.

### 3. Structural CPU Emulation Optimizations (Multi-Fork Integration)
- **Belobug Renderer Port 2 (`VICTORY_PORT_DESCRIPTORS=1` + PR #354):** hooks the title's 6 descriptor-record store sites + `memcpy/memmove` in memory, cutting `heap_sync` from ~547k slots/frame (`25.8 ms`) down to ~41k–84k slots/frame (`9–15 ms`).
- **Belobug Renderer Port 6 (`VICTORY_PORT_GUARD=1`) & Port 7 (`VICTORY_PORT_JOURNAL=1`):** shared guard locks with per-block claims, parallel per-list refresh planning, and a 64-way sharded page watch journal.
- **Belobug Async Upload Copy Queue (`VICTORY_UP_QUEUE=1`) & Joined Barriers (`VICTORY_JOIN_BARRIERS=1`).**
- **`cool_fox` Renderer Port 5 (`VICTORY_PORT_CBV=1`):** zero-copy constant buffers read as raw bytes directly from title memory.
- **`POTATO-AMD` Landing on Demand (`VICTORY_LAND_ON_DEMAND=1`, `ondemand.rs`):** defers GPU→RAM landing of 64 KiB blocks until touched (~99% of written blocks are overwritten before the CPU ever reads them).
- **Phase 1 CPU Hot-Paths:** async `bury()` + `RETIRE_TLS` batching (`land::the rest`: `44.4 ms → 0.16 ms`), `FastViewMap` + lock-free TLS shape caches, `VICTORY_FILL_TITLE=1`, `VICTORY_LATE_WAIT_LISTS=512`, **`mimalloc`** global allocator, and **`[profile.fast]`** (`lto = "fat"`, `codegen-units = 1`).
- **Audio & Input Extras:** `cool_fox` Audio DSP mono convolutions (`convolve.rs` for TVs, phone calls, reverb) and `POTATO-AMD` native mouse camera look (`VICTORY_MOUSE_LOOK=1`, optional in F1 menu).

---

## Building from Source (Windows)

Requires **Rust 1.88+** and **Visual Studio 2022 Build Tools (x64 MSVC)**.

```cmd
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
set RUSTFLAGS=-C target-cpu=native
cargo build --profile fast -p victory
```

Output binary: `target\fast\PotatoVI.exe`

For a diagnostic build (with F3 panel, frame capture, and profiling):
```cmd
cargo build --profile diag -p victory --features diagnostics
```

### Pre-compiling Shaders & Pipelines
```cmd
PotatoVI.exe warm --used --jobs 8   # Fast warmup (~3,500 early pipelines)
PotatoVI.exe warm --jobs 8          # Full warmup (all known pipelines)
```

---

## Credits & License
Built on top of the incredible work of the **VIctory** community and forks:
- Upstream **VIctory**
- **VI-BR-PORT**
- **Belobug** (`VIctory-Belobug-AMD`: Ports 2, 6, 7, `UP_QUEUE`, `JOIN_BARRIERS`)
- **DoubleGhosty / `cool_fox`** (Port 5 `port_cbv`, Audio DSP convolutions, VRAM-by-kind diagnostics, NVIDIA defrag hash)
- **POTATO-AMD** (`ondemand.rs` landing on demand, native mouse look, `mimalloc` + `fast` profile)
- **VIctory-LITE** & **VIctory-NVIDIA**

Licensed under **GPL-3.0-or-later** (see [Cargo.toml](Cargo.toml)).
