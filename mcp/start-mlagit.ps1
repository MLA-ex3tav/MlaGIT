# Inicia MlaGIT en modo desarrollo con el puerto CDP que usa el MCP.
# Uso: powershell -ExecutionPolicy Bypass -File mcp/start-mlagit.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"

# Limpia instancias previas: un Vite viejo bloquea el puerto 6670
# (Vite 8 command-lock) y hace fallar el beforeDevCommand.
Get-Process mlagit -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
foreach ($conn in @(Get-NetTCPConnection -LocalPort 6670 -State Listen -ErrorAction SilentlyContinue)) {
    $proc = Get-CimInstance Win32_Process -Filter "ProcessId=$($conn.OwningProcess)" -ErrorAction SilentlyContinue
    if ($proc -and $proc.CommandLine -match [regex]::Escape($root)) {
        taskkill /PID $conn.OwningProcess /T /F 2>$null | Out-Null
    }
}
Start-Sleep -Milliseconds 800

Write-Host "MlaGIT con CDP en http://127.0.0.1:9222" -ForegroundColor Cyan
npm run tauri dev
