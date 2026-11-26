# PotatoVI — Low-End Compatibility Launcher (6 GB VRAM / 16 GB RAM, 100% Offline)
# Reads game_dir / cache_dir / data_dir from victory.toml in the repo root by default.
param(
    [string]$Game = "",
    [ValidateSet("series-x", "series-s")]
    [string]$Console = "series-x",
    [string]$DisplayMode = "854x480",
    [int]$MaxTexDim = 512,
    [int]$VramBudgetMb = 5200,
    [switch]$RayTracing,
    [switch]$Diag,
    [switch]$Capture
)

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Exe = if ($Diag) {
    Join-Path $RepoRoot "target\diag\victory.exe"
} else {
    Join-Path $RepoRoot "target\release\victory.exe"
}

if (-not (Test-Path $Exe)) {
    Write-Error "Binary not found at $Exe. Build it first with: cargo build --release -p victory"
    exit 1
}

# Read paths from victory.toml if -Game was not explicitly passed
$TomlPath = Join-Path $RepoRoot "victory.toml"
if (-not $Game -and (Test-Path $TomlPath)) {
    $toml = Get-Content $TomlPath -Raw
    if ($toml -match "game_dir\s*=\s*['""]([^'""]+)['""]") {
        $Game = Join-Path $Matches[1] "game_scarlett_master.exe"
    }
    if (-not $env:VICTORY_CACHE_DIR -and $toml -match "cache_dir\s*=\s*['""]([^'""]+)['""]") {
        $env:VICTORY_CACHE_DIR = $Matches[1]
    }
    if (-not $env:VICTORY_DATA_DIR -and $toml -match "data_dir\s*=\s*['""]([^'""]+)['""]") {
        $env:VICTORY_DATA_DIR = $Matches[1]
    }
}

if (-not $Game -or -not (Test-Path $Game)) {
    Write-Error "Game executable not found. Copy victory.example.toml to victory.toml and set game_dir, or pass -Game <path>."
    exit 1
}

# Clear leftover switches so PotatoVI defaults apply cleanly
foreach ($v in "VICTORY_KEYS", "VICTORY_CAPTURE", "VICTORY_CAPTURE_FRAMES", "VICTORY_CAPTURE_WORLD", "VICTORY_DUMP_TARGETS", "VICTORY_RELAY", "VICTORY_LATE_WAIT", "VICTORY_WIDE_BACK", "VICTORY_DISPLAY_MODE", "VICTORY_CARD_BUFFERS_MB", "VICTORY_CARD_BUFFERS_MIN_MB", "VICTORY_CARD_BUFFERS_MIN_KB", "VICTORY_CARD_HASH_LEN", "VICTORY_PIPELINE_WORKERS", "VICTORY_PIPELINE_NORMAL_PRIO", "VICTORY_GROUP_SYNC", "VICTORY_INDIRECT_GATHER", "VICTORY_LEVELS_ON_DEMAND", "VICTORY_LEVELS_MIN_KB", "VICTORY_MAX_TEX_DIM", "VICTORY_VRAM_BUDGET_MB", "VICTORY_LOW_MEM", "VICTORY_TEXTURE_ROOM_PERCENT", "VICTORY_CARD_ROOM_FOR_TARGETS_MB", "VICTORY_JOIN_PARTS", "VICTORY_BACK_OWN_VIEW", "VICTORY_FAST_CORES", "VICTORY_FPS_COUNTER", "VICTORY_ASYNC_SUBMIT", "VICTORY_QUEUE2", "VICTORY_INDIRECT_WINDOW", "VICTORY_TEXTURE_NO_WAIT", "VICTORY_MERGE_GAP", "VICTORY_MERGE_RUNS", "VICTORY_STAGING_POOL", "VICTORY_COPY_PLAIN", "VICTORY_SHADER_OPT", "VICTORY_WINDOW_UPLOAD", "VICTORY_TEXTURE_BACK", "VICTORY_BVH_BUILDER", "VICTORY_KEEP_SNAPSHOTS_MB", "VICTORY_SWEEP", "VICTORY_CARD_REHASH_RUNS", "VICTORY_JOIN_COPIES", "VICTORY_PIPELINE_WAIT_MS", "VICTORY_D3D12_DRED") {
    Remove-Item "Env:$v" -ErrorAction SilentlyContinue
}

