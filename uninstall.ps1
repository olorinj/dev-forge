<#
.SYNOPSIS
    dev-forge — Desinstalador para Windows (local o vía irm | iex)
#>
param(
    [switch]$Purge,
    [switch]$Yes
)

$ErrorActionPreference = "SilentlyContinue"

function Log-Info($msg) { Write-Host "[dev-forge] $msg" -ForegroundColor Cyan }
function Log-Ok($msg)   { Write-Host "[OK] $msg" -ForegroundColor Green }

Write-Host ""
Log-Info "Desinstalando dev-forge de Windows..."

# 1. Eliminar accesos directos del Menú Inicio y Escritorio
$StartMenuShortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\DevForge.lnk"
$DesktopShortcut   = Join-Path ([Environment]::GetFolderPath("Desktop")) "DevForge.lnk"

foreach ($lnk in @($StartMenuShortcut, $DesktopShortcut)) {
    if ($lnk -and (Test-Path $lnk)) {
        Remove-Item -Path $lnk -Force
        Log-Ok "Eliminado acceso directo: $lnk"
    }
}

# 2. Eliminar binarios instalados
$CandidateDirs = @(
    (Join-Path $env:LOCALAPPDATA "dev-forge"),
    (Join-Path $env:USERPROFILE ".local\bin")
)

foreach ($dir in $CandidateDirs) {
    if (Test-Path $dir) {
        foreach ($exe in @("dev-forge.exe", "dev-forge-cli.exe", "dev-forge-gui.exe")) {
            $exePath = Join-Path $dir $exe
            if (Test-Path $exePath) {
                Remove-Item -Path $exePath -Force
                Log-Ok "Eliminado binario: $exePath"
            }
        }
        if ((Split-Path $dir -Leaf) -eq "dev-forge") {
            Remove-Item -Path $dir -Recurse -Force
            Log-Ok "Eliminado directorio: $dir"
        }
    }
}

# 3. Configuración y logs (%USERPROFILE%\.dev-forge)
$ConfigDir = Join-Path $env:USERPROFILE ".dev-forge"
if (Test-Path $ConfigDir) {
    if ($Purge) {
        Remove-Item -Path $ConfigDir -Recurse -Force
        Log-Ok "Eliminado directorio de configuración y logs: $ConfigDir"
    } elseif (-not $Yes) {
        $reply = Read-Host "¿Eliminar también configuración y logs en $ConfigDir? [s/N]"
        if ($reply -match "^[sSyY]") {
            Remove-Item -Path $ConfigDir -Recurse -Force
            Log-Ok "Eliminado: $ConfigDir"
        } else {
            Log-Info "Conservado: $ConfigDir"
        }
    } else {
        Log-Info "Conservado $ConfigDir (usa -Purge para eliminarlo)."
    }
}

Write-Host ""
Log-Ok "Desinstalación de dev-forge completada."

