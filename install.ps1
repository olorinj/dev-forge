# =============================================================================
# dev-forge : Universal One-Line Installer for Windows (PowerShell 5.1 / 7+)
# =============================================================================
try {
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    $OutputEncoding = [System.Text.Encoding]::UTF8
} catch {
    # Ignore non-interactive host encoding restrictions
}

$ErrorActionPreference = "Stop"

function Log-Info ($msg) { Write-Host "[dev-forge] $msg" -ForegroundColor Cyan }
function Log-Ok ($msg)   { Write-Host "[dev-forge : OK] $msg" -ForegroundColor Green }
function Log-Warn ($msg) { Write-Host "[dev-forge : WARN] $msg" -ForegroundColor Yellow }
function Log-Err ($msg)  { Write-Host "[dev-forge : ERROR] $msg" -ForegroundColor Red }

Write-Host @"
     _                  __
  __| | _____   __     / _| ___  _ __ __ _  ___
 / _` |/ _ \ \ / /____| |_ / _ \| '__/ _` |/ _ \
| (_| |  __/\ V /_____|  _| (_) | | | (_| |  __/
 \__,_|\___| \_/      |_|  \___/|_|  \__, |\___|
                                     |___/
"@ -ForegroundColor Cyan

Write-Host "Universal Cross-Platform Build Forge (Windows MSVC / Linux / macOS)"
Write-Host "=========================================================================`n"

# 1. Architecture check (64-bit Windows required)
if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64" -and $env:PROCESSOR_ARCHITEW6432 -ne "AMD64") {
    Log-Err "dev-forge requires 64-bit Windows (x64)."
    exit 1
}

# 2. Target user installation directory
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\dev-forge\bin"
if (-not (Test-Path $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
}
$TargetShimExe = Join-Path $InstallDir "dev-forge.exe"
$TargetCliExe  = Join-Path $InstallDir "dev-forge-cli.exe"
$TargetGuiExe  = Join-Path $InstallDir "dev-forge-gui.exe"

# 3. Detect local Git repo vs remote irm | iex execution
$ScriptPath = $MyInvocation.MyCommand.Path
$ScriptDir = if ($ScriptPath) { Split-Path -Parent $ScriptPath } else { $null }
$InstalledFromLocal = $false

if ($ScriptDir -and (Test-Path (Join-Path $ScriptDir "Cargo.toml")) -and (Test-Path (Join-Path $ScriptDir "crates\forge-cli"))) {
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        Log-Info "Local repository detected at '$ScriptDir'. Building multi-binary workspace..."
        Push-Location $ScriptDir
        cargo build --release --workspace
        Pop-Location
        $LocalShim = Join-Path $ScriptDir "target\release\dev-forge.exe"
        $LocalCli  = Join-Path $ScriptDir "target\release\dev-forge-cli.exe"
        $LocalGui  = Join-Path $ScriptDir "target\release\dev-forge-gui.exe"
        if (Test-Path $LocalShim) { Copy-Item -Path $LocalShim -Destination $TargetShimExe -Force }
        if (Test-Path $LocalCli)  { Copy-Item -Path $LocalCli  -Destination $TargetCliExe  -Force }
        if (Test-Path $LocalGui)  { Copy-Item -Path $LocalGui  -Destination $TargetGuiExe  -Force }
        $InstalledFromLocal = (Test-Path $TargetShimExe) -and (Test-Path $TargetCliExe)
    } else {
        Log-Warn "Cargo not found in local repo mode. Falling back to prebuilt GitHub Release binaries..."
    }
}

function Download-File ($Url, $Dest) {
    $CurlCmd = Get-Command curl.exe -ErrorAction SilentlyContinue
    if ($CurlCmd) {
        & $CurlCmd.Source -fsSL --retry 3 --retry-delay 2 -o $Dest $Url
        if ($LASTEXITCODE -eq 0 -and (Test-Path $Dest) -and ((Get-Item $Dest).Length -gt 0)) {
            return
        }
        Remove-Item -Path $Dest -Force -ErrorAction SilentlyContinue
    }
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $Url -OutFile $Dest -UseBasicParsing
}

if (-not $InstalledFromLocal) {
    $Repo = if ($env:FORGE_REPO) { $env:FORGE_REPO } else { "olorinj/dev-forge" }
    Log-Info "Downloading prebuilt native binaries from $Repo..."
    $BaseUrl = "https://github.com/$Repo/releases/latest/download"
    try {
        Download-File "$BaseUrl/dev-forge-windows-x86_64.exe" $TargetShimExe
        Download-File "$BaseUrl/dev-forge-cli-windows-x86_64.exe" $TargetCliExe
        try {
            Download-File "$BaseUrl/dev-forge-gui-windows-x86_64.exe" $TargetGuiExe
        } catch {
            Log-Warn "Could not download dev-forge-gui-windows-x86_64.exe (optional)."
        }
    } catch {
        Log-Warn "Could not download prebuilt release binaries: $($_.Exception.Message)"
        if (Get-Command cargo -ErrorAction SilentlyContinue) {
            Log-Info "Installing via cargo from GitHub..."
            cargo install --git "https://github.com/$Repo.git" --bin dev-forge --bin dev-forge-cli --root (Join-Path $env:LOCALAPPDATA "Programs\dev-forge")
        } else {
            Log-Err "No prebuilt binaries available and 'cargo' is not installed on Windows."
            Log-Info "Install Rust from https://rustup.rs/ or download the Windows MSI installer from GitHub Releases."
            exit 1
        }
    }
}

# Verify shim binary exists before wiring wrappers/PATH
if (-not (Test-Path $TargetShimExe)) {
    Log-Err "Installation failed: $TargetShimExe was not created."
    exit 1
}

# 4. Generate .cmd wrappers only for binaries that actually exist
$ShimCmd = Join-Path $InstallDir "dev-forge.cmd"
$CliCmd  = Join-Path $InstallDir "dev-forge-cli.cmd"
$GuiCmd  = Join-Path $InstallDir "dev-forge-gui.cmd"

Set-Content -Path $ShimCmd -Value "@echo off`r`n`"%~dp0dev-forge.exe`" %*`r`n" -Encoding ASCII
if (Test-Path $TargetCliExe) {
    Set-Content -Path $CliCmd -Value "@echo off`r`n`"%~dp0dev-forge-cli.exe`" %*`r`n" -Encoding ASCII
} elseif (Test-Path $CliCmd) {
    Remove-Item -Path $CliCmd -Force -ErrorAction SilentlyContinue
}
if (Test-Path $TargetGuiExe) {
    Set-Content -Path $GuiCmd -Value "@echo off`r`n`"%~dp0dev-forge-gui.exe`" %*`r`n" -Encoding ASCII
} elseif (Test-Path $GuiCmd) {
    Remove-Item -Path $GuiCmd -Force -ErrorAction SilentlyContinue
}

Log-Ok "Shim binary 'dev-forge' installed at: $TargetShimExe"
if (Test-Path $TargetCliExe) {
    Log-Ok "CLI binary 'dev-forge-cli' installed at: $TargetCliExe"
}
if (Test-Path $TargetGuiExe) {
    Log-Ok "GUI binary 'dev-forge-gui' installed at: $TargetGuiExe"
}

# 5. Permanent user PATH configuration
$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not $UserPath) { $UserPath = "" }
$PathEntries = $UserPath -split ';' | Where-Object { $_ -ne "" }

if ($PathEntries -notcontains $InstallDir) {
    Log-Info "Adding $InstallDir to permanent user PATH..."
    $NewUserPath = ($UserPath.TrimEnd(';') + ";$InstallDir").Trim(';')
    [Environment]::SetEnvironmentVariable("Path", $NewUserPath, "User")
    $env:Path = "$InstallDir;$env:Path"
    Log-Ok "User PATH updated in Windows Registry."
} elseif (($env:Path -split ';') -notcontains $InstallDir) {
    $env:Path = "$InstallDir;$env:Path"
}

# 5b. Optional alias in PowerShell $PROFILE
if ($PROFILE) {
    try {
        $ProfileDir = Split-Path -Parent $PROFILE
        if ($ProfileDir -and -not (Test-Path $ProfileDir)) {
            New-Item -ItemType Directory -Path $ProfileDir -Force | Out-Null
        }
        $AliasLine = "Set-Alias -Name dev-forge -Value '$TargetShimExe' -Scope Global -ErrorAction SilentlyContinue"
        $CurrentProfileContent = if (Test-Path $PROFILE) { Get-Content $PROFILE -Raw } else { "" }
        if ($CurrentProfileContent -notmatch "Set-Alias\s+-Name\s+dev-forge") {
            Add-Content -Path $PROFILE -Value "`n# dev-forge universal CLI alias`n$AliasLine" -Encoding UTF8
            Log-Ok "Global alias 'dev-forge' registered in `$PROFILE ($PROFILE)"
        }
    } catch {
        # Ignore if profile cannot be modified
    }
}

