# PotatoVI — Fork Focada em Compatibilidade com PCs Low-End

[English](README.md) | **Português**

O **PotatoVI** (`umjali/potatovi`, mantido por **Jali**) é uma fork comunitária do **VIctory** — uma camada de compatibilidade nativa para Windows que executa binários x86-64 de Xbox Series X|S (*Scarlett* / GDK) usando bibliotecas de sistema reescritas (HLE) e um backend Direct3D 12 que traduz shaders RDNA 2 (GFX10) para DXIL.

**Objetivo principal:** Reunir e integrar os melhores componentes auditados de diversas forks da comunidade (`VIctory`, `VI-BR-PORT`, `Belobug`, `cool_fox`, `POTATO-AMD`, `VIctory-LITE` e `VIctory-NVIDIA`) buscando a **maior compatibilidade, estabilidade visual e desempenho possível em máquinas low-end / modestas** — com foco especial em **GPUs de 6 GB de VRAM, 16 GB de RAM e CPUs intermediárias** (testado em Intel Core i5-13420H + NVIDIA GeForce RTX 3050 6 GB Laptop).

> **Aviso Legal e de Privacidade:** Este repositório **não contém arquivos, assets, dumps, saves ou SDKs proprietários de nenhum jogo**. Você precisa dos seus próprios arquivos originais. O isolamento offline (`VICTORY_NO_LOOPBACK=1`) é obrigatório por padrão. Este projeto não tem vínculo nem endosso de nenhuma desenvolvedora ou publicadora.

---

## Branches
- **`main`** — Branch principal do **PotatoVI** focada em PCs low-end / NVIDIA 6 GB VRAM + DLSS (`v9.4.0`).
- **`POTATO-AMD`** — Branch irmã focada em AMD RDNA 2 (Ryzen 5 5600G + RX 6750 XT), origem do `VICTORY_LAND_ON_DEMAND` e da câmera por mouse nativo.

---

## Principais Implementações e Componentes Integrados (`v9.4.0`)

### 1. NVIDIA DLSS Super Resolution e GPU Dedicada
- **NVIDIA DLSS via Streamline SDK** (`crates/victory-gpu/src/streamline.rs`): escalonamento real `540p → 1080p` (Performance) / `360p → 1080p` (Ultra Performance) no Series S e Series X, sem camada dupla de FSR, com reset automático de histórico temporal em engasgos graves (`frame_ms > 400 ms`).
- **Seleção forçada de GPU dedicada em 3 camadas:** `IDXGIFactory6::EnumAdapterByGpuPreference(HIGH_PERFORMANCE)`, exports `NvOptimusEnablement` / `AmdPowerXpressRequestHighPerformance` e executável dedicado `PotatoVI.exe`.
- **Menu In-Game (F1)** (`crates/victory-gpu/src/host/menu.rs`): ajustes ao vivo (*LIVE*) e salvos para o próximo boot (`potatovi-settings.txt`) com reinício automático (`SAVE AND RESTART NOW`).

### 2. Estabilidade em 6 GB de VRAM e Correções NVIDIA
- **Fix de Raw Buffer Twins desalinhados na NVIDIA** (`descriptor/host.rs` + `shadow.rs`): redireciona SRVs raw desalinhados do RDNA 2 para `shadow::exact` com **pool de reciclagem por potência de 2** (teto de 64 MiB) — reduzindo views nulas em ~98% (`340 → 5/frame`, corrigindo sumiço de geometria/props) sem travar a CPU com `CreateCommittedResource` / `MakeResident`.
- **Sobrevivência em 6 GB de VRAM:** `let_go_idle()` limitado (`504 ms máx → 0,3 ms média`), `Spans::note` com checagem de overlap real (`96k → 51` invalidações), `VICTORY_KEEP_SHOWN=2`, blocos de textura de 16 MiB e **log de VRAM por categoria em release** (portado do `cool_fox`).
- **Filtro de passes secundários RAGE** (`VICTORY_STRIP_PASSES` em `pipeline.rs`): opção para remover ~4.600 passes secundários (`mirror`, `shadows`, `vfx`, `puddle`, `trail`, `fx`) mantendo personagens, cabelo, geometria principal e UI.
- **Workaround de spin-wait Wave64 na NVIDIA:** pula `CS_DefragHeap_ComputeRelocations` (`02384a60fda6f2d0`, do `cool_fox` / `VIctory-NVIDIA`), que trava em spin-wait entre duas Warp32 na NVIDIA.

