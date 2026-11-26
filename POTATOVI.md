# PotatoVI — Documentação de Progresso e Modificações

Fork focado em **hardware low-end (GPUs de 6 GB VRAM e 16 GB RAM, incluindo laptops NVIDIA Optimus)** baseado em [fxceless/victory-fork](https://github.com/fxceless/victory-fork) e [Marvisak/VIctory](https://github.com/Marvisak/VIctory) (licença GPL-3.0-or-later).

> **Regra #1:** este repositório **não** contém arquivos, binários, chaves ou assets proprietários de nenhum jogo. Tudo depende dos arquivos fornecidos localmente pelo usuário em `victory.toml` (ignorado pelo `.gitignore`).

---

## 1. Ambiente de Referência (Hardware Alvo)

- **SO:** Windows 11 x64
- **GPU:** NVIDIA GeForce RTX 3050 Laptop (6 GB VRAM, orçamento útil WDDM ~5.233 MB, `WaveLaneCountMax = 32`)
- **RAM:** 16 GB (compartilhada com iGPU em notebook Optimus)
- **Perfil de console:** `--console series-x` (o perfil `series-s` aciona FSR4 com slots D3D12.X não implementados e gera tela preta — ver Seção 5)
- **Política de rede:** **100% offline** (bloqueio total de rede externa e loopback `127.0.0.1` / `::1`, com impacto de 0% no desempenho)

---

## 2. Progresso Alcançado (Linha do Tempo)

| Fase | Estado / Resultado | Principal Descoberta |
| --- | --- | --- |
| **1. Boot e Vídeos** | 30 fps estáveis, áudio sincronizado, **sem ping-pong de frames** | `Present(0, 0)` com `FLIP_DISCARD` (2 buffers) fazia frames antigos voltarem na tela. Corrigido com `Present(1, 0)` síncrono ao VBlank. |
| **2. Cutscene Inicial (Vice City / Carro / Prisão)** | Geometria 3D, iluminação direta, pele/olhos/cabelo e reflexos da cidade renderizando normalmente em **480p / 720p** | Migração para base `fxceless/victory-fork` corrigiu pele/cabelo sem cor (*character bake*) e baixou o tempo de frame de ~4.300 ms para ~560–920 ms na cutscene. |
| **3. Estabilidade de GPU (TDR `0x887A0007`)** | **Resolvido** (0 crashes de GPU na última rodada longa de 6m 23s) | O limite padrão de 2s do Windows TDR matava o driver em picos de transição de cena. `TdrDelay = 10s` + `VICTORY_LOW_MEM=1` eliminaram o `0x887A0007`. |
| **4. Estouro de VRAM/RAM (`nvwgf2umx.dll`)** | **Mitigado** — VRAM mantida sob controle e **6m 23s** rodando direto até a cena do barco | O `resource.rs` original tinha `FLOOR = 2 GiB` incondicional (feito para 12 GB VRAM) e não checava RAM física livre. Com `VICTORY_LOW_MEM=1` + `VICTORY_MAX_TEX_DIM=256` + `480p`, parou o crash no driver NVIDIA. |
| **5. Cena do Barco → Gameplay** | **Gameplay alcançada e estável (0 crashes, RAM estável em ~1.900 MB, 0,8–1,9 fps com 4.555–7.280 draws/frame)** | `VICTORY_TEXTURE_BACK=1` resolveu o barco afundando (`INSTANCE_LIST`), e `VICTORY_RELAY=0` + `VICTORY_LATE_WAIT=2` eliminaram o `0x887A0007` na entrada da gameplay. Texturas consomem apenas `2,4 ms/frame` e `13 MB` VRAM com `MAX_TEX_DIM=256`. |

---

## 3. Modificações Feitas no Código (Arquivo por Arquivo)

### Camada GPU (`crates/victory-gpu`)

| Arquivo | Mudança | Por que foi feita |
| --- | --- | --- |
| `src/host.rs` | **`VICTORY_LOW_MEM=1`**: adiciona `low_mem()`, reduz tempos de *idle eviction* em `vram_idle_ms()` (70% / 55% de uso → 1s / 1,5s / 2,5s) e `ram_idle_ms()` (<3 GB / <5 GB livres → 2s / 2,5s / 4s), e roda `sweep()` a cada **500 ms** (em vez de 1000 ms). | Evitar que a RTX 3050 6 GB despeje VRAM para a RAM compartilhada (WDDM) e evitar OOM em sistemas de 16 GB RAM. |
| `src/host.rs` | **`Present(1, 0)` síncrono** (`VICTORY_VSYNC=0` para desativar). | Eliminar o *ping-pong* (frames passados voltando para a tela) no vídeo inicial e nas legendas. |
| `src/resource.rs` | **`VICTORY_LOW_MEM=1` em `room()`**: reduz `FLOOR` de `2 GiB` para `512 MiB` e retorna `false` imediatamente se `available_physical_ram() < 2 GiB`. | Impedir que o jogo aloque 2 GB de texturas ignorando o orçamento de 5,2 GB da RTX 3050 e evitar null-pointer OOM em `nvwgf2umx.dll`. |
| `src/texture.rs` | **`VICTORY_MAX_TEX_DIM`** em `held_levels()` (ex.: `256` ou `128`): pula mipmaps maiores que `max_dim` antes do detiling na CPU e da alocação de tiles na VRAM (com fallback caso só o mip 0 esteja mapeado). | Cortar drasticamente uso de VRAM, tempo de detiling na CPU e tráfego PCIe, deixando o `tiles::show_from` ajustar `MostDetailedMip` e `ResourceMinLODClamp` nos shaders automaticamente. |
| `src/dxgi.rs` | **`VICTORY_VRAM_BUDGET_MB`** em `adapter_description()` (ex.: `4608` MB). | Informar ao *streaming manager* da engine um orçamento realista para 6 GB VRAM mantendo o perfil `series-x`. |
| `src/descriptor/host.rs` | **CBV desalinhado seguro**: quando `gpu % 256 != 0` em `make(&View::Constant)`, copia os dados via `crate::host::read_into()` para um upload buffer alinhado em 256 bytes em vez de retornar `None` (descritor nulo). | Evitar que constant buffers desalinhados leiam zeros sem risco de `0xc0000005` em endereços não mapeados. |
| `src/pipeline/make.rs` | **`VICTORY_PIPELINE_WORKERS`** (1–32) e **`VICTORY_PIPELINE_NORMAL_PRIO=1`**. | Permitir limitar workers em 16 GB RAM (ex.: `4` workers para evitar pico de memória durante compilação) sem deixar as threads famintas. |
| `src/descriptor.rs`, `src/draw.rs`, `src/host.rs` | **Port de bind caches do `avatarmanz/VIctory-7900XTX`** (`ca1d519` Render Target Bind Cache + `ab86ef7` Pipeline Bind Cache por lista) + **`ambient.rs`** (`0a43566`, `VICTORY_AMBIENT` + `VICTORY_AMBIENT_AIR`). | Reduzir chamadas redundantes de CPU/D3D12 e restaurar luz indireta + remover véu de névoa interna sem custo de RTX. |
| `src/resource.rs`, `src/draw.rs`, `src/texture.rs` | **Bake garantido (`BAKE_PRIORITY`), retry de `E_OUTOFMEMORY` e `mirror`, e escala de `targets_room_kept` em GPUs `< 8 GiB`**, além do merge de `upstream/main` até **`988aa41`** (fix de wraparound do anel de slots dinâmicos `4d0c634`, `VICTORY_CARD_SYNC_BATCH=1` `6aed078`, fix de Auto HDR `ca8ce8a` e saves `6a42ed2`). | Eliminar o deadlock de `room()` em 6 GB VRAM que deixava a pele da Lucia preta no bake e travava LODs na fila, e garantir retry sem perda na pipeline. |

> **Guia de Erros do Console:** veja a auditoria completa de todos os `WARN`/erros do console, causas raiz e soluções cruzadas com `fxceless/victory-fork` e `VIctory-7900XTX` em [docs/console-errors-guide.md](docs/console-errors-guide.md).

### Camada HLE / Isolamento Offline (`crates/victory-hle`)

| Arquivo | Mudança | Por que foi feita |
| --- | --- | --- |
| `src/modules/net.rs`, `src/modules/xnetworking.rs`, `src/modules/kernel.rs` | Endurecimento **100% offline** (`VICTORY_NO_LOOPBACK=1` bloqueando até loopback + telemetria/Breakpad `submit.backtrace.io`). | Garantir zero tráfego de rede (validado em 101/101 testes unitários do `victory-hle` e com 0% de impacto de CPU). |

### Scripts e Launchers (`scripts/`)

- `scripts/potatovi_run.ps1` — launcher unificado que lê `victory.toml` automaticamente e aplica o perfil Low-End (`480p`, `256px` LOD, `VICTORY_LOW_MEM=1`, `VICTORY_TEXTURE_BACK=1`, 100% offline).
- `scripts/potatovi_jogar.bat` — modo padrão (Sem RTX, mais rápido).
- `scripts/potatovi_jogar_rtx.bat` — modo Com RTX (`VICTORY_BVH_BUILDER=1`, interiores iluminados).
- `scripts/potatovi_depurar.bat` — modo diagnóstico (`target\diag\victory.exe` + `VICTORY_D3D12_DRED=1`).
- `scripts/potatovi_tdr_10s.bat` / `scripts/potatovi_tdr_reverter.bat` — aumenta o timeout TDR do Windows de 2s para 10s (com reversão fácil).

---

## 4. Flags Padrão do Perfil PotatoVI

Definidas em `scripts/potatovi_run.ps1`:

- `VICTORY_NO_LOOPBACK=1` — 100% offline
- `VICTORY_DISPLAY_MODE=854x480` — 480p 16:9 (~20× menos pixels que 4K)
- `VICTORY_LOW_MEM=1` — gerenciador de memória Low-End (piso 512 MB, freio < 2 GB RAM livre, sweep 500 ms)
- `VICTORY_VRAM_BUDGET_MB=4608` — orçamento reportado ao jogo (~4,5 GB)
- `VICTORY_TEXTURE_ROOM_PERCENT=78` + `VICTORY_CARD_ROOM_FOR_TARGETS_MB=1536`
- `VICTORY_LEVELS_ON_DEMAND=1` + `VICTORY_LEVELS_MIN_KB=16` + `VICTORY_MAX_TEX_DIM=256`
- `VICTORY_KEEP_SNAPSHOTS_MB=128` + `VICTORY_PIPELINE_WORKERS=4`
- `VICTORY_TEXTURE_BACK=1` — readback de altura do oceano (cena do barco)
- `VICTORY_FPS_COUNTER=1` — contador de FPS no canto

---

## 5. O que NÃO Fazer (Armadilhas Já Testadas)

1. **Não usar `--console series-s`:** ativa `amd_fidelityfx_upscaler_xbox.dll` (FSR4), que chama slots D3D12.X não implementados (`0x1c8`/`0x218`) e resulta em tela preta permanente. Use sempre `--console series-x` e controle a resolução com `VICTORY_DISPLAY_MODE`.
2. **Não usar `VICTORY_GROUP_SYNC=1`:** remove sincronização de barreiras em compute shaders e causa reflexos/highlights rosados/magenta.
3. **Não usar `VICTORY_SHADER_OPT=127` com 8 workers em 16 GB RAM:** invalida todo o cache de shaders e recompila ~2.500 shaders em paralelo no carregamento, estourando 16 GB RAM (95%+).
4. **Não usar o perfil `diag` para jogar:** o `diag` consome quase o dobro de RAM e gasta ~1.900 ms/frame só gravando `notes` de diagnóstico. Use `diag` apenas para capturar DRED/erros pontuais e `release` para rodar.

---

## 6. Guia Rápido para Colaboradores

```powershell
# 1. Clonar e configurar caminhos locais (victory.toml é ignorado pelo git)
git clone https://github.com/umjali/potatovi.git
cd potatovi
copy victory.example.toml victory.toml
# Edite victory.toml apontando game_dir, cache_dir e data_dir para pastas fora do repo

# 2. Compilar em modo Release (dentro de um prompt x64 do VS 2022 / Build Tools)
cargo test -p victory-hle
cargo build --release -p victory

# 3. (Opcional, recomendado em GPUs de 6 GB) Aumentar TdrDelay para 10s como Admin e reiniciar 1x
# scripts\potatovi_tdr_10s.bat

# 4. Rodar
scripts\potatovi_jogar.bat
```

---

## 7. Roadmap / Próximos Passos para Colaboração

1. **Validar travessia completa da cena do barco → gameplay** com `VICTORY_TEXTURE_BACK=1` + `VICTORY_LOW_MEM=1`.
2. **Copy-back sob demanda (*lazy readback*):** segundo medições do upstream (`run 277`), ~99,8% dos buffers copiados de volta da GPU para a RAM nunca são lidos pela CPU. Implementar readback sob demanda (ex.: `PAGE_GUARD`) é o maior ganho pendente tanto para **RAM** quanto para **FPS**.
3. **Detiling de texturas na GPU (compute shader):** tirar o detiling da CPU reduzirá drasticamente o uso de CPU (hoje o principal gargalo em laptops).
4. **Portar otimizações restantes de CPU do `VIctory-7900XTX`** (como descriptor heap sync multi-thread `44629de` e `VICTORY_DECLARE_ONCE` `b32fb99`, adaptando à estrutura atual de `host.rs`).
5. **Evictor LRU proativo de texturas na VRAM:** hoje o `sweep` só libera texturas com `refcount == 1`; sob pressão alta em 6 GB, liberar texturas *placed* antigas mesmo ainda referenciadas em slots (recriando sob demanda se voltarem a ser usadas) manterá a VRAM travada abaixo de 4,5 GB continuamente.