# 5c. Create Start Menu and Desktop shortcuts for the GUI
if (Test-Path $TargetGuiExe) {
    try {
        $WshShell = New-Object -ComObject WScript.Shell
        $StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
        $DesktopDir = [Environment]::GetFolderPath("Desktop")

        foreach ($Dir in @($StartMenuDir, $DesktopDir)) {
            if ($Dir -and (Test-Path $Dir)) {
                $ShortcutPath = Join-Path $Dir "DevForge.lnk"
                $Shortcut = $WshShell.CreateShortcut($ShortcutPath)
                $Shortcut.TargetPath = $TargetGuiExe
                $Shortcut.WorkingDirectory = $InstallDir
                $Shortcut.Description = "DevForge - Cross-platform build orchestrator"
                $Shortcut.IconLocation = "$TargetGuiExe,0"
                $Shortcut.Save()
            }
        }
        Log-Ok "Start Menu and Desktop shortcuts created (DevForge.lnk)"
    } catch {
        Log-Warn "Could not create desktop/start-menu shortcuts: $_"
    }
}

# 6. Check host virtualization prerequisites (VirtualBox & Vagrant)
$VBoxOk = [bool](Get-Command VBoxManage -ErrorAction SilentlyContinue) -or (Test-Path "C:\Program Files\Oracle\VirtualBox\VBoxManage.exe")
$VagrantOk = [bool](Get-Command vagrant -ErrorAction SilentlyContinue)

if (-not $VBoxOk -or -not $VagrantOk) {
    Log-Warn "Incomplete host virtualization prerequisites:"
    if (-not $VBoxOk)    { Log-Warn "  - Missing Oracle VirtualBox (>= 7.0)" }
    if (-not $VagrantOk) { Log-Warn "  - Missing HashiCorp Vagrant (>= 2.3)" }
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Log-Info "You can install them automatically from an elevated PowerShell:"
        Write-Host "  winget install Oracle.VirtualBox HashiCorp.Vagrant" -ForegroundColor Yellow
    }
}

# 7. Run host auto-tuning and diagnostics
Write-Host ""
Log-Info "Running hardware auto-tuning (dev-forge tune)..."
& $TargetShimExe tune
Write-Host ""
Log-Info "Running pre-flight diagnostics (dev-forge doctor)..."
& $TargetShimExe doctor

Write-Host ""
Write-Host "=========================================================================" -ForegroundColor Green
Write-Host "[OK] dev-forge installation on Windows completed successfully!" -ForegroundColor Green
Write-Host "Run from any terminal: dev-forge build  (or open DevForge from Start Menu)" -ForegroundColor Cyan
Write-Host "=========================================================================`n" -ForegroundColor Green
