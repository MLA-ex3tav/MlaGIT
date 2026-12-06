# MlaGIT — Fase 3 (Proveedores I) · Plan de implementación

**Goal:** Conectar Vercel, Netlify y Cloudflare con token, resolver el recurso de cada proyecto y mostrar el último deploy real (estado, commit, URL, fecha) con errores aislados por proveedor.

**Arquitectura:** trait `DeployProvider` (verify/resolve/status) con una implementación por servicio sobre `reqwest`. `ProviderService` resuelve proyecto/token/config desde SQLite + keychain, persiste el vínculo y el snapshot, y devuelve `DeployCard[]`. La UI añade la pestaña Deploys y una sección de proveedores en Ajustes.

**Spec:** §4.4, §10, §16-Fase 3.

**Estado:** implementada (2026-12-06). Verificación: 120 tests Rust, 17 tests UI,
build de producción y smoke test real (pestaña Deploys con un proyecto Vercel
detectado, ajustes de los tres proveedores y GitHub conectado). Checklist:
`docs/checklists/fase-3.md`.

## Constraints

- Token por proveedor en keychain (`vercel/token`, `netlify/token`, `cloudflare/token`).
- Un fallo de un proveedor no oculta los demás: la tarjeta lleva `error` y el resto sigue.
- Sin token → tarjeta `configured=false`, sin request.
- Cloudflare: `accountId` se detecta en `verify` y se guarda en `providers.config_json`.
- Solo HTTPS; timeout 15 s; rate limit 429 → `RATE_LIMITED` retryable.
- Polling de deploys cada 3 min solo con la pestaña abierta.

## Tasks

1. Migración `0002` (`providers.config_json`) + queries de proveedores, links y deploy status.
2. DTOs (`DeployState`, `DeployCard`, `ProviderInfo`, `ProviderHealth`) y trait/proveedor HTTP común.
3. Vercel, Netlify y Cloudflare (verify/resolve/status) con tests wiremock.
4. `ProviderService` (list/setToken/clear/test/deploys) + tests de token ausente.
5. Comandos y bindings.
6. UI: pestaña Deploys, tarjetas y ajustes de proveedores.
7. Tests UI, build, smoke test real y checklist `fase-3.md`.
