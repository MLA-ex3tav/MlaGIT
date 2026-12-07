# Inicia MlaGIT en modo desarrollo con el puerto CDP que usa el MCP.
# Uso: powershell -ExecutionPolicy Bypass -File mcp/start-mlagit.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
Write-Host "MlaGIT con CDP en http://127.0.0.1:9222" -ForegroundColor Cyan
npm run tauri dev
