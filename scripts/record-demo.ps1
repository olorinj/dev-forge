<#
.SYNOPSIS
    Graba demos de dev-forge (GUI o CLI) en Windows y exporta GIFs optimizados en docs/assets/.
.EXAMPLE
    .\scripts\record-demo.ps1 -Mode clean-shell
    .\scripts\record-demo.ps1 -Mode cli -WindowTitle "dev-forge-demo" -Duration 22
    .\scripts\record-demo.ps1 -Mode gui -WindowTitle "dev-forge" -Duration 22
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("gui", "cli", "clean-shell")]
    [string]$Mode,

    [int]$Duration = 22,

    [string]$WindowTitle = ""
)

$ErrorActionPreference = "Stop"

if ($Mode -eq "clean-shell") {
    $Host.UI.RawUI.WindowTitle = "dev-forge-demo"
    $env:DEV_FORGE_LANG = if ($env:DEV_FORGE_LANG) { $env:DEV_FORGE_LANG } else { "es" }
    function global:prompt { "forge> " }
    Clear-Host
    Write-Host "Prompt anonimo activado ('forge> '). Ventana titulada 'dev-forge-demo'." -ForegroundColor Cyan
    Write-Host "En otra terminal ejecuta: .\scripts\record-demo.ps1 -Mode cli -WindowTitle 'dev-forge-demo'" -ForegroundColor DarkGray
    return
}

if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) {
    throw "No se encontró 'ffmpeg' en PATH. Instálalo con: winget install Gyan.FFmpeg"
}

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$OutDir = Join-Path $RepoRoot "docs\assets"
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null

if ([string]::IsNullOrWhiteSpace($WindowTitle)) {
    $WindowTitle = if ($Mode -eq "gui") { "dev-forge" } else { "dev-forge-demo" }
}

$OutGif = Join-Path $OutDir "dev-forge-$Mode.gif"
$TmpMp4 = Join-Path ([System.IO.Path]::GetTempPath()) ("dev-forge-demo-" + [guid]::NewGuid().ToString("N") + ".mp4")

try {
    Write-Host "Preparando grabación de ventana '$WindowTitle' durante ${Duration}s..." -ForegroundColor Cyan
    Write-Host "Comenzando en 3 segundos (pulsa 'q' para detener antes)..." -ForegroundColor Yellow
    Start-Sleep -Seconds 3

    & ffmpeg -y -loglevel warning `
        -f gdigrab -framerate 15 -i "title=$WindowTitle" `
        -t $Duration `
        -c:v libx264 -preset ultrafast -crf 18 -pix_fmt yuv420p `
        $TmpMp4

    Write-Host "Optimizando GIF (10 fps, 960px, paleta adaptativa de 128 colores)..." -ForegroundColor Cyan
    & ffmpeg -y -loglevel warning -i $TmpMp4 `
        -vf "fps=10,scale=960:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128:stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3" `
        $OutGif

    $SizeKB = [math]::Round((Get-Item $OutGif).Length / 1KB, 1)
    Write-Host "OK: GIF generado en $OutGif ($SizeKB KB)" -ForegroundColor Green
}
finally {
    if (Test-Path $TmpMp4) {
        Remove-Item $TmpMp4 -Force -ErrorAction SilentlyContinue
    }
}