### 3. Otimizações Estruturais de CPU (Integração Multi-Fork)
- **Belobug Porte 2 (`VICTORY_PORT_DESCRIPTORS=1` + PR #354):** desvia em memória as 6 instruções de gravação de descritor do jogo + `memcpy/memmove`, derrubando o `heap_sync` de ~547 mil slots/frame (`25,8 ms`) para ~41k–84k slots/frame (`9–15 ms`).
- **Belobug Porte 6 (`VICTORY_PORT_GUARD=1`) e Porte 7 (`VICTORY_PORT_JOURNAL=1`):** lock compartilhado de guardas por bloco, planejamento paralelo por lista e journal de páginas sharded em 64 partes.
- **Belobug Fila de Upload Assíncrona (`VICTORY_UP_QUEUE=1`) e Agrupamento de Barriers (`VICTORY_JOIN_BARRIERS=1`).**
- **`cool_fox` Porte 5 (`VICTORY_PORT_CBV=1`):** constant buffers lidos em *zero-copy* direto da memória do jogo.
- **`POTATO-AMD` Leitura sob Demanda (`VICTORY_LAND_ON_DEMAND=1`, `ondemand.rs`):** adia a cópia GPU→RAM de blocos de 64 KiB até que o jogo realmente acesse o bloco (~99% são sobrescritos sem nunca serem lidos).
- **Hot-paths de CPU + Compilação:** `bury()` assíncrono + `RETIRE_TLS` (`land::the rest`: `44,4 ms → 0,16 ms`), `FastViewMap` + caches TLS lock-free, `VICTORY_FILL_TITLE=1`, `VICTORY_LATE_WAIT_LISTS=512`, alocador global **`mimalloc`** e perfil **`[profile.fast]`** (`lto = "fat"`, `codegen-units = 1`).
- **Extras de Áudio e Controle:** convoluções mono de Áudio DSP (`convolve.rs` do `cool_fox` para TVs, telefone e reverb) e câmera/mira nativa no mouse (`VICTORY_MOUSE_LOOK=1` da `POTATO-AMD`, opcional no menu F1).

---

## Como Compilar (Windows)

Requer **Rust 1.88+** e **Visual Studio 2022 Build Tools (x64 MSVC)**.

```cmd
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
set RUSTFLAGS=-C target-cpu=native
cargo build --profile fast -p victory
```

Executável gerado: `target\fast\PotatoVI.exe`

Para build de diagnóstico (painel F3, captura de frame e profiling):
```cmd
cargo build --profile diag -p victory --features diagnostics
```

### Pré-compilação de Shaders e Pipelines
```cmd
PotatoVI.exe warm --used --jobs 8   # Aquecimento rápido (~3.500 pipelines iniciais)
PotatoVI.exe warm --jobs 8          # Aquecimento completo (todos os pipelines conhecidos)
```

---

## Créditos e Licença
Construído com base no trabalho incrível da comunidade **VIctory** e suas forks:
- **VIctory** (upstream)
- **VI-BR-PORT**
- **Belobug** (`VIctory-Belobug-AMD`: Portes 2, 6, 7, `UP_QUEUE`, `JOIN_BARRIERS`)
- **DoubleGhosty / `cool_fox`** (Porte 5 `port_cbv`, convoluções de Áudio DSP, diagnóstico de VRAM por categoria, hash de defrag NVIDIA)
- **POTATO-AMD** (`ondemand.rs` leitura sob demanda, mouse look nativo, `mimalloc` + perfil `fast`)
- **VIctory-LITE** e **VIctory-NVIDIA**

Licenciado sob **GPL-3.0-or-later** (veja [Cargo.toml](Cargo.toml)).
