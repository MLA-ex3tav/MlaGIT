# MlaGIT — Fase 4 (proveedores II y pulido)

**Goal:** Cerrar los proveedores con Supabase y Fly.io, permitir resolver conflictos editando el archivo a mano, avisar de deploys fallidos y retirar Firebase.

**Arquitectura:** dos plugins más sobre el trait `DeployProvider` (REST para Supabase, GraphQL para Fly). El editor de conflictos lee el archivo con marcadores vía comando, escribe el contenido y lo stagea. Las notificaciones de deploy fallido se disparan una vez por commit desde la pestaña Deploys (toast + `tauri-plugin-notification`).

**Estado:** implementada (2026-12-06). Verificación: 124 tests Rust, 17 tests UI,
build y smoke test (Ajustes muestra los cinco proveedores y ya no Firebase).

## Cambios

- **Firebase eliminado**: variante, detector, seed, filas existentes
  (migración `0003`), etiquetas y UI.
- **Supabase**: estado del proyecto (`ACTIVE_HEALTHY`, `PAUSED`, …) y enlace al
  dashboard.
- **Fly.io**: GraphQL `viewer`, `app` y última `release`; estado y URL
  `https://{app}.fly.dev`.
- **Conflictos manuales**: `git_conflict_content` + `git_resolve_conflict_manual`
  y editor en el banner de conflictos.
- **Notificaciones**: deploy fallido → toast + notificación del sistema, sin
  duplicados por proveedor/commit. Solo mientras la pestaña Deploys está abierta.
- **Ajustes**: los cinco proveedores con token, probar y desconectar.

## Pendiente consciente

- Notificación de "review requested" y polling global en segundo plano.
- Command palette y E2E de escritorio (el smoke test se hace por WebView2 CDP).
