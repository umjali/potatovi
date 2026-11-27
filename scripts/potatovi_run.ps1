# ============================================================================
# PotatoVI Launcher v7.1-Phase4 GDK-SPLIT-MEM (ReBAR GPU_UPLOAD + Port1 Table-CBV + DiffSync + Coalesced Alias)
# Reads game_dir / cache_dir / data_dir from victory.toml in the repo root.
# ============================================================================
param(
    [string]$Game = "",
    [ValidateSet("low", "mid", "high", "visual", "baseline", "diag")]
    [string]$Profile = "mid",
    [ValidateSet("series-x", "series-s")]
    [string]$Console = "series-x",
    [string]$DisplayMode = "",
    [switch]$Hidden,
    [switch]$Capture
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Exe      = Join-Path $RepoRoot "target\release\victory.exe"
$DenyFile = Join-Path $RepoRoot "diagnostics\deny-raytracing-resolve.txt"

if (-not (Test-Path $Exe)) {
    Write-Error "Binary not found at $Exe. Build it first with: cargo build --release -p victory"
    exit 1
}

$TomlPath = Join-Path $RepoRoot "victory.toml"
$CacheDir = $env:VICTORY_CACHE_DIR
$DataDir  = $env:VICTORY_DATA_DIR
if (Test-Path $TomlPath) {
    $toml = Get-Content $TomlPath -Raw
    if (-not $Game -and $toml -match "game_dir\s*=\s*['""]([^'""]+)['""]") {
        $Game = Join-Path $Matches[1] "game_scarlett_master.exe"
    }
    if (-not $CacheDir -and $toml -match "cache_dir\s*=\s*['""]([^'""]+)['""]") {
        $CacheDir = $Matches[1]
    }
    if (-not $DataDir -and $toml -match "data_dir\s*=\s*['""]([^'""]+)['""]") {
        $DataDir = $Matches[1]
    }
}

if (-not $Game -or -not (Test-Path $Game)) {
    Write-Error "Game executable not found. Copy victory.example.toml to victory.toml and set game_dir, or pass -Game <path>."
    exit 1
}

$EffectiveProfile = if ($Profile -eq "visual") { "mid" } else { $Profile }

Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | Remove-Item -ErrorAction SilentlyContinue

if ($CacheDir) { $env:VICTORY_CACHE_DIR = $CacheDir }
if ($DataDir)  { $env:VICTORY_DATA_DIR  = $DataDir }

$env:VICTORY_NO_LOOPBACK = "1"
$env:VICTORY_FPS_COUNTER = "1"

function Set-SeriesXCoreFlags {
    if (Test-Path $DenyFile) {
        $env:VICTORY_DENY_PIPELINES_FILE = $DenyFile
    }
    $env:VICTORY_PIPELINE_WORKERS    = "4"
    $env:VICTORY_LIBRARY_LOCK        = "1"
    $env:VICTORY_LIBRARY_TRIM        = "0"
    $env:VICTORY_PIPELINE_WAIT_MS    = "250"
    $env:VICTORY_TEXTURE_NO_WAIT     = "1"
    $env:VICTORY_LRU_EVICT           = "0"
    $env:VICTORY_D3D12_BACKGROUND    = "0"
    $env:VICTORY_LATE_WAIT           = "2"
    $env:VICTORY_SCRATCH_SPARE_MB    = "64"
    $env:VICTORY_PORT_CONSTANTS      = "1"
    $env:VICTORY_PORT_TABLE_CBV      = "1"
    $env:VICTORY_PORT_DESCRIPTORS    = "1"
    $env:VICTORY_SYNC_BESIDE         = "1"
    $env:VICTORY_HEAP_SYNC_CUT       = "1"
    $env:VICTORY_OCCLUSION           = "1"
    $env:VICTORY_MASKED_PATCH        = "1"
    $env:VICTORY_MESH_LAUNCH         = "1"
    $env:VICTORY_SHADER_FAST_BITS    = "24"
    $env:VICTORY_SEGMENTS_ACROSS     = "1"
    $env:VICTORY_BVH_NO_HIT          = "1"
    $env:VICTORY_MERGE_RUNS          = "4096"
    $env:VICTORY_WINDOW_UPLOAD       = "1"
    $env:VICTORY_COPY_CHANGED        = "1"
    $env:VICTORY_REMAP_SPLIT         = "late"
    $env:VICTORY_AMBIENT             = "constant:0.8"
    $env:VICTORY_AMBIENT_AIR         = "1.5"
    $env:VICTORY_TEXTURE_GUARD       = "1"
    $env:VICTORY_BAKE_SOURCES        = "full"
    $env:VICTORY_BAKE_TEXTURES_MS    = "4000"
    $env:VICTORY_EARLY_TEXTURES_MS   = "30"
    $env:VICTORY_TEXTURE_BACK        = "1"
    $env:VICTORY_INPLACE             = "1"
    $env:VICTORY_INPLACE_MB          = "640"
    $env:VICTORY_CARD_METER          = "1"
    $env:VICTORY_CARD_BUFFERS_MIN_MB = "1"
    $env:VICTORY_CARD_FETCH_INFLIGHT = "1"
    $env:VICTORY_CARD_REHASH_RUNS    = "1"
    $env:VICTORY_QUEUE2              = "3"
    $env:VICTORY_QUEUE2_LANDING_MB   = "32"
    $env:VICTORY_WIDE_BACK           = "1"
    $env:VICTORY_WIDE_MERGE          = "1"
    $env:VICTORY_BACK_OWN_VIEW       = "1"
    $env:VICTORY_DIRTY_4K            = "1"
    $env:VICTORY_GATHER_SEGMENTS     = "1"
    $env:VICTORY_VIEWS_REMADE_QUIET  = "1"
    $env:VICTORY_TEXTURE_CATCHUP     = "1"
    $env:VICTORY_HEAP_RECHECK        = "1"
    $env:VICTORY_HEAP_RECHECK_EVERY  = "60"
    $env:VICTORY_HEAP_WORKER         = "1"
    $env:VICTORY_REAPER              = "1"
    $env:VICTORY_RETIRE_LEAN         = "1"
    $env:VICTORY_HEAP_LOCKS          = "1"
    $env:VICTORY_TABLE_STAGES        = "1"
    $env:VICTORY_PARALLEL_REFRESH    = "1"
    $env:VICTORY_WIDE_REFRESH        = "1"
    $env:VICTORY_LIGHT_REFRESH       = "1"
    $env:VICTORY_SETTLE_ROOM         = "1"
    $env:VICTORY_RELAY               = "2"
    $env:VICTORY_HEAP_PASS_MARKED    = "1"
    $env:VICTORY_LOOKUP_CACHE        = "1"
    $env:VICTORY_LIST_REUSE          = "1"
    $env:VICTORY_CARD_HASH_LEN       = "1"
    $env:VICTORY_CARD_HASH_WIDE      = "1"
    $env:VICTORY_CARD_SYNC_BATCH     = "1"
    $env:VICTORY_JOIN_COPIES         = "1"
    $env:VICTORY_FAST_CORES          = "1"
}

if ($EffectiveProfile -eq "low") {
    Set-SeriesXCoreFlags
    $env:VICTORY_OUTPUT                   = "1920x1080"
    $env:VICTORY_RENDER_SCALE             = "0.2334"
    $env:VICTORY_DISPLAY_MODE             = if ($DisplayMode) { $DisplayMode } else { "1920x1080" }
    $env:VICTORY_FPS_SCALE                = "2"
    $env:VICTORY_VSYNC                    = "0"
    $env:VICTORY_LOW_DRAW_DISTANCE        = "1"
    $env:VICTORY_MAX_TEX_DIM              = "128"
    $env:VICTORY_LOD_BIAS                 = "2.0"
    $env:VICTORY_LEVELS_ON_DEMAND         = "1"
    $env:VICTORY_LEVELS_MIN_KB            = "64"
    $env:VICTORY_TILES_SMALL_WHEN_FULL_MB = "64"
    $env:VICTORY_LOW_MEM                  = "1"
    $env:VICTORY_CARD_BUFFERS_MB          = "640"
    $env:VICTORY_CARD_WINDOWS_MB          = "192"
    $env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "512"
    $env:VICTORY_TEXTURE_BUDGET_MB        = "512"
    $env:VICTORY_TEXTURE_ROOM_PERCENT     = "82"
    $env:VICTORY_TEXTURE_STAGE_MB         = "64"
    $env:VICTORY_TEXTURE_STAGE_MS         = "150"
    $env:VICTORY_STAGING_POOL_MB          = "48"
    $env:VICTORY_KEEP_SNAPSHOTS_MB        = "48"
} elseif ($EffectiveProfile -eq "mid" -or $EffectiveProfile -eq "diag") {
    Set-SeriesXCoreFlags
    $env:VICTORY_OUTPUT                   = "1920x1080"
    $env:VICTORY_RENDER_SCALE             = "0.3334"
    $env:VICTORY_DISPLAY_MODE             = if ($DisplayMode) { $DisplayMode } else { "1920x1080" }
    $env:VICTORY_FPS_SCALE                = "2"
    $env:VICTORY_VSYNC                    = "0"
    $env:VICTORY_LOW_DRAW_DISTANCE        = "1"
    $env:VICTORY_MAX_TEX_DIM              = "256"
    $env:VICTORY_LOD_BIAS                 = "1.0"
    $env:VICTORY_LEVELS_ON_DEMAND         = "1"
    $env:VICTORY_LEVELS_MIN_KB            = "128"
    $env:VICTORY_TILES_SMALL_WHEN_FULL_MB = "64"
    $env:VICTORY_CARD_BUFFERS_MB          = "640"
    $env:VICTORY_CARD_WINDOWS_MB          = "192"
    $env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "1024"
    $env:VICTORY_TEXTURE_BUDGET_MB        = "1024"
    $env:VICTORY_TEXTURE_ROOM_PERCENT     = "85"
    $env:VICTORY_TEXTURE_STAGE_MB         = "64"
    $env:VICTORY_TEXTURE_STAGE_MS         = "150"
    $env:VICTORY_STAGING_POOL_MB          = "48"
    $env:VICTORY_KEEP_SNAPSHOTS_MB        = "48"
    if ($EffectiveProfile -eq "diag") {
        $env:VICTORY_CARD_ACCOUNTING = "1"
    }
} elseif ($EffectiveProfile -eq "high") {
    Set-SeriesXCoreFlags
    if ($DisplayMode) { $env:VICTORY_DISPLAY_MODE = $DisplayMode }
    $env:VICTORY_VSYNC                    = "0"
    $env:VICTORY_LEVELS_ON_DEMAND         = "1"
    $env:VICTORY_LEVELS_MIN_KB            = "256"
    $env:VICTORY_TILES_SMALL_WHEN_FULL_MB = "64"
    $env:VICTORY_CARD_BUFFERS_MB          = "512"
    $env:VICTORY_CARD_WINDOWS_MB          = "0"
    $env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "1024"
    $env:VICTORY_TEXTURE_BUDGET_MB        = "1024"
    $env:VICTORY_TEXTURE_ROOM_PERCENT     = "85"
    $env:VICTORY_TEXTURE_STAGE_MB         = "64"
    $env:VICTORY_TEXTURE_STAGE_MS         = "150"
    $env:VICTORY_STAGING_POOL_MB          = "48"
    $env:VICTORY_KEEP_SNAPSHOTS_MB        = "48"
} elseif ($DisplayMode) {
    $env:VICTORY_DISPLAY_MODE = $DisplayMode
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

$exeItem = Get-Item $Exe
$sha = [System.Security.Cryptography.SHA256]::Create()
$fs = [System.IO.File]::OpenRead($Exe)
try { $exeHash = ([BitConverter]::ToString($sha.ComputeHash($fs)) -replace '-', '').Substring(0, 12) } finally { $fs.Dispose(); $sha.Dispose() }
$nowStr  = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")

$banner = New-Object System.Collections.Generic.List[string]
$banner.Add("========================================================================")
$banner.Add(" PotatoVI v7.1-Phase4 GDK-SPLIT-MEM (ReBAR GPU_UPLOAD + Port1 Table-CBV + DiffSync + Coalesced Alias + GdkMemClass) - Start: $nowStr")
$banner.Add(" Profile: $($EffectiveProfile.ToUpper()) | Console: $Console | RTX: OFF (0)")
$banner.Add(" Binary:  $Exe ($($exeItem.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss')) | SHA256: $exeHash)")
$banner.Add(" Active VICTORY_* variables:")
Get-ChildItem Env:VICTORY_* | Sort-Object Name | ForEach-Object {
    $banner.Add("   $($_.Name) = $($_.Value)")
}
$banner.Add("========================================================================")

[System.IO.File]::WriteAllLines($Log, $banner, [System.Text.UTF8Encoding]::new($false))

if ($Hidden) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = "cmd.exe"
    $psi.Arguments = "/d /c `"`"$Exe`" run `"$Game`" --execute --console $Console >> `"$Log`" 2>&1`""
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    [void][System.Diagnostics.Process]::Start($psi)
} else {
    foreach ($line in $banner) { Write-Host $line -ForegroundColor Cyan }
    $PSNativeCommandUseErrorActionPreference = $false
    $ErrorActionPreference = "Continue"
    & $Exe run $Game --execute --console $Console 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $Log -Append
    Write-Host "Exited with $LASTEXITCODE" -ForegroundColor Yellow
}
