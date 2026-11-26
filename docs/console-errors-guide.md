# Guia de Erros e Avisos do Console (PotatoVI / VIctory)

Auditoria completa de **todos os avisos (`WARN`) e erros** observados no console durante a execução em hardware **NVIDIA 6 GB VRAM / 16 GB RAM (Wave32)**, cruzada com a documentação e diagnósticos dos principais forks (`fxceless/victory-fork` até `988aa41`, `avatarmanz/VIctory-7900XTX` até `0a43566` e `VIctory-Belobug-AMD`).

---

## Resumo Rápido por Status

| # | Mensagem no Console | Frequência | Status no PotatoVI | Ação / Explicação |
|---|---|---|---|---|
| 1 | `NativeCommandError` vermelho na linha 1 do PowerShell | 1× por boot | **Corrigido** | `victory.exe` envia logs (`tracing`) em `stderr`; corrigido no launcher v3.0 com `ForEach-Object { "$_" }`. |
| 2 | `textures picked by index: the card has no room for more; they wait` | Contínuo (antes) | **Corrigido** | Deadlock de `resource::room()` em GPUs de 6 GB corrigido (`BAKE_PRIORITY`, `targets_room_kept` escalado, retry de OOM/`mirror`, `CARD_BUFFERS_MB=256`, `LEVELS_ON_DEMAND=1`, `TEXTURE_BUDGET_MB=3200`). |
| 3 | `dropped X without a host pipeline` (por tabelas dinâmicas recusadas) | 200–1.025/frame | **Mitigado (`4d0c634`)** | Merge do fix de wraparound do anel de 262.144 slots dinâmicos (`upstream/main 4d0c634`, Run 300). Parte restante são dispatches do BVH builder desligado (RTX OFF). |
| 4 | `drvwatch` acusando Auto HDR como erro de driver | Variável | **Corrigido (`ca8ce8a`)** | Merge do PR #1255 (`fxceless/victory-fork`): ignora avisos informativos de Auto HDR. |
| 5 | Falha ao remover versão antiga de save (`xgamesave`) | Ocasional | **Corrigido (`6a42ed2`)** | Merge de `upstream/main 6a42ed2`: não falha mais o container de save. |
| 6 | `constant buffer not 256-byte aligned on the host: copied to an aligned upload buffer` | 1× (`once!`) | **Corrigido / Tratado** | Antes causava crash (`0xc0000005`) ou leitura de zeros; o PotatoVI copia via `read_into` para um upload buffer alinhado em 256 bytes. |
| 7 | `a texture picked by index changed after its upload with nothing to tell of it: uploaded again` | ~200× | **Autocorreção (Normal)** | Recurso do commit `a803c87` (`VICTORY_HEAP_RECHECK=1`): o jogo preencheu a memória via streaming *depois* de escrever a view; a camada detectou e reenviou automaticamente (evita pele/rosto preto). |
| 8 | `a host DLL outside the host policy: refused dll="rpcrt4.dll"` | 1× no boot | **Esperado (Segurança)** | Política de isolamento offline/HLE bloqueando DLLs de rede/RPC do Windows. Não causa erro no jogo. |
| 9 | `a console CPU instruction this CPU lacks: emulated (clzero)` | 4× no boot | **Normal (CPUs Intel)** | O Xbox Series X (AMD Zen 2) usa `CLZERO`; em CPUs sem a instrução o loader emula automaticamente. |
| 10 | `host pipeline refused (0x80070057)` em 7 compute shaders + `shader does not translate (f133e35efed2a48a)` | 8× no boot | **Limitação NVIDIA Wave32 (Upstream)** | Shaders de Ray Tracing / BVH que exigem 64 lanes (`Wave64`) ou troca de `lane mask` em branch divergente. Contornados com **RTX OFF + `VICTORY_AMBIENT=0.8` + `VICTORY_AMBIENT_AIR=1.5`**. |
| 11 | `host view heap capped at 1000000; views past it read a null slot count=1245184` | 1× no boot | **Limite de Hardware NVIDIA** | GPUs NVIDIA limitam heaps shader-visible a `1.000.000` descritores (`PORTABLE_VIEWS`). O tradutor faz clamp seguro (`set_view_heap_limit`); o jogo usa ~720k slots. |
| 12 | `a pipeline creation method that is not implemented slot=0x218` | 29× no boot | **Aberto no Upstream** | Método D3D12.X proprietário (`device.rs:349-400`); retorna `E_NOTIMPL` com segurança e o jogo prossegue normalmente. |
| 13 | `placed unordered texture view not mirrored dimension=3` / `shader takes the address of a buffer view that is not there` | 1× cada | **Shortcuts do Upstream** | 1 ocorrência isolada (`descriptor/host.rs:2971`); monitorados no upstream para futura implementação de UAV placed. |

---

## Detalhamento Técnico e Soluções dos Repositórios

### 1. Deadlock de VRAM em 6 GB, Pele Preta da Lucia e LODs Baixos
- **Sintoma:** Rosto da Lucia completamente preto e cabelo pálido mesmo com roupas/olhos carregados, mais `18.000+` texturas paradas na fila e LODs baixos.
- **Referências nos repos:**
  - `fxceless/victory-fork` **Run 295** (`18ea644`): superfícies pretas tinham albedo zero no G-buffer porque a VRAM passava de 90% do budget e `resource::room()` recusava novas texturas (`passes that made none for lack of room`). Reduzir memória reservada para buffers/janelas devolveu todas as texturas.
  - `fxceless/victory-fork` commits `a803c87` e `c96b4f2`: o jogo "assa" a pele/decorações da personagem **uma única vez** no loading (`PS_BakeDecorations_*`). Se `room()` estiver `false` nesse momento, a pele fica preta pela sessão inteira.
  - `crates/victory-gpu/src/tiles.rs` (Runs 188–189): sem `VICTORY_LEVELS_ON_DEMAND=1`, entre **2,2 e 3,0 GB** de VRAM são desperdiçados em mip levels cuja memória o jogo nem mapeou ainda.
