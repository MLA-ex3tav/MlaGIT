# MlaGIT — Fase 2 (GitHub) · Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Operar GitHub desde cada proyecto: ver PRs y checks, crear PRs, revisar Actions, listar/crear releases y vigilar el rate limit.

**Architecture:** `GithubClient` gana métodos REST tipados y captura las cabeceras `x-ratelimit-*` en memoria. `GithubService` resuelve owner/repo y PAT del keychain. Los comandos son async (reqwest) y devuelven DTOs `specta`. La UI añade una pestaña GitHub con sub-secciones PRs / Actions / Releases.

**Tech Stack:** reqwest (rustls) · Tauri 2 · React 19 · TanStack Query · wiremock.

**Spec:** `docs/superpowers/specs/2026-12-05-mlagit-design.md` §4.3, §9, §16-Fase 2.

**Estado:** implementada (2026-12-06). Verificación: 109 tests Rust, 16 tests UI,
build de producción y smoke test real (pestaña GitHub contra la API con PRs,
rate limit 4997/5000 y estados vacíos). Checklist: `docs/checklists/fase-2.md`.

## Global Constraints

- Typos de token: 401 → `AUTH_INVALID`; 403 con rate 0 → `RATE_LIMITED` retryable; 404 → `NOT_FOUND`.
- Sin token o proyecto sin GitHub → error accionable (`AUTH_MISSING` / `CONFIG`).
- No se cachean cuerpos de PRs (privacidad); rate limit se lee de la última respuesta.
- Checks: si el token no puede leerlos, la PR se devuelve sin checks (no falla toda la vista).
- UI en español; enlaces externos con `tauri-plugin-opener`.
- Polling: PRs/Actions/Releases solo al abrir la pestaña (staleTime 60 s), sin sondeo continuo.
- Desviación consciente del spec: dashboard por repo con REST en vez de GraphQL batcheado; se reevalúa si el rate limit se vuelve un problema.

## Review Focus

1. **PR sin checks o sin permiso de checks**: se muestra la PR igualmente. *Test Task 2.*
2. **Rate limit con cabeceras ausentes**: no crashea y el badge queda oculto. *Test Task 2.*
3. **Proyecto sin remoto GitHub / sin token**: mensaje claro, sin requests. *Test Task 3.*
4. **Create PR/release con campos vacíos**: validación en UI y 422 de GitHub mapeado. *Tests Task 5.*
5. **Nombres con caracteres raros en owner/repo**: se interpolan solo tras parseo validado en el alta. *Test Task 3.*

---

### Task 1: DTOs

- [ ] `domain/github_api.rs`: `PullRequestSummary`, `PullRequestDetail`, `CheckRun`, `CreatePullRequest`, `WorkflowRun`, `ReleaseInfo`, `CreateRelease`, `RateLimit`.
- [ ] Sin enteros de 64 bits; ids de run como `String`.

### Task 2: Cliente REST

- [ ] `pulls`, `pull_detail` (+checks), `create_pull`, `actions`, `releases`, `create_release`.
- [ ] Captura de `x-ratelimit-*` en `Arc<Mutex<Option<RateLimit>>>`; `rate_limit()`.
- [ ] Tests wiremock: mapeo, POST body, checks, rate limit, 401.

### Task 3: Servicio

- [ ] `GithubService` con `ProjectRepo` + `SecretStore` + `GithubClient`.
- [ ] Resuelve owner/repo/PAT; tests de proyecto sin GitHub y sin PAT.

### Task 4: Comandos

- [ ] `github_pulls`, `github_pull_detail`, `github_create_pull`, `github_actions`, `github_releases`, `github_create_release`, `github_rate_limit`.
- [ ] Registro en `specta_builder`; bindings exportados.

### Task 5: UI

- [ ] Pestaña GitHub en `ProjectWorkspace` con sub-tabs PRs/Actions/Releases.
- [ ] PRs: lista, detalle con checks, abrir en navegador, diálogo crear PR.
- [ ] Actions: lista con estado y enlace.
- [ ] Releases: lista + formulario crear.
- [ ] Badge de rate limit; estados sin conexión/sin repo.
- [ ] Tests Vitest: lista de PRs; validación de release.

### Task 6: Verificación

- [ ] `cargo test`, `npm test`, `npm run build`.
- [ ] Smoke test real de la pestaña GitHub y checklist `docs/checklists/fase-2.md`.
