# ============================================================================
# PotatoVI Launcher v5.0 (Belobug a-publier 4eb6cfd + PotatoVI 6GB/16GB/Offline)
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
$Exe = Join-Path $RepoRoot "target\release\victory.exe"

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
    $env:VICTORY_PORT_CONSTANTS    = "1"
    $env:VICTORY_PORT_DESCRIPTORS  = "1"
    $env:VICTORY_PORT_CBV          = "0"
    $env:VICTORY_PORT_GUARD        = "1"
    $env:VICTORY_PORT_JOURNAL      = "1"
    $env:VICTORY_LATE_WAIT           = "2"
    $env:VICTORY_SHOW_AFTER          = "1"
    $env:VICTORY_RESIDENCY           = "1"
    $env:VICTORY_D3D12_BACKGROUND    = "0"
    $env:VICTORY_PIPELINE_WORKERS    = "1"
    $env:VICTORY_LIBRARY_LOCK        = "1"
    $env:VICTORY_LIBRARY_TRIM        = "0"
    $env:VICTORY_PIPELINE_WAIT_MS    = "25"
    $env:VICTORY_SCREEN_WAIT_MS      = "50"
    $env:VICTORY_WAIT_RESIDENT       = "0"
    $env:VICTORY_UNDER_WIDE          = "0"
    $env:VICTORY_LAND_ECHO           = "0"
    $env:VICTORY_CARD_AWAKE          = "0"
    $env:VICTORY_AMBIENT             = "constant:0.8"
    $env:VICTORY_AMBIENT_AIR         = "1.5"
    $env:VICTORY_TEXTURE_GUARD       = "0"
    $env:VICTORY_TEXTURE_BACK        = "1"
    $env:VICTORY_THIN                = "0"
    $env:VICTORY_UPLOAD_AHEAD        = "0"
    $env:VICTORY_TEXTURE_NO_WAIT     = "1"
    $env:VICTORY_RELAY               = "2"
    $env:VICTORY_RELAY_COPY          = "1"
    $env:VICTORY_WIDE_BACK           = "1"
    $env:VICTORY_CARD_BUFFERS_MIN_MB = "1"
    $env:VICTORY_CARD_STEPS          = "2"
    $env:VICTORY_CARD_REHASH_RUNS    = "1"
    $env:VICTORY_INDIRECT_WINDOW     = "1"
    $env:VICTORY_INDIRECT_BATCH      = "2"
    $env:VICTORY_JOIN_COPIES         = "1"
    $env:VICTORY_MAP_THREADS         = "1"
    $env:VICTORY_TITLE_PRIORITIES    = "0"
    $env:VICTORY_FAST_CORES          = "1"
}

if ($EffectiveProfile -eq "low") {
    Set-SeriesXCoreFlags
    $env:VICTORY_OUTPUT                   = "1280x720"
    $env:VICTORY_RENDER_SCALE             = "0.5"
    $env:VICTORY_DISPLAY_MODE             = if ($DisplayMode) { $DisplayMode } else { "1280x720" }
    $env:VICTORY_VSYNC                    = "0"
    $env:VICTORY_MAX_TEX_DIM              = "128"
    $env:VICTORY_LEVELS_ON_DEMAND         = "1"
    $env:VICTORY_LEVELS_MIN_KB            = "64"
    $env:VICTORY_TILES_SMALL_WHEN_FULL_MB = "64"
    $env:VICTORY_LOW_MEM                  = "1"
    $env:VICTORY_CARD_BUFFERS_MB          = "448"
    $env:VICTORY_CARD_WINDOWS_MB          = "0"
    $env:VICTORY_WINDOW_BUDGET_MB         = "1024"
    $env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "512"
    $env:VICTORY_TEXTURE_BUDGET_MB        = "512"
    $env:VICTORY_TEXTURE_ROOM_PERCENT     = "82"
} elseif ($EffectiveProfile -eq "mid" -or $EffectiveProfile -eq "diag") {
    Set-SeriesXCoreFlags
    $env:VICTORY_OUTPUT                   = "1280x720"
    $env:VICTORY_RENDER_SCALE             = "0.5"
    $env:VICTORY_DISPLAY_MODE             = if ($DisplayMode) { $DisplayMode } else { "1280x720" }
    $env:VICTORY_VSYNC                    = "0"
    $env:VICTORY_LEVELS_ON_DEMAND         = "1"
    $env:VICTORY_LEVELS_MIN_KB            = "256"
    $env:VICTORY_TILES_SMALL_WHEN_FULL_MB = "64"
    $env:VICTORY_CARD_BUFFERS_MB          = "448"
    $env:VICTORY_CARD_WINDOWS_MB          = "0"
    $env:VICTORY_WINDOW_BUDGET_MB         = "1536"
    $env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "1024"
    $env:VICTORY_TEXTURE_BUDGET_MB        = "1800"
    $env:VICTORY_TEXTURE_ROOM_PERCENT     = "88"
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
    $env:VICTORY_CARD_BUFFERS_MB          = "320"
    $env:VICTORY_CARD_WINDOWS_MB          = "0"
    $env:VICTORY_WINDOW_BUDGET_MB         = "1280"
    $env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "1024"
    $env:VICTORY_TEXTURE_BUDGET_MB        = "1200"
    $env:VICTORY_TEXTURE_ROOM_PERCENT     = "85"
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
$banner.Add(" PotatoVI Launcher v5.1 NVIDIA-HARDENED (PORTS 1/2/6/7 + 1-WORKER + LIB_LOCK + 25ms WAIT) - Start: $nowStr")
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