# 1. Strict 100% offline isolation (blocks external network and loopback)
$env:VICTORY_NO_LOOPBACK = "1"

# 2. Resolution & HUD FPS counter
if ($DisplayMode) {
    $env:VICTORY_DISPLAY_MODE = $DisplayMode
}
$env:VICTORY_FPS_COUNTER = "1"

# 3. PotatoVI Low-End Memory Manager (6 GB VRAM / 16 GB RAM)
$env:VICTORY_LOW_MEM = "1"
if ($VramBudgetMb -gt 0) {
    $env:VICTORY_VRAM_BUDGET_MB = "$VramBudgetMb"
}
$env:VICTORY_TEXTURE_ROOM_PERCENT = "94"
$env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "512"
$env:VICTORY_LEVELS_ON_DEMAND = "1"
$env:VICTORY_LEVELS_MIN_KB = "16"
if ($MaxTexDim -gt 0) {
    $env:VICTORY_MAX_TEX_DIM = "$MaxTexDim"
}
$env:VICTORY_BAKE_TEXTURES_MS = "5000"
$env:VICTORY_EARLY_TEXTURES_MS = "2000"
$env:VICTORY_KEEP_SNAPSHOTS_MB = "128"
$env:VICTORY_PIPELINE_WORKERS = "4"
# Indirect-light stand-in (lights shaded characters and interiors without RT cost)
$env:VICTORY_AMBIENT = "0.8"

# Ocean height read-back so boats float properly
$env:VICTORY_TEXTURE_BACK = "1"
# Prevent VICTORY_RELAY=2 race with VICTORY_TEXTURE_BACK=1 (0x887A0007 on gameplay transition)
$env:VICTORY_RELAY = "0"
$env:VICTORY_LATE_WAIT = "2"

# 4. Safe CPU/GPU optimizations (cuts heap-pass, lookup, list-bind and hash bottlenecks)
$env:VICTORY_CARD_REHASH_RUNS = "1"
$env:VICTORY_CARD_HASH_LEN = "1"
$env:VICTORY_CARD_HASH_WIDE = "1"
$env:VICTORY_JOIN_COPIES = "1"
$env:VICTORY_FAST_CORES = "1"
$env:VICTORY_HEAP_PASS_MARKED = "1"
$env:VICTORY_LIST_REUSE = "1"
$env:VICTORY_LOOKUP_CACHE = "1"

if ($RayTracing) {
    $env:VICTORY_BVH_BUILDER = "1"
}

if ($Diag) {
    $env:VICTORY_D3D12_DRED = "1"
}

if ($Capture) {
    $Captures = Join-Path $RepoRoot "captures"
    New-Item -ItemType Directory -Force $Captures | Out-Null
    $env:VICTORY_CAPTURE = $Captures
    $env:VICTORY_CAPTURE_WORLD = "1"
    $env:VICTORY_DUMP_TARGETS = "1"
    $env:VICTORY_D3D12_DRED = "1"
}

$LogDir = if ($env:VICTORY_DATA_DIR) { Split-Path -Parent $env:VICTORY_DATA_DIR } else { $RepoRoot }
$Log = Join-Path $LogDir "potatovi-latest.log"
$ModeLabel = if ($DisplayMode) { $DisplayMode } else { "3840x2160 (native)" }
$RtLabel = if ($RayTracing) { "ON" } else { "OFF" }

Write-Host "Starting PotatoVI ($Exe) | Res: $ModeLabel | MaxTex: ${MaxTexDim}px | RT: $RtLabel | Offline: ON"
Write-Host "Log: $Log"
& $Exe run $Game --execute --console $Console 2>&1 | Tee-Object -FilePath $Log
Write-Host "Exited with $LASTEXITCODE"
