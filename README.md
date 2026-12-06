# MlaGIT

Gestor de escritorio, local-first, para **tus** proyectos: control de versiones
Git real sobre el disco, operaciones de GitHub y estado de despliegues.

Estado actual: **Fase 0** (base). Ya registra proyectos locales y clonados,
aplica la allowlist de GitHub y detecta Vercel, Firebase, Netlify, Cloudflare,
Supabase y Fly.io por archivos de configuración. Las operaciones Git, las PRs y
el estado de deploy llegan en las fases 1–4.

## Requisitos

- Windows 10/11 (objetivo principal; Tauri soporta macOS/Linux).
- Node.js ≥ 20 y npm.
- Rust estable con toolchain MSVC.
- WebView2 (incluido en Windows 11; en Windows 10 se instala solo).

## Arrancar

```powershell
npm install
npm run tauri dev
```

Build de producción:

```powershell
npm run tauri build
```

## Scripts

| Script | Qué hace |
|---|---|
| `npm run dev` | Solo el frontend (Vite) en `localhost:6666`. |
| `npm run build` | Type-check + build del frontend. |
| `npm test` | Tests de UI con Vitest. |
| `npm run tauri dev` | App completa. |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Tests de Rust. |

## Arquitectura

- `src/` — React 19 + TypeScript + Tailwind 4 + shadcn/ui (estilo base-nova).
  Solo consume comandos tipados generados por `tauri-specta` en
  `src/lib/bindings.ts`; nunca ve tokens.
- `src-tauri/src/commands/` — superficie IPC: proyectos y GitHub.
- `src-tauri/src/domain/` — tipos y `AppError` con códigos estables.
- `src-tauri/src/db/` — SQLite (WAL), migraciones y queries.
- `src-tauri/src/git/` — parseo de remotos, escaneo y clonado con libgit2.
- `src-tauri/src/github/` — cliente REST, verificación de PAT y allowlist.
- `src-tauri/src/providers/` — detección por archivo para los seis proveedores.
- `src-tauri/src/projects/` — servicio que orquesta alta, allowlist y detección.

## Seguridad

- Tokens solo en el keychain del SO (`MlaGIT`), nunca en SQLite, logs ni UI.
- Remotos con credenciales embebidas se limpian antes de persistirse.
- Los paths se canonicalizan antes de guardarse.
- CSP estricta y cero contenido remoto en el webview.
- La app solo acepta repos de los owners de tu cuenta u organizaciones cuando
  la allowlist está configurada.

## Solución de problemas

- **La ventana no abre y el log dice `Found another Vite dev process for this
  project at http://localhost:6666`**: quedó un Vite huérfano de una ejecución
  anterior ocupando el puerto. Libéralo y mata instancias viejas de la app:

  ```powershell
  Get-NetTCPConnection -LocalPort 6666 -State Listen | Select-Object OwningProcess
  Stop-Process -Id <PID> -Force
  Get-Process mlagit -ErrorAction SilentlyContinue | Stop-Process -Force
  ```

  Vite 8 bloquea el arranque si detecta otro servidor del mismo proyecto.
- **La ventana abre pero se ve en blanco en desarrollo**: pulsa `Ctrl+Shift+I`
  y revisa la consola de DevTools; el CSP estricto solo se aplica al build de
  producción.

## Documentación

- Spec de diseño: `docs/superpowers/specs/2026-12-05-mlagit-design.md`
- Plan de Fase 0: `docs/superpowers/plans/2026-12-06-mlagit-fase-0-base.md`
- Checklist manual: `docs/checklists/fase-0.md`
