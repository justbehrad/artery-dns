# set-system-proxy.ps1 — point the Windows system proxy at artery's local
# HTTP listener (docs/PLAN-WINDOWS.md W4), or undo it with -Undo.
#
# WinINET per-user settings (no admin). Apps that honour the system proxy
# (Edge, Chrome, most .NET/WinHTTP-with-proxy apps) then ride the tunnel
# without per-app configuration. SOCKS-only apps should use 127.0.0.1:1080
# directly; Firefox needs its own proxy setting. Windows Update usually
# bypasses the user proxy — that is expected, not a bug.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File set-system-proxy.ps1
#   powershell -ExecutionPolicy Bypass -File set-system-proxy.ps1 -Port 8080
#   powershell -ExecutionPolicy Bypass -File set-system-proxy.ps1 -Undo

[CmdletBinding()]
param(
    [int]$Port = 8080,
    [switch]$Undo
)

$ErrorActionPreference = "Stop"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings"

if ($Undo) {
    Set-ItemProperty -Path $key -Name ProxyEnable -Value 0
    Write-Host "system proxy disabled (artery itself is untouched)"
    exit 0
}

if ($Port -lt 1 -or $Port -gt 65535) {
    Write-Error "set-system-proxy: -Port must be 1..65535"
    exit 1
}

Set-ItemProperty -Path $key -Name ProxyEnable -Value 1
Set-ItemProperty -Path $key -Name ProxyServer -Value "127.0.0.1:$Port"
Set-ItemProperty -Path $key -Name ProxyOverride -Value "<local>;localhost;127.0.0.1"
Write-Host "system proxy -> 127.0.0.1:$Port (make sure the artery client is running)"
Write-Host "undo: powershell -ExecutionPolicy Bypass -File set-system-proxy.ps1 -Undo"
