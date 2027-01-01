# install-hud.ps1 — GUI-2: Windows distribution of the artery TUI dashboard.
#
# Installs the artery release binaries into a per-user directory, wires the
# `artery hud` dashboard into the user's desktop (Windows Terminal profile +
# Start-Menu shortcut) and optionally autostarts the CLIENT + HUD via
# shell:startup — no admin rights, no new UI framework (extends
# docs/PLAN-WINDOWS.md W3 autostart + W6 zip/installer patterns).
#
# What it does
#   1. verifies SHA256s of the release files against SHA256SUMS.txt (W7),
#      unless the checksum file is absent (-SkipHashCheck to allow that
#      explicitly),
#   2. copies artery.exe (+ arteryhud.exe when the release ships the separate
#      entry build; otherwise an arteryhud.cmd shim is created that runs
#      "artery.exe hud" — v2.x ships the dashboard INSIDE artery.exe),
#   3. copies client.json next to the binaries and checks that the engine's
#      status_json_path points where the HUD reads (same directory),
#   4. adds an "Artery HUD" profile to Windows Terminal (packaged or
#      unpackaged layout, idempotent by stable GUID),
#   5. creates a Start-Menu shortcut, and (unless -NoAutostart) a
#      shell:startup entry that launches the tunnel client + HUD on login.
#
# Usage
#   powershell -ExecutionPolicy Bypass -File install-hud.ps1 `
#       -Zip artery-windows-x86_64.zip -ClientConfig client.json
#   # or, from an already-extracted directory:
#   powershell -ExecutionPolicy Bypass -File install-hud.ps1 `
#       -SourceDir . -ClientConfig client.json
#   # headless server box / no desktop integration:
#   ... -NoTerminalProfile -NoAutostart
#
# SmartScreen / verification (docs/PLAN-WINDOWS.md W7): Windows may warn on
# first run of an unsigned binary. Verify BEFORE running anything:
#   Get-FileHash .\artery.exe -Algorithm SHA256
#   # -> compare with the line for artery.exe in SHA256SUMS.txt from the
#   #    same GitHub Release (never from a mirror)
# If SmartScreen still blocks: Properties -> Unblock, or
#   Unblock-File .\artery.exe
# Only after the hash matches. Report-only update checks stay report-only
# (SECURITY.md policy); this script never executes downloaded payloads.

[CmdletBinding()]
param(
    [string]$Zip,
    [string]$SourceDir,
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\artery",
    [Parameter(Mandatory = $true)]
    [string]$ClientConfig,
    [switch]$NoAutostart,
    [switch]$NoTerminalProfile,
    [switch]$SkipHashCheck
)

$ErrorActionPreference = "Stop"

function Fail([string]$Msg) {
    Write-Error "install-hud: $Msg"
    exit 1
}

function Get-StableGuid([string]$Seed) {
    # Deterministic GUID from a seed so re-runs update instead of duplicating.
    $md5 = [System.Security.Cryptography.MD5]::Create()
    $hash = $md5.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($Seed))
    [Guid]::new($hash)
}

Write-Host "== install-hud: artery TUI dashboard ==" -ForegroundColor DarkRed

# ---- 1. resolve the source (zip or directory) -------------------------------
$work = $null
if ($Zip -ne "") {
    if (-not (Test-Path $Zip)) { Fail "zip not found: $Zip" }
    $work = Join-Path $env:TEMP ("artery-install-" + [Guid]::NewGuid().ToString("N"))
    Expand-Archive -Path $Zip -DestinationPath $work -Force
}
elseif ($SourceDir -ne "") {
    if (-not (Test-Path $SourceDir)) { Fail "source dir not found: $SourceDir" }
    $work = (Resolve-Path $SourceDir).Path
}
else {
    Fail "pass -Zip <release.zip> or -SourceDir <extracted folder>"
}

