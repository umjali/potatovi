# Start-PotatoAMD.ps1 - runs the title with the POTATO-AMD settings (measured on Ryzen 5 5600G + RX 6750 XT).
# Usage: .\Start-PotatoAMD.ps1 -GameDir 'D:\Games\YourDump' [-Exe '.\target\fast\victory.exe'] [-RayTracing] [-SeriesX]
# The game folder must hold your own dump (game_scarlett_master.exe). Block the network for victory.exe and the
# title with your firewall: the runtime's switches below are an extra layer, not a guarantee.
param(
    [Parameter(Mandatory = $true)][string]$GameDir,
    [string]$Exe = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\fast\victory.exe'),
    [string]$Output = '1600x900',
    [switch]$RayTracing,       # the title's ray-traced indirect light: ~8 ms more a frame
    [switch]$SeriesX,          # Series X profile: more RAM and longer hitches while streaming
    [switch]$FullTextureChecks # hash textures every time (if skin/phone screens show noise)
)
$ErrorActionPreference = 'Stop'
$victory = (Resolve-Path -LiteralPath $Exe).Path
$game = (Resolve-Path -LiteralPath (Join-Path $GameDir 'game_scarlett_master.exe')).Path

# Network: extra defences of the runtime (use a firewall rule as the real guarantee).
$env:VICTORY_NET_ISOLATE = '1'; $env:VICTORY_NET_ALLOW_LOOPBACK = '0'; $env:VICTORY_NO_LOOPBACK = '1'
$env:VICTORY_GAME_DIR = $GameDir
$console = if ($SeriesX) { 'series-x' } else { 'series-s' }
$env:VICTORY_DATA_DIR = Join-Path $env:LOCALAPPDATA "VIctory\data-potato-amd-$console"
$env:VICTORY_CACHE_DIR = Join-Path $env:LOCALAPPDATA 'VIctory\cache-potato-amd'

# Lighting without RT: a constant ambient with a direction (ambient.rs), bounded "air".
$env:VICTORY_AMBIENT = 'constant:0.8'; $env:VICTORY_AMBIENT_AIR = '1.5'; $env:VICTORY_AMBIENT_SHAPE = '1.0'
# Copies of title memory and the relay (what shaders wrote comes back to title memory on a thread of its own).
$env:VICTORY_TEXTURE_NO_WAIT = '1'; $env:VICTORY_RELAY = '2'; $env:VICTORY_WIDE_BACK = '1'
$env:VICTORY_CARD_REHASH_RUNS = '1'; $env:VICTORY_JOIN_COPIES = '1'; $env:VICTORY_INDIRECT_WINDOW = '1'
$env:VICTORY_RELAY_COPY = '1'; $env:VICTORY_CARD_STEPS = '2'; $env:VICTORY_INDIRECT_BATCH = '2'
$env:VICTORY_MAP_THREADS = '1'; $env:VICTORY_SHOW_AFTER = '1'
# Do not turn this off: with 0 the card was lost at the world's first frame on RDNA2.
$env:VICTORY_CARD_AWAKE = '1'
# Textures: on Series S, follow the writes instead of hashing ~250 MB a frame.
$env:VICTORY_TEXTURE_GUARD = '0'
if (-not $SeriesX -and -not $FullTextureChecks) {
    $env:VICTORY_TEXTURE_GUARD = '1'; $env:VICTORY_TEXTURE_HOT = '1'; $env:VICTORY_TEXTURE_HASH_EVERY = '8'
}
$env:VICTORY_PORT_CONSTANTS = '1'; $env:VICTORY_PORT_CBV = '1'
$env:VICTORY_UPLOAD_AHEAD = '1'; $env:VICTORY_CARD_BUFFERS_MIN_KB = '64'
$env:VICTORY_LEVELS_ON_DEMAND = '0'
$env:VICTORY_CARD_BUFFERS_MB = '1536'
# The title's own temporal upscaler (the console FidelityFX ghosts here) and 94% of the card's budget for textures.
$env:VICTORY_UPSCALER = '6'; $env:VICTORY_TEXTURE_ROOM_PERCENT = '94'
# POTATO-AMD changes (see POTATO-AMD.md).
$env:VICTORY_LAND_ON_DEMAND = '1'
$env:VICTORY_UP_QUEUE = '1'
$env:VICTORY_PORT_DESCRIPTORS = '1'; $env:VICTORY_PORT_GUARD = '1'; $env:VICTORY_PORT_JOURNAL = '1'
# Keyboard and mouse: mouse moves the camera while the window has focus; left button RT, right button LT.
$env:VICTORY_MOUSE_LOOK = '1'; $env:VICTORY_MOUSE_SENS = '0.05'; $env:VICTORY_MOUSE_LEFT = 'rt'
$env:VICTORY_OUTPUT = $Output
$env:VICTORY_LOG = 'warn'
$env:VICTORY_PIPELINE_BOOK = '1'
# Stable on RDNA2: THIN off (with RELAY=2 the card was lost; with RELAY=1 it was slower on a 6-core CPU).
$env:VICTORY_THIN = '0'; $env:VICTORY_JOIN_PARTS = '0'
if ($RayTracing) { $env:VICTORY_BVH_BUILDER = '1' }

Write-Host "POTATO-AMD | $console | $Output | RT: $([bool]$RayTracing)"
& $victory run $game --console $console --execute
Write-Host "Exited with $LASTEXITCODE"
