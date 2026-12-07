# MCP de MlaGIT

Servidor MCP local (stdio) que expone los comandos de MlaGIT como herramientas.
Habla con la app Tauri a través de CDP (`127.0.0.1:9222`), así que usa el mismo
backend, keychain y base de datos que la interfaz.

## Requisitos

1. MlaGIT abierto con el puerto de depuración:

   ```powershell
   powershell -ExecutionPolicy Bypass -File mcp/start-mlagit.ps1
   ```

   o:

   ```powershell
   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
   npm run tauri dev
   ```

2. El servidor está registrado en `opencode.json` como `mlagit`. OpenCode
   recarga la configuración en caliente; si no aparece, usa `/reload`.

## Herramientas

| Herramienta | Qué hace |
|---|---|
| `status` | Comprueba CDP y lista proyectos. |
| `list_projects` | Proyectos registrados. |
| `publish_info` | Framework, versión, build, firma y última compilación. |
| `last_version` | Última versión publicada (GitHub o tag local). |
| `simulate_update` | Descarga `latest.json` + instalador y verifica la firma. |
| `build` | Compila (y opcionalmente fija la versión). |
| `release` | Publica en GitHub (crea/reutiliza release y sube artefactos). |
| `github_releases` | Releases de GitHub. |
| `github_rate_limit` | Último rate limit capturado (sin peticiones). |
| `git_status` | Estado del working tree. |
| `git_log` | Últimos commits. |
| `import_signing` | Importa una clave `.key` al keychain. |
| `clear_signing` | Elimina la clave de firma. |
| `generate_signing` | Genera clave nueva y actualiza la pubkey. |

En todas, `project` puede ser el **nombre**, la **ruta** o el **id**.

## Ejemplos

- `status`
- `publish_info` con `project: "FicaTostadoresAPPv2"`
- `simulate_update` con `project: "FicaTostadoresMOVIL"`
- `build` con `project: "FicaTostadoresAPPv2", version: "1.0.5"`
- `release` con `project: "FicaTostadoresAPPv2", version: "1.0.5"`

`build` y `release` son acciones reales. Revisa antes `publish_info`,
`last_version` y `simulate_update`.

## Notas

- El MCP no guarda secretos: la clave de firma y los tokens viven en el
  keychain de MlaGIT.
- Si la app se cierra o se reinicia sin el puerto 9222, las herramientas
  devuelven un error con las instrucciones para volver a abrirla.
- El servidor no añade dependencias: usa Node 24 (`fetch` y `WebSocket`
  globales).