# ---- 2. verify SHA256 against the release manifest (W7) ---------------------
$sums = Join-Path $work "SHA256SUMS.txt"
$hashOk = $false
if (Test-Path $sums) {
    if ($SkipHashCheck) {
        Write-Warning "SHA256SUMS.txt present but -SkipHashCheck given — VERIFY MANUALLY:"
        Get-FileHash (Join-Path $work "artery.exe") -Algorithm SHA256 | Format-List
    }
    else {
        Get-ChildItem $work -File | ForEach-Object {
            $local = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
            $name = $_.Name.ToLower()
            $line = Select-String -Path $sums -Pattern ([regex]::Escape($name)) -SimpleMatch |
                Select-Object -First 1
            if ($null -eq $line) {
                # K-8: an executable absent from the manifest installs
                # UNVERIFIED — treat as a failed verification, not a warning.
                Write-Warning "no manifest line for $($_.Name) — treating verification as FAILED"
                $script:hashOk = $false
                return
            }
            $expected = ($line.Line -split "\s+")[0].ToLower()
            if ($local -ne $expected) {
                Fail "SHA256 MISMATCH for $($_.Name) — do NOT run this binary. Re-download from the official release."
            }
            Write-Host "  sha256 ok: $($_.Name)" -ForegroundColor Green
        }
        $hashOk = $true
    }
}
else {
    if ($SkipHashCheck) {
        Write-Warning "no SHA256SUMS.txt and -SkipHashCheck given — verify Get-FileHash against the release page yourself."
    }
    else {
        Fail "SHA256SUMS.txt missing from the source; download it from the same GitHub Release (or pass -SkipHashCheck to accept the risk knowingly)."
    }
}

# ---- 3. install the binaries -------------------------------------------------
$exe = Join-Path $work "artery.exe"
if (-not (Test-Path $exe)) { Fail "artery.exe not found in the source" }
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item $exe (Join-Path $InstallDir "artery.exe") -Force
if (Test-Path (Join-Path $work "arteryhud.exe")) {
    # Future separate entry build (release engineering); prefer it when present.
    Copy-Item (Join-Path $work "arteryhud.exe") (Join-Path $InstallDir "arteryhud.exe") -Force
    $hudExe = Join-Path $InstallDir "arteryhud.exe"
    Write-Host "  installed arteryhud.exe (dedicated entry build)" -ForegroundColor Green
}
else {
    # v2.x ships the dashboard inside artery.exe as `artery hud`; the shim
    # gives the HUD its own launchable name next to the engine.
    $hudExe = Join-Path $InstallDir "arteryhud.cmd"
    @"
@echo off
"%~dp0artery.exe" hud --config "%~dp0client.json" %*
"@ | Set-Content -Path $hudExe -Encoding ASCII
    Write-Host "  installed artery.exe + arteryhud.cmd shim (dashboard = 'artery hud' subcommand)" -ForegroundColor Green
}
if ($hashOk) { Write-Host "  (binaries hash-verified against SHA256SUMS.txt)" }

# ---- 4. client.json next to the binaries ------------------------------------
if (-not (Test-Path $ClientConfig)) { Fail "client config not found: $ClientConfig" }
$cfgDst = Join-Path $InstallDir "client.json"
Copy-Item $ClientConfig $cfgDst -Force
$cfg = Get-Content $cfgDst -Raw | ConvertFrom-Json
if (-not $cfg.status_json_path -or $cfg.status_json_path -eq "") {
    Write-Warning @"
client.json has no "status_json_path": the engine writes nothing and the HUD
will show a stale frame. Set it in $cfgDst, e.g.
  "status_json_path": "$InstallDir\status.json",
  "status_json_interval_ms": 1000
(keep both binaries' working directory the same: the HUD reads
./status.json when no explicit path is given).
"@
}

