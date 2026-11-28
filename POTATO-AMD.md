# POTATO-AMD

Esta branch é o código que usamos num PC **AMD (Ryzen 5 5600G + RX 6750 XT, RDNA2)** para rodar o título de Xbox Series. Ela **não** deriva da `main` do PotatoVI: é o **cool_fox** (fork do VIctory, base `472e841`) com as mudanças abaixo. Foi posta aqui inteira porque é o jeito garantido de ter a mesma performance que medimos; para levar partes à `main`, use as descrições e os arquivos citados.

Licença: GPL-3.0-or-later, como o VIctory. Créditos: Marvisak/VIctory, codec-d/cool_fox, Belobug/VIctory-Belobug-AMD (portes 2/6/7 e UP_QUEUE), edsuuu/VI-BR-PORT, vix0e0e/VIctory-LITE, crossducking/RAZDA4A-XEN.

## Resultado

Mundo aberto, save perto de uma casa (~5–6 mil draws por quadro), perfil Series S, saída 1600x900, upscaler do próprio jogo:

| Etapa | Tempo por quadro (mediana) |
|---|---|
| cool_fox com as opções AMD recomendadas | ~85 ms |
| + fila de cópia (UP_QUEUE) | ~78 ms |
| + LTO/CPU nativa + mimalloc | ~75 ms |
| + guarda de texturas no Series S | ~71–75 ms |
| + leitura sob demanda | ~70–75 ms |
| + portes 2/6/7 do Belobug | ~−2,5 ms |
| + PGO | **~66–70 ms (~14–15 fps), p90 ~80 ms** |

O gargalo é a CPU: no mundo o processo ocupa ~5,5 de 6 núcleos e a GPU fica ociosa boa parte do quadro. Ruído entre runs iguais: ±3–4 ms.

## O que mudou em relação ao cool_fox

### Compilação
- **Perfil `fast`** (`Cargo.toml`): `inherits = "release"`, `lto = "fat"`, `codegen-units = 1`. Compile com `-C target-cpu=native` (~4%).
- **mimalloc** como alocador global (`apps/victory/src/main.rs`, só fora do build `diagnostics`): a tradução faz muitas alocações pequenas em várias threads (~3–6 ms).
- **PGO**: recurso `pgo-dump` (`apps/victory`) grava o perfil a cada 30 s via `__llvm_profile_write_file` (o processo costuma ser encerrado à força e perderia o perfil). Ganho ~3 ms e picos bem menores. Ver "Como compilar".

### Leitura sob demanda — `VICTORY_LAND_ON_DEMAND=1` (`crates/victory-gpu/src/ondemand.rs`)
O relay copia de volta para a memória do jogo, todo quadro, o que os shaders escreveram. Medimos (sonda `readprobe.rs`, só `diagnostics`) que o jogo lê ~1% desses blocos antes de serem sobrescritos. Agora o pouso só atualiza o lado CPU da cópia e marca os bytes mudados num bitmap por bloco de 64 KiB; a vista do jogo (e os aliases das mesmas páginas físicas) ficam `PAGE_NOACCESS`. No primeiro acesso, o tratador vetorizado de exceções (`watch.rs`) grava o bloco e devolve a proteção. Também grava antes de: guardas mudarem proteção, o kernel escrever (DirectStorage), mapeamentos mudarem, unmap. Bloco que não dá para fechar é gravado na hora. Ganho ~2–7 ms conforme a cena, p90 melhor, imagem igual.

### Fila de cópia — `VICTORY_UP_QUEUE=1` (`host/upq.rs`, `host/rec.rs`, do Belobug)
O que mudou nas cópias da placa sobe por uma fila de cópia própria, sem parar a fila de desenho.

### Portes do Belobug (~−2,5 ms juntos)
- **2 — `VICTORY_PORT_DESCRIPTORS=1`** (`port_descriptors.rs`, `victory-loader/src/descriptor_sites.rs`, gancho em `apps/victory/src/run.rs`): 6 instruções do título que gravam registros de descritores são desviadas **em memória** (bytes originais conferidos; nada muda no disco) para avisar o slot, em vez de varrer ~600 mil slots por quadro. O `memcpy/memmove` do título também marca o que copia para o heap. A sincronização do heap lê direto da memória do título com uma comparação AVX2 tolerante a falha de página (`safecopy.rs`).
- **6 — `VICTORY_PORT_GUARD=1`** (`watch.rs`): trava das guardas de escrita compartilhada entre falhas e refreshes, com posse por bloco de 64 KiB.
- **7 — `VICTORY_PORT_JOURNAL=1`** (`port_journal.rs`): registros dos heaps pedidos no envio; diário em 64 partes com trava própria.

