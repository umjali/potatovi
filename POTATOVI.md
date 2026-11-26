# PotatoVI

Fork focado em **hardware low-end (GPUs de 6 GB VRAM e 16 GB RAM, incluindo laptops NVIDIA Optimus)** baseado em [fxceless/victory-fork](https://github.com/fxceless/victory-fork) e [Marvisak/VIctory](https://github.com/Marvisak/VIctory) (GPL-3.0-or-later).

**Este repositório não contém nenhum arquivo, executável ou asset de jogo.**

## O que foi adicionado no PotatoVI

- **Gerenciador de memória Low-End (`VICTORY_LOW_MEM=1`)** em `crates/victory-gpu/src/{host.rs, resource.rs}`:
  - Reduz o piso incondicional de texturas de `2 GiB` para `512 MiB`.
  - Freia novas alocações automaticamente quando a RAM física livre cai abaixo de `2 GiB` (evitando OOM em `nvwgf2umx.dll` em PCs de 16 GB).
  - *Sweep* 2× mais frequente (500 ms) e limiares de *eviction* reduzidos para VRAM (70% / 55%) e RAM (3 GB / 5 GB).
- **Teto de resolução de texturas/LODs (`VICTORY_MAX_TEX_DIM`)** em `crates/victory-gpu/src/texture.rs`:
  - Em conjunto com `VICTORY_LEVELS_ON_DEMAND=1`, pula mipmaps maiores que `N` pixels (ex.: `256`) antes do detiling na CPU e da alocação de tiles na VRAM, ajustando os LODs dos shaders via `tiles::show_from`.
- **Orçamento de VRAM configurável (`VICTORY_VRAM_BUDGET_MB`)** em `crates/victory-gpu/src/dxgi.rs`:
  - Reporta um orçamento menor de VRAM dedicada (ex.: `4608` MB) mantendo o perfil Series X.
- **`Present(1, 0)` síncrono com VBlank** em `crates/victory-gpu/src/host.rs` (`VICTORY_VSYNC=0` para desativar) — elimina o *ping-pong* de frames no vídeo inicial e legendas.
- **CBV desalinhado seguro** em `crates/victory-gpu/src/descriptor/host.rs` usando `read_into` em buffer alinhado a 256 bytes.
- **Bind caches de Render Targets e Pipelines** portados de `avatarmanz/VIctory-7900XTX` (`ca1d519`, `ab86ef7`).
- **Workers de PSO configuráveis** (`VICTORY_PIPELINE_WORKERS`, `VICTORY_PIPELINE_NORMAL_PRIO`) em `crates/victory-gpu/src/pipeline/make.rs`.
- **Isolamento 100% offline endurecido** em `crates/victory-hle/src/modules/{net.rs, kernel.rs, xnetworking.rs}` (`VICTORY_NO_LOOPBACK=1`).
- **Launchers prontos em `scripts/`:** `potatovi_jogar.bat`, `potatovi_jogar_rtx.bat`, `potatovi_depurar.bat`, `potatovi_tdr_10s.bat`.

## Como compilar e rodar

1. Copie `victory.example.toml` para `victory.toml` e configure `game_dir`, `cache_dir` e `data_dir`.
2. Compile em modo `release`:
   ```powershell
   cargo build --release -p victory
   ```
3. *(Recomendado em GPUs de 6 GB)* Execute `scripts\potatovi_tdr_10s.bat` como Administrador e reinicie o PC uma vez para evitar resets `0x887A0007` de 2s.
4. Execute `scripts\potatovi_jogar.bat` (480p, 256px LOD, Sem RTX, 100% offline) ou `scripts\potatovi_jogar_rtx.bat` (Com RTX).