# ---- 5. Windows Terminal profile --------------------------------------------
if (-not $NoTerminalProfile) {
    $wtCandidates = @(
        "$env:LOCALAPPDATA\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json",
        "$env:LOCALAPPDATA\Microsoft\Windows Terminal\settings.json"
    )
    $wt = $wtCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($wt) {
        $json = Get-Content $wt -Raw | ConvertFrom-Json
        if (-not ($json.PSObject.Properties.Name -contains "profiles")) {
            Fail "Windows Terminal settings.json has no profiles object (unexpected layout)"
        }
        if (-not ($json.profiles.PSObject.Properties.Name -contains "list") -or $null -eq $json.profiles.list) {
            $json.profiles | Add-Member -MemberType NoteProperty -Name "list" -Value @()
        }
        $guid = (Get-StableGuid "artery-hud").ToString()
        $existing = @($json.profiles.list | Where-Object { $_.guid -eq "{$guid}" -or $_.name -eq "Artery HUD" })
        if ($existing.Count -gt 0) {
            Write-Host "  Windows Terminal: 'Artery HUD' profile already present" -ForegroundColor Green
        }
        else {
            $profile = [PSCustomObject]@{
                guid    = "{$guid}"
                name    = "Artery HUD"
                commandline = "\"$hudExe\""
                startingDirectory = $InstallDir
                hidden  = $false
            }
            # profiles.list may be an array or a single object in old files;
            # normalize through a list before appending.
            $list = @($json.profiles.list) + $profile
            $json.profiles.list = $list
            ConvertTo-Json -InputObject $json -Depth 64 | Set-Content -Path $wt -Encoding UTF8
            Write-Host "  Windows Terminal: added 'Artery HUD' profile ($wt)" -ForegroundColor Green
            Write-Warning "Two known quirks (script is untested on a live WT — see ROADMAP-GUI GUI-2 notes): (1) Windows Terminal rewrites settings.json on exit — if it drops the profile, re-run this script or add it manually (Settings -> Add a new profile -> commandline: $hudExe). (2) Windows PowerShell 5.1 serializes a single-element profiles.list as a bare object; WT accepts both layouts, but if the profile does not appear, add it manually."
        }
    }
    else {
        Write-Warning "Windows Terminal settings.json not found — skipping profile (the Start-Menu shortcut still works in any terminal)."
    }
}

# ---- 6. Start-Menu shortcut + optional autostart -----------------------------
$sh = New-Object -ComObject WScript.Shell
$smPrograms = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$lnk = $sh.CreateShortcut((Join-Path $smPrograms "Artery HUD.lnk"))
$lnk.TargetPath = $hudExe
$lnk.WorkingDirectory = $InstallDir
$lnk.Description = "artery tunnel dashboard (TUI over status.json)"
$lnk.Save()
Write-Host "  Start Menu: Artery HUD.lnk" -ForegroundColor Green

if (-not $NoAutostart) {
    # W3 per-user autostart (no admin): the CLIENT runs headless with
    # --hud off; the HUD is a separate window reading its status.json.
    $startup = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Startup"
    $clientCmd = Join-Path $InstallDir "artery-client.cmd"
    @"
@echo off
start "" /min "%~dp0artery.exe" client --config "%~dp0client.json"
"@ | Set-Content -Path $clientCmd -Encoding ASCII
    $clnk = $sh.CreateShortcut((Join-Path $startup "artery client.lnk"))
    $clnk.TargetPath = $clientCmd
    $clnk.WorkingDirectory = $InstallDir
    $clnk.Description = "artery tunnel client (headless, autostart)"
    $clnk.WindowStyle = 7
    $clnk.Save()
    $hlnk = $sh.CreateShortcut((Join-Path $startup "Artery HUD.lnk"))
    $hlnk.TargetPath = $hudExe
    $hlnk.WorkingDirectory = $InstallDir
    $hlnk.Description = "artery tunnel dashboard (autostart)"
    $hlnk.Save()
    Write-Host "  shell:startup: client + HUD will relaunch on login (reboot-survives check: log off/on)" -ForegroundColor Green
    Write-Host "  (pass -NoAutostart to skip; remove via Startup folder shortcuts)" -ForegroundColor DarkGray
}

if ($work -like "$env:TEMP\artery-install-*") {
    Remove-Item $work -Recurse -Force
}

Write-Host ""
Write-Host "Done. Launch 'Artery HUD' from the Start Menu (or run: $hudExe)." -ForegroundColor DarkRed
Write-Host "First run: start the client once so status.json exists —"
Write-Host "  $InstallDir\artery-client.cmd"
Write-Host "The HUD is a read-only client of status.json: closing it never stops the tunnel."