### Outros
- **Guarda de texturas** no Series S (`TEXTURE_GUARD=1`, `TEXTURE_HOT=1`, `TEXTURE_HASH_EVERY=8`, opção nova em `texture.rs`): segue as escritas em vez de fazer hash de ~250 MB/quadro (~4–5 ms).
- **Teclado e mouse** (`victory-hle/src/modules/gameinput.rs`, `lifecycle.rs`): `VICTORY_MOUSE_LOOK=1` (cursor preso no centro, deslocamento = analógico direito; botão esq. = RT, dir. = LT; `VICTORY_MOUSE_SENS`), Shift esq. = L3 (correr), Espaço = A, Ctrl esq. = B, Q/E = LB/RB, Caps Lock = L3+R3, dirigindo W = RT e S = LT.
- **VI-BR-PORT**: correção de reserva de 32 bits (`xmem.rs`); skinning de RT cortado com RT desligado (`pipeline/make.rs`).
- **Luz ambiente com direção** (`ambient.rs`, `VICTORY_AMBIENT_SHAPE`), limite de ar com luz constante.
- **Espera por pipeline** (`pipeline/make.rs`): 500 ms nos primeiros 60 quadros e 8 ms depois, só no primeiro quadro que pede (`VICTORY_PIPELINE_WAIT_MS`); `VICTORY_RT_REFLECT=0` tira os reflexos do RT.
- Opções sem uso padrão: `VICTORY_LIMITED_RAM`, `VICTORY_COMMIT_FLOOR_MB` (`residency.rs`), `VICTORY_WIDE_THREADS` (`shadow.rs`), `VICTORY_HELPER_PRIORITY`, `VICTORY_SWEEP_ASYNC`, `VICTORY_BURY_ASYNC` (do VIctory-LITE, sem ganho medido aqui).
- Correções pequenas sem ganho medido, mas corretas: `shadow::card_dirty` só olha cópias tocadas; `HostHeap::keep_ref` não conta referência COM quando o slot não muda; o pouso varre o bitmap por palavra.
- Diagnóstico (`--features diagnostics`): contadores de tabelas de descritores (`draw::table_stats`) e a sonda de leitura.

## Como compilar

```powershell
# build otimizado (sem PGO)
$env:CARGO_ENCODED_RUSTFLAGS = '-Ctarget-cpu=native'
cargo build --profile fast --locked -p victory
# -> target\fast\victory.exe
```

PGO (opcional, ~3 ms e menos picos; refaça sempre que o código mudar):

```powershell
# 1) build instrumentado
$sep = [char]0x1f
$env:CARGO_TARGET_DIR = 'target-pgo-gen'
$env:CARGO_ENCODED_RUSTFLAGS = "-Ctarget-cpu=native$sep-Cprofile-generate=C:/pgo"
cargo build --profile fast --locked -p victory --features pgo-dump
# 2) jogue 5 min no mundo com esse exe e LLVM_PROFILE_FILE=C:\pgo\v-%p.profraw (uma vez sem e uma com RT)
# 3) junte (llvm-profdata vem com: rustup component add llvm-tools)
llvm-profdata merge -o C:\pgo\merged.profdata C:\pgo\v-*.profraw
# 4) build final
$env:CARGO_TARGET_DIR = 'target-pgo-use'
$env:CARGO_ENCODED_RUSTFLAGS = "-Ctarget-cpu=native$sep-Cprofile-use=C:/pgo/merged.profdata"
cargo build --profile fast --locked -p victory
```

(No Git Bash, `RUSTFLAGS` quebra em caminhos com espaço; por isso `CARGO_ENCODED_RUSTFLAGS` com o separador `0x1f`.)

## Como rodar

```powershell
.\scripts\Start-PotatoAMD.ps1 -GameDir 'D:\Jogos\SeuDump' -Exe '.\target\fast\victory.exe'
```

O script define todas as opções medidas. Bloqueie a rede do `victory.exe` e do título no firewall; as opções de rede do runtime são uma camada extra.

## Limites conhecidos (RDNA2)

- **THIN** (`VICTORY_THIN=1`): com `RELAY=2` a placa cai; com `RELAY=1` é estável mas mais lento numa CPU de 6 núcleos. Fica desligado.
- **Views raw nulas**: ~725–790 por quadro (buffer raw que não começa em 16 bytes vira view nula: geometria some, provavelmente folhagem/objetos piscando). Tentado: `move_raw` também nos slots de `ListViews` (sem efeito) e a view sobre `shadow::exact` como no PotatoVI 95693c72 (nulos somem, mas a placa travou na entrada do mundo, 2 de 2): revertido. Em aberto.
- **FidelityFX do console** ghosteia aqui: use `VICTORY_UPSCALER=6`.
- **Onde a CPU vai**: `ExecuteIndirect` (o título faz um por desenho, contagem 1) → `draw::State::bind` → `tables` (montagem das tabelas de descritores) ~0,9 núcleo; dos ~103 ms/quadro montando tabelas, ~94 ms são criação de descritores e ~9 ms preparo de recursos. Por conteúdo, ~30% das tabelas montadas (as pequenas, ~12% dos descritores) repetem uma recente: um cache entre listas daria ~3–5 ms.
- Rodar outro processo pesado ao mesmo tempo derruba muito (6 núcleos já estão cheios).