- **Solução aplicada no PotatoVI (`7bac49c` + Launcher v3.0):**
  - `BAKE_PRIORITY` em `resource.rs` / `draw.rs`: força `room = true` e varre até `32.768` slots durante `PS_BakeDecorations_*`.
  - Retry garantido em `resource.rs` (`E_OUTOFMEMORY` não marca mais `refused = true` permanente) e `draw.rs` (falha transitória em `host.mirror()` volta para a fila de retry em vez de descartar o slot com `texture_slot_done`).
  - `targets_room_kept` auto-escalado em GPUs `< 8 GiB` (antes reservava `3.072 MB` fixos numa placa de `5.233 MB` úteis).
  - Perfil `visual`: `VICTORY_LEVELS_ON_DEMAND=1`, `VICTORY_LEVELS_MIN_KB=256`, **sem `VICTORY_MAX_TEX_DIM`** (Full LOD nativo), `VICTORY_CARD_BUFFERS_MB=256` (+700 MB VRAM livre), `VICTORY_TEXTURE_BUDGET_MB=3200`, `VICTORY_TEXTURE_STAGE_MB=512`, `VICTORY_BAKE_TEXTURES_MS=6000`.

### 2. Os 7 Compute Shaders Recusados (`0x80070057`) e o Shader Não Traduzido (`f133e35efed2a48a`)
- **Hashes exatos:**
  - `0x80070057` (`E_INVALIDARG`): `2da4beb386509b77`, `369cbe906ea72764`, `2cc4c197ee29e291`, `02384a60fda6f2d0`, `6b82bc7d22016cb5`, `5dc3b25986622949`, `6f225b641c5b0708`
  - Tradução: `f133e35efed2a48a` (`GFX10 code at 0x1eb4: a lane mask exchanged where not every lane runs`)
- **Causa raiz (confirmada em [docs/fork-ray-tracing.md](fork-ray-tracing.md) e `diagnostics/timing-run-295s-2026-11-25.txt`):**
  - São os próprios **8 shaders de Ray Tracing / BVH** que aparecem também nos logs oficiais do `fxceless/victory-fork` em NVIDIA (1 dispatch/frame cada).
  - O Xbox Series X executa waves de **64 lanes** (`Wave64`), enquanto GPUs NVIDIA executam **32 lanes** (`Wave32`). Quando o DXIL gerado exige `WaveSize(64)` ou troca máscaras de lanes entre metades dentro de um branch divergente, o driver NVIDIA recusa com `E_INVALIDARG (0x80070057)`.
- **Contorno recomendado (sem RTX):**
  - Manter `VICTORY_BVH_BUILDER` **desligado** e usar o substituto de iluminação indireta portado do `VIctory-7900XTX` / `VIctory-Belobug-AMD`:
    - `VICTORY_AMBIENT=0.8` (ilumina sombras, pele e interiores sem custo de RT)
    - `VICTORY_AMBIENT_AIR=1.5` (remove o véu branco/marrom estourado da névoa volumétrica interna).

### 3. Tabelas Dinâmicas Recusadas (`dropped draws`) e Otimização de GPU (`Run 300`)
- **Causa raiz (`fxceless/victory-fork` Runs 299–300, commits `4d0c634` e `988aa41`):**
  - O anel de slots dinâmicos de descritores tem `262.144` entradas (limite compartilhado dentro dos `1.000.000` slots em NVIDIA).
  - Um bug na busca de blocos livres não encontrava espaços contínuos que cruzavam o ponto de retorno (*wraparound*) do ponteiro do anel, recusando tabelas mesmo havendo espaço livre e derrubando draws.
- **Solução aplicada:**
  - Merge completo de `upstream/main` até **`988aa41`** (trazendo o fix `4d0c634`, fix de `drvwatch` `ca8ce8a`, fix de `xgamesave` `6a42ed2` e `VICTORY_CARD_SYNC_BATCH=1` `6aed078`, que reduziu a lista de *send-and-hash* na GPU de `13,2 ms` para **`4,5 ms`** no Run 300).

### 4. Mensagens Inofensivas / Normais no Console
- **`host view heap capped at 1000000`:** Limite físico de Direct3D 12 em placas NVIDIA (Resource Binding Tier 2/3 cap). O tradutor já protege todos os índices (`set_view_heap_limit`) apontando acessos fora do limite para o slot nulo final, evitando TDR.
- **`slot=0x218` (29× no boot):** Método D3D12.X do console ainda sem especificação pública; o jogo ignora `E_NOTIMPL` de forma limpa.
- **`a texture picked by index changed after its upload`:** Indica que o sistema anti-pele-preta (`VICTORY_HEAP_RECHECK`) funcionou e atualizou a textura após o streaming do jogo gravar os pixels.
- **`rpcrt4.dll refused` e `clzero emulated`:** Isolamento offline ativo + emulação normal de instrução AMD em CPU Intel.
