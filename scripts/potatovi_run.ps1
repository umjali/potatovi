# ============================================================================
# PotatoVI Unified Launcher v8.2 (Public Script)
# - Reads game_dir / cache_dir / data_dir from victory.toml in the repo root.
# - Supports in-game F1 settings menu (potatovi-settings.txt + live toggles).
# ============================================================================
param(
    [string]$Game = "",
    [ValidateSet("", "low", "mid", "high", "visual", "baseline", "diag", "potato")]
    [string]$Profile = "",
    [ValidateSet("", "series-x", "series-s")]
    [string]$Console = "",
    [string]$DisplayMode = "",
    [int]$DelaySeconds = 0,
    [switch]$Hidden
)

$ErrorActionPreference = "Stop"

if ($DelaySeconds -gt 0) {
    Start-Sleep -Seconds $DelaySeconds
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ExeDiag  = Join-Path $RepoRoot "target\diag\PotatoVI.exe"
$ExeFast  = Join-Path $RepoRoot "target\fast\PotatoVI.exe"
$ExeRel   = Join-Path $RepoRoot "target\release\PotatoVI.exe"
$Exe      = if ($Profile -eq "diag" -and (Test-Path $ExeDiag)) { $ExeDiag } elseif (Test-Path $ExeFast) { $ExeFast } elseif (Test-Path $ExeRel) { $ExeRel } else { $ExeDiag }

if (-not (Test-Path $Exe)) {
    Write-Error "Binary not found at $Exe. Build it first with: cargo build --profile diag -p victory --features diagnostics"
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

$LogDir       = if ($DataDir) { Split-Path -Parent $DataDir } else { $RepoRoot }
$SettingsFile = Join-Path $LogDir "potatovi-settings.txt"
$Log          = Join-Path $LogDir "potatovi-latest.log"

$Saved = [ordered]@{}
if (Test-Path $SettingsFile) {
    foreach ($rawLine in Get-Content $SettingsFile) {
        $line = $rawLine.Trim()
        if (-not $line -or $line.StartsWith("#")) { continue }
        $idx = $line.IndexOf("=")
        if ($idx -gt 0) {
            $k = $line.Substring(0, $idx).Trim()
            $v = $line.Substring($idx + 1).Trim()
            if ($k.StartsWith("VICTORY_")) { $Saved[$k] = $v }
        }
    }
}

$ResolvedProfile = if ($Profile) {
    $Profile
} elseif ($Saved.Contains("VICTORY_MENU_PRESET") -and $Saved["VICTORY_MENU_PRESET"]) {
    $Saved["VICTORY_MENU_PRESET"]
} else {
    "low"
}
$EffectiveProfile = if ($ResolvedProfile -eq "visual") { "mid" } else { $ResolvedProfile }

$EffectiveConsole = if ($Console) {
    $Console
} elseif ($Saved.Contains("VICTORY_MENU_CONSOLE") -and $Saved["VICTORY_MENU_CONSOLE"]) {
    $Saved["VICTORY_MENU_CONSOLE"]
} elseif ($EffectiveProfile -eq "high") {
    "series-x"
} else {
    "series-s"
}

Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | Remove-Item -ErrorAction SilentlyContinue

if ($CacheDir) { $env:VICTORY_CACHE_DIR = $CacheDir }
if ($DataDir)  { $env:VICTORY_DATA_DIR  = $DataDir }
$env:VICTORY_MENU_FILE    = $SettingsFile
$env:VICTORY_MENU_PLAY    = $PSCommandPath
$env:VICTORY_MENU_PRESET  = $EffectiveProfile
$env:VICTORY_MENU_CONSOLE = $EffectiveConsole
$env:VICTORY_NO_WATCHDOG  = "1"
$env:VICTORY_PANEL        = "1"
$env:VICTORY_FPS_LINE     = "1"

function Set-NvidiaCoreFlags {
    $env:VICTORY_D3D12_DRED               = "light"
    $env:VICTORY_LIBRARY_LOCK             = "1"
    $env:VICTORY_LIBRARY_SAVE_LIVE        = "0"
    $env:VICTORY_SKIP_PIPELINES           = "1382c87722df533b,4ad6ea7a75ec2098"
    $env:VICTORY_PIPELINE_WORKERS         = "2"
    $env:VICTORY_LIBRARY_TRIM             = "0"
    $env:VICTORY_D3D12_BACKGROUND         = "0"
    $env:VICTORY_PIPELINE_WAIT_MS         = "80"
    $env:VICTORY_SAMPLER_ORDER            = "1"
    $env:VICTORY_SYNC_IN_PLACE            = "1"
    $env:VICTORY_SYNC_FINE                = "1"
    $env:VICTORY_SPANS_QUICK              = "1"
    $env:VICTORY_PASSES_HOT               = "1"
    $env:VICTORY_DYNAMIC_SLOTS            = "262144"
    $env:VICTORY_TEXBACK_ASYNC            = "1"
    $env:VICTORY_KEEP_FREED               = "0"
    $env:VICTORY_TEXTURE_BLOCK_MB         = "16"
    $env:VICTORY_RIPE_BLOCKS              = "2"
    $env:VICTORY_WINDOW_KB                = "4096"
    $env:VICTORY_WINDOW_TAILS             = "0"
    $env:VICTORY_WINDOWS_BAR_MB           = "0"
    $env:VICTORY_KEEP_SNAPSHOTS_MB        = "64"
    $env:VICTORY_AUTO_WARM                = "1"
    $env:VICTORY_RT_MISS                  = "1"
    $env:VICTORY_SKIP_RT_SHADOW           = "1"
    $env:VICTORY_SKIP_FX                  = "1"
    $env:VICTORY_STRIP_PASSES             = "mirror,shadows,vfx,puddle,trail,fx"
    $env:VICTORY_LAND_THREADS             = "6"
    $env:VICTORY_FILL_TITLE               = "1"
    $env:VICTORY_LATE_WAIT_LISTS          = "512"
    $env:VICTORY_CARD_STEPS               = "2"
    $env:VICTORY_CARD_COMPARE_JOIN        = "1"
    $env:VICTORY_CARD_REHASH_RUNS         = "1"
    $env:VICTORY_RELAY                    = "2"
    $env:VICTORY_RELAY_COPY               = "1"
    $env:VICTORY_WIDE_BACK                = "1"
    $env:VICTORY_THIN                     = "0"
    $env:VICTORY_PORT_CONSTANTS           = "1"
    $env:VICTORY_INPLACE                  = "2"
    $env:VICTORY_INPLACE_VIEWS            = "1"
    $env:VICTORY_INPLACE_CHUNK_KB         = "2048"
    $env:VICTORY_INPLACE_MB               = "512"
    $env:VICTORY_PORT_CBV                 = "2"
    $env:VICTORY_EARLY_DEPTH              = "1"
    $env:VICTORY_SHOW_AFTER               = "1"
    $env:VICTORY_ASYNC_SUBMIT             = "0"
    $env:VICTORY_AMBIENT                  = "0.8"
    $env:VICTORY_AMBIENT_ONCE             = "1"
    $env:VICTORY_AMBIENT_SPECULAR         = "1"
    $env:VICTORY_AMBIENT_AIR              = "1.5"
    $env:VICTORY_PIPELINE_BOOK            = "1"
    $env:VICTORY_CARD_AWAKE               = "1"
    $env:VICTORY_TEXTURE_NO_WAIT          = "1"
    $env:VICTORY_TEXTURE_SHORT_HOLD       = "1"
    $env:VICTORY_JOIN_COPIES              = "1"
    $env:VICTORY_INDIRECT_WINDOW          = "1"
    $env:VICTORY_INDIRECT_BATCH           = "2"
    $env:VICTORY_MAP_THREADS              = "1"
    $env:VICTORY_TITLE_PRIORITIES         = "0"
    $env:VICTORY_OWN_UPSCALER             = "1"
    $env:VICTORY_VSYNC                    = "0"
    $env:VICTORY_CARD_BUFFERS_MB          = "128"
    $env:VICTORY_MEMORY_CARD_MB           = "64"
    $env:VICTORY_CARD_ROOM_FOR_TARGETS_MB = "384"
    $env:VICTORY_KEEP_SHOWN               = "2"
    $env:VICTORY_CARD_WINDOWS_MB          = "0"
    $env:VICTORY_SCRATCH_SPARE_MB         = "192"
    $env:VICTORY_SEND_SPARE_MB            = "64"
    $env:VICTORY_CARD_CPU_HEAP            = "1"
    $env:VICTORY_SWEEP_ASYNC              = "1"
    $env:VICTORY_BURY_ASYNC               = "1"
    $env:VICTORY_WC_NO_BACK               = "1"
    $env:VICTORY_WC_NO_BACK_MIN_KB        = "1024"
    $env:VICTORY_JOIN_PARTS               = "1"
    $env:VICTORY_UPLOAD_AHEAD             = "1"
    if ($env:VICTORY_STREAMLINE_DIR -and (Test-Path (Join-Path $env:VICTORY_STREAMLINE_DIR "sl.interposer.dll"))) {
        $env:VICTORY_DLSS                 = "1"
        $env:VICTORY_DLSS_MODE            = "performance"
    }
}

if ($EffectiveProfile -eq "low" -or $EffectiveProfile -eq "potato") {
    Set-NvidiaCoreFlags
    $env:VICTORY_DISPLAY_MODE         = if ($DisplayMode) { $DisplayMode } else { "1920x1080" }
    $env:VICTORY_RENDER_SCALE         = "0.5"
    $env:VICTORY_LOD_BIAS             = "1.0"
    $env:VICTORY_CARD_BUFFERS_MIN_MB  = "1"
    $env:VICTORY_TEXTURE_ROOM_PERCENT = "94"
} elseif ($EffectiveProfile -eq "mid" -or $EffectiveProfile -eq "diag") {
    Set-NvidiaCoreFlags
    $env:VICTORY_DISPLAY_MODE         = if ($DisplayMode) { $DisplayMode } else { "1920x1080" }
    $env:VICTORY_RENDER_SCALE         = "0.5"
    $env:VICTORY_CARD_BUFFERS_MIN_KB  = "128"
    $env:VICTORY_TEXTURE_ROOM_PERCENT = "88"
} elseif ($EffectiveProfile -eq "high") {
    Set-NvidiaCoreFlags
    $env:VICTORY_DISPLAY_MODE         = if ($DisplayMode) { $DisplayMode } else { "1920x1080" }
    $env:VICTORY_CARD_BUFFERS_MIN_KB  = "64"
    $env:VICTORY_TEXTURE_ROOM_PERCENT = "90"
} elseif ($DisplayMode) {
    $env:VICTORY_DISPLAY_MODE = $DisplayMode
}

foreach ($k in $Saved.Keys) {
    if ($k -in @("VICTORY_MENU_PRESET", "VICTORY_MENU_CONSOLE", "VICTORY_MENU_FILE", "VICTORY_MENU_PLAY", "VICTORY_NO_LOOPBACK")) {
        continue
    }
    $v = $Saved[$k]
    if ([string]::IsNullOrEmpty($v)) {
        Remove-Item "Env:$k" -ErrorAction SilentlyContinue
    } else {
        Set-Item "Env:$k" $v
    }
}

$env:VICTORY_NO_LOOPBACK = "1"
if ($EffectiveProfile -eq "potato") {
    $env:VICTORY_DLSS_MODE            = "ultraperformance"
    $env:VICTORY_MAX_TEX_DIM          = "256"
    $env:VICTORY_LOD_BIAS             = "4.0"
    $env:VICTORY_LOW_DRAW_DISTANCE    = "1"
    $env:VICTORY_AMBIENT              = "constant:0.15"
    $env:VICTORY_AMBIENT_SPECULAR     = "0"
    $env:VICTORY_AMBIENT_AIR          = "0"
    $env:VICTORY_TEXTURE_ROOM_PERCENT = "94"
    $env:VICTORY_KEEP_SHOWN           = "2"
}
if ($env:VICTORY_DISPLAY_MODE -eq "1920x1080") {
    # Caps both >1080p SDR modes (0x0615c0f0 1440p and 0x0615c100 4K) on both
    # Series X and Series S so the title outputs true 1920x1080 SDR and DLSS
    # scales 960x540 (Performance) -> 1920x1080 instead of 4K.
    $env:VICTORY_SERIESX_1080P = "1"
    Remove-Item "Env:VICTORY_SERIESX_1440P" -ErrorAction SilentlyContinue
}
if ($env:VICTORY_DLSS -eq "1" -and $env:VICTORY_STREAMLINE_DIR -and (Test-Path (Join-Path $env:VICTORY_STREAMLINE_DIR "sl.interposer.dll"))) {
    $env:VICTORY_OWN_UPSCALER = "0"
    Remove-Item "Env:VICTORY_RENDER_SCALE" -ErrorAction SilentlyContinue
}

$exeItem = Get-Item $Exe
$sha = [System.Security.Cryptography.SHA256]::Create()
$fs = [System.IO.File]::OpenRead($Exe)
try { $exeHash = ([BitConverter]::ToString($sha.ComputeHash($fs)) -replace '-', '').Substring(0, 12) } finally { $fs.Dispose(); $sha.Dispose() }
$nowStr  = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")

$banner = New-Object System.Collections.Generic.List[string]
$banner.Add("========================================================================")
$banner.Add(" PotatoVI v9.16.0 (EARLY-Z + NVIDIA 16B RAW CBVS + VRAM PRESSURE EVICT + OFFLINE DXIL/SASS) - Start: $nowStr")
$banner.Add(" Profile: $($EffectiveProfile.ToUpper()) | Console: $EffectiveConsole | DynSlots: $($env:VICTORY_DYNAMIC_SLOTS)")
$banner.Add(" Binary:  $Exe ($($exeItem.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss')) | SHA256: $exeHash)")
$banner.Add(" Active VICTORY_* variables:")
Get-ChildItem Env:VICTORY_* | Sort-Object Name | ForEach-Object {
    $banner.Add("   $($_.Name) = $($_.Value)")
}
$banner.Add("========================================================================")

[System.IO.File]::WriteAllLines($Log, $banner, [System.Text.UTF8Encoding]::new($false))

$UsedList = if ($CacheDir) { Join-Path $CacheDir "pipelines\early-pipelines.txt" } else { "" }
if ($env:VICTORY_AUTO_WARM -ne "0" -and $UsedList -and (Test-Path $UsedList)) {
    if ($Hidden) {
        $wpsi = New-Object System.Diagnostics.ProcessStartInfo
        $wpsi.FileName = "cmd.exe"
        $wpsi.Arguments = "/d /c `"`"$Exe`" warm --used --jobs 4 >> `"$Log`" 2>&1`""
        $wpsi.UseShellExecute = $false
        $wpsi.CreateNoWindow = $true
        $wp = [System.Diagnostics.Process]::Start($wpsi)
        if ($wp) { $wp.WaitForExit(180000) | Out-Null }
    } else {
        Write-Host "[PotatoVI] Checking incremental shader warmup..." -ForegroundColor DarkCyan
        $PSNativeCommandUseErrorActionPreference = $false
        & $Exe warm --used --jobs 4 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $Log -Append
    }
}

if ($Hidden) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = "cmd.exe"
    $psi.Arguments = "/d /c `"`"$Exe`" run `"$Game`" --execute --console $EffectiveConsole >> `"$Log`" 2>&1`""
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    [void][System.Diagnostics.Process]::Start($psi)
} else {
    foreach ($line in $banner) { Write-Host $line -ForegroundColor Cyan }
    $PSNativeCommandUseErrorActionPreference = $false
    $ErrorActionPreference = "Continue"
    & $Exe run $Game --execute --console $EffectiveConsole 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $Log -Append
    Write-Host "Exited with $LASTEXITCODE" -ForegroundColor Yellow
}
