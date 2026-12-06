# MlaGIT — Fase 0 (Base) · Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** App Tauri que registra proyectos locales o clonados, valida el owner contra la allowlist de GitHub, detecta el proveedor de deploy por archivos de config y persiste todo entre sesiones, con tokens solo en el keychain.

**Architecture:** Tauri 2 con todo el I/O en Rust (SQLite + libgit2 + reqwest + keyring) y un frontend React que consume comandos tipados. La Fase 0 no ejecuta operaciones Git de escritura más allá de `init`/`clone`; prepara el dominio `Project`, el escaneo de repos y la detección de proveedores para las fases 1–4.

**Tech Stack:** Tauri 2 · Rust 2021 · React 19 · TypeScript strict · Vite · Tailwind 4 · shadcn/ui · TanStack Query · Zustand · SQLite (rusqlite, WAL) · git2 · reqwest (rustls) · keyring · tauri-specta · wiremock · Vitest.

**Spec:** `docs/superpowers/specs/2026-12-05-mlagit-design.md` (secciones 4.1, 6, 7, 10.1–10.2, 12, 16-Fase 0)

**Estado (2026-12-06):** tareas 1–12 implementadas y verdes (`cargo test`: 72,
`npm test`: 7). Pendiente la checklist manual de `docs/checklists/fase-0.md`.

## Global Constraints

- Tauri 2; Rust edition 2021; Node ≥ 20; npm como gestor.
- SQLite en `app_data_dir/mlagit.db`, `PRAGMA journal_mode=WAL`, `foreign_keys=ON`, migraciones versionadas.
- Tokens **solo** en keyring (servicio `MlaGIT`). Prohibido en DB, logs, eventos y frontend.
- Todo path de proyecto se canonicaliza y debe quedar dentro de la raíz registrada.
- Solo HTTPS para remotos; no se escribe en la config global de Git ni en `.git-credentials`.
- UI en español; textos en `src/lib/strings.ts`.
- Errores con `AppError { code, message, retryable, details }`; códigos estables en `src-tauri/src/domain/error.rs`.
- Un fallo de un proveedor no bloquea el alta del proyecto ni el resto de la UI.
- Cada tarea termina en commit propio y verde (`cargo test`, `npm test`, `npm run build`).

## Review Focus

1. **Variantes de URL remota** (SSH, `.git` final, mayúsculas, remoto self-hosted): deben parsear al `owner/repo` correcto o dar error claro; nunca vincular a otro repo. *Test en Task 6.*
2. **Configs de proveedor vacíos/corruptos** (`vercel.json` inválido, TOML roto, `.firebaserc` sin `default`): se ignoran con aviso, sin bloquear el alta. *Test en Task 7.*
3. **Paths con espacios, unicode, symlinks o `..`**: se canonicalizan; lo que salga de la raíz se rechaza. *Test en Task 9.*
4. **Keychain no disponible/bloqueado**: error `AUTH_MISSING`/`AUTH_INVALID` claro, sin fallback a texto plano. *Test en Task 4.*
5. **Respuestas GitHub 401/403/5xx y paginación con `Link`**: error tipado y allowlist nunca queda a medias. *Test en Task 5.*

---

## File Structure

```
MlaGIT/
├─ package.json · vite.config.ts · tsconfig.json · index.html
├─ src/
│  ├─ main.tsx · App.tsx
│  ├─ app/{layout,providers}.tsx
│  ├─ features/projects/{Sidebar,AddProjectDialog,EmptyState,hooks}.tsx
│  ├─ features/settings/SettingsPage.tsx
│  ├─ lib/{api.ts,bindings.ts,strings.ts,format.ts}
│  └─ test/setup.ts
├─ src-tauri/
│  ├─ Cargo.toml · tauri.conf.json · build.rs
│  ├─ migrations/0001_init.sql
│  ├─ capabilities/default.json
│  └─ src/
│     ├─ main.rs · lib.rs
│     ├─ commands/{mod,projects,github,settings}.rs
│     ├─ domain/{mod,error,project,provider}.rs
│     ├─ db/{mod,queries}.rs
│     ├─ secrets/{mod,keyring_store}.rs
│     ├─ git/{mod,scan,remote}.rs
│     ├─ github/{mod,client,auth}.rs
│     ├─ providers/{mod,detect,vercel,firebase,netlify,cloudflare,supabase,fly}.rs
│     └─ projects/{mod,service,repo}.rs
└─ docs/superpowers/plans/
```

Límites: `git/` no conoce proveedores; `providers/` no conoce SQLite; `commands/` solo traduce DTO ↔ servicio. `projects/service` orquesta y es el único que toca DB + git + providers a la vez.

---

### Task 1: Scaffold Tauri + React + Tailwind + shadcn

**Files:**
- Create: `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/main.tsx`, `src/App.tsx`, `src/index.css`
- Create: `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/build.rs`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`

**Interfaces:**
- Consumes: nada.
- Produces: `npm run tauri dev`, `npm run build`, `cargo test` y `cargo check` funcionando; alias `@/` → `src/`.

- [ ] **Step 1: Scaffold en carpeta temporal y mover**

```powershell
npm create tauri-app@latest tmp-scaffold -- --template react-ts --manager npm --identifier com.mlagit.app --yes
Get-ChildItem -Force tmp-scaffold | Move-Item -Destination .
Remove-Item tmp-scaffold -Recurse -Force
npm install
```
Si el CLI rechaza flags, responder interactivamente: React → TypeScript → npm → `com.mlagit.app`.

- [ ] **Step 2: Verificar que compila**

Run: `cargo check --manifest-path src-tauri/Cargo.toml`
Expected: `Finished` sin errores.

- [ ] **Step 3: Instalar Tailwind 4 y shadcn**

```powershell
npm install tailwindcss @tailwindcss/vite
npx shadcn@latest init -d
npx shadcn@latest add button dialog input label tabs separator scroll-area toast
```
En `vite.config.ts`: plugin `tailwindcss()` y alias `@` → `./src`. En `src/index.css`: `@import "tailwindcss";` como primera línea.

En `src-tauri/tauri.conf.json` fijar CSP (spec §12):
`"csp": "default-src 'self'; img-src 'self' asset: data:; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost"`.

- [ ] **Step 4: Verificar build de producción**

Run: `npm run build`
Expected: exit 0 y `dist/index.html` generado.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "chore: scaffold tauri + react + tailwind + shadcn"
```

---

### Task 2: Esqueleto de dominio, errores y bindings tipados

**Files:**
- Create: `src-tauri/src/domain/mod.rs`, `domain/error.rs`, `domain/project.rs`, `domain/provider.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`
- Test: `src-tauri/src/domain/error.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: scaffold de Task 1.
- Produces:
  - `pub struct AppError { pub code: ErrorCode, pub message: String, pub retryable: bool, pub details: Option<String> }`
  - `pub enum ErrorCode { GitDetached, GitConflict, GitAuth, GitDirtyWorktree, GitNotRepo, AuthMissing, AuthInvalid, RateLimited, Network, NotFound, ProjectNotAllowed, ProviderResolveFailed, ProviderUnsupported, Io, Config, Internal }`
  - `impl AppError { pub fn new(code: ErrorCode, message: impl Into<String>) -> Self; pub fn retryable(self) -> Self; }`
  - `pub fn redact(input: &str) -> String`
  - `pub type AppResult<T> = Result<T, AppError>;`
  - `Project`, `ProviderId` (enum `Vercel|Firebase|Netlify|Cloudflare|Supabase|Fly`) con `Display` y `FromStr` (`"vercel"`, …).

- [ ] **Step 1: Escribir tests de serialización y redacción**

```rust
#[test]
fn error_serializes_with_stable_code() {
    let e = AppError::new(ErrorCode::AuthMissing, "falta token");
    let v = serde_json::to_value(&e).unwrap();
    assert_eq!(v["code"], "AUTH_MISSING");
    assert_eq!(v["retryable"], false);
}

#[test]
fn redact_hides_tokens() {
    let s = "Bearer ghp_abcdefghijklmnopqrstuvwxyz0123456789 y sbp_demo_token_not_real";
    let out = redact(s);
    assert!(!out.contains("ghp_"));
    assert!(!out.contains("sbp_"));
    assert!(out.contains("redacted"));
}
```

- [ ] **Step 2: Ejecutar y ver fallar**

Run: `cargo test --manifest-path src-tauri/Cargo.toml domain::error`
Expected: FAIL (módulos/tipos inexistentes).

- [ ] **Step 3: Implementar**

`ErrorCode` con `#[serde(rename_all = "SCREAMING_SNAKE_CASE")]`; `redact` con regex `ghp_[A-Za-z0-9]{36}`, `github_pat_[A-Za-z0-9_]{22,}`, `sbp_[a-f0-9]{40}`, `(?i)bearer\s+\S+` → `«redacted»`; `AppError` con `#[derive(Debug, Serialize, specta::Type)]`.

- [ ] **Step 4: Generar bindings TS**

En `lib.rs`, registrar `tauri_specta::Builder<tauri::Wry>::new()` con `collect_commands![]` (vacío por ahora) y exportar a `../src/lib/bindings.ts` con la API de exportación de tauri-specta 2 (`builder.export(...)`, crate `specta-typescript`). Añadir a `Cargo.toml`: `specta = { version = "2", features = ["derive"] }`, `tauri-specta = { version = "2", features = ["derive", "typescript"] }`, `serde`, `serde_json`, `thiserror`, `regex`. Añadir comando `app_version() -> String` como primera prueba del pipeline.

- [ ] **Step 5: Verificar**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Run: `npm run build`
Expected: tests PASS y `src/lib/bindings.ts` contiene `app_version`.

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "feat(core): app error, redaction and typed bindings"
```

---

### Task 3: SQLite, migraciones y repositorios

**Files:**
- Create: `src-tauri/migrations/0001_init.sql`, `src-tauri/src/db/mod.rs`, `src-tauri/src/db/queries.rs`
- Test: `src-tauri/src/db/mod.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `AppError`, `AppResult`.
- Produces:
  - `pub struct Db(Arc<Mutex<rusqlite::Connection>>)` con `Db::open(path: &Path) -> AppResult<Db>`, `Db::open_in_memory() -> AppResult<Db>`, `Db::with<T>(&self, f: impl FnOnce(&mut Connection) -> AppResult<T>) -> AppResult<T>`.
  - `pub struct ProjectRow { id, name, path, remote_url, default_branch, github_owner, github_repo, github_id, created_at, last_opened_at }` (campos `Option` donde corresponde).
  - `queries::{insert_project, list_projects, find_project_by_path, touch_project, upsert_provider_link, insert_deploy_status, replace_activity_log}`.
  - `pub enum ProviderId` persistido como `TEXT` (`"vercel"`…).

- [ ] **Step 1: Escribir tests de migración y constraints**

```rust
#[test]
fn migrates_from_scratch_and_is_idempotent() {
    let db = Db::open_in_memory().unwrap();
    db.with(|c| { migrate(c).unwrap(); Ok(()) }).unwrap();
    db.with(|c| { migrate(c).unwrap(); Ok(()) }).unwrap();
    let n: i64 = db.with(|c| Ok(c.query_row(
        "SELECT count(*) FROM providers", [], |r| r.get(0)).unwrap())).unwrap();
    assert_eq!(n, 6);
}

#[test]
fn deleting_project_cascades_links() {
    // insert project + provider_link + deploy_status, delete project, assert 0 filas
}
```

- [ ] **Step 2: Ver fallar**

Run: `cargo test --manifest-path src-tauri/Cargo.toml db::`
Expected: FAIL.

- [ ] **Step 3: Escribir `0001_init.sql`**

Copiar las tablas de la spec sección 6 (`projects`, `providers`, `provider_links`, `deploy_status`, `http_cache`, `rate_limits`, `settings`, `activity_log`) con `IF NOT EXISTS` y el seed:

```sql
INSERT INTO providers (id, display_name) VALUES
 ('vercel','Vercel'), ('firebase','Firebase Hosting'), ('netlify','Netlify'),
 ('cloudflare','Cloudflare Pages'), ('supabase','Supabase'), ('fly','Fly.io');
```

- [ ] **Step 4: Implementar `Db` y aplicar migraciones**

`rusqlite_migration::Migrations::new(vec![M::up(include_str!("../../migrations/0001_init.sql"))])`; al abrir: `PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;` y `migrations.to_latest(&mut conn)`.

- [ ] **Step 5: Verificar**

Run: `cargo test --manifest-path src-tauri/Cargo.toml db::` → PASS.

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "feat(db): schema, migrations and project queries"
```

---

### Task 4: Secretos en keychain

**Files:**
- Create: `src-tauri/src/secrets/mod.rs`, `src-tauri/src/secrets/keyring_store.rs`
- Test: `src-tauri/src/secrets/mod.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `AppError`.
- Produces:
  - `pub trait SecretStore: Send + Sync { fn get(&self, key: &str) -> AppResult<Option<String>>; fn set(&self, key: &str, value: &str) -> AppResult<()>; fn delete(&self, key: &str) -> AppResult<()>; }`
  - `pub struct KeyringStore { service: &'static str }` con `KeyringStore::new()` (`service = "MlaGIT"`).
  - `pub struct MemoryStore(Mutex<HashMap<String, String>>)` (siempre compilado; usado en tests y como fallback de test E2E).
  - Claves: `"github/pat"`, `"github/login"`; futuras `"<provider>/token"`.

- [ ] **Step 1: Escribir tests**

```rust
#[test]
fn memory_store_roundtrip_and_delete() { /* set → get Some → delete → get None */ }

#[test]
fn missing_secret_maps_to_auth_missing() {
    let store = MemoryStore::default();
    assert_eq!(store.get("github/pat").unwrap(), None);
}
```

- [ ] **Step 2: Ver fallar** → `cargo test ... secrets::` FAIL.

- [ ] **Step 3: Implementar**

`keyring::Entry::new(self.service, key)`; mapear `keyring::Error::NoEntry` → `Ok(None)`, el resto → `AppError::new(ErrorCode::AuthMissing, "keychain no disponible")`. Prohibido cualquier fallback a archivo.

- [ ] **Step 4: Verificar** → PASS.

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(secrets): keyring store with auth error mapping"
```

---

### Task 5: Cliente GitHub y allowlist

**Files:**
- Create: `src-tauri/src/github/mod.rs`, `github/client.rs`, `github/auth.rs`
- Test: `src-tauri/src/github/client.rs` (`#[cfg(test)]`, `wiremock`)

**Interfaces:**
- Consumes: `SecretStore`, `AppError`.
- Produces:
  - `pub struct GithubClient { http: reqwest::Client, api: String }` con `GithubClient::new()`, `with_api_base(base: &str)` (tests).
  - `pub struct GithubAccount { pub login: String, pub id: u64, pub name: Option<String>, pub avatar_url: Option<String> }`
  - `pub async fn verify_token(&self, pat: &str) -> AppResult<GithubAccount>` (GET `/user`)
  - `pub async fn list_orgs(&self, pat: &str) -> AppResult<Vec<String>>` (GET `/user/orgs?per_page=100`, sigue `Link rel="next"`)
  - `pub fn is_allowed(owner: &str, allowlist: &[String]) -> bool` (case-insensitive).
  - `pub async fn connect(store: &dyn SecretStore, client: &GithubClient, pat: &str) -> AppResult<Allowlist>` donde `Allowlist { owners: Vec<String> }` incluye login + orgs, minúsculas y ordenadas; se guarda en `settings` clave `github.allowlist`.

- [ ] **Step 1: Escribir tests con wiremock**

```rust
#[tokio::test]
async fn verify_token_returns_account() { /* 200 {"login":"mla","id":7} → login == "mla" */ }

#[tokio::test]
async fn invalid_token_maps_to_auth_invalid() { /* 401 → code AUTH_INVALID, retryable false */ }

#[tokio::test]
async fn pagination_follows_link_header() { /* 2 páginas → 3 orgs, sin duplicados */ }

#[tokio::test]
async fn server_error_is_retryable() { /* 500 → NETWORK, retryable true */ }
```

- [ ] **Step 2: Ver fallar** → FAIL.

- [ ] **Step 3: Implementar**

`reqwest` con `rustls`, timeout 15 s, `User-Agent: MlaGIT/0.1`, header `Authorization: Bearer <pat>`. Interpretar 401 → `AUTH_INVALID`; 403 con `x-ratelimit-remaining: 0` → `RATE_LIMITED` (`retryable`); otros 4xx → `NOT_FOUND`/`CONFIG`; 5xx/timeout → `NETWORK` retryable. Paginación: parsear `Link` y tope de 10 páginas.

- [ ] **Step 4: Verificar** → PASS.

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(github): token verification, org allowlist and pagination"
```

---

### Task 6: Escaneo de repos y parseo de remoto

**Files:**
- Create: `src-tauri/src/git/mod.rs`, `git/remote.rs`, `git/scan.rs`
- Test: `git/remote.rs` + `git/scan.rs` (`tempfile`)

**Interfaces:**
- Consumes: `AppError`.
- Produces:
  - `pub struct GithubRepoRef { pub owner: String, pub repo: String }` + `impl Display` (`owner/repo`).
  - `pub fn parse_remote(url: &str) -> Option<GithubRepoRef>` — soporta `https://github.com/o/r(.git)?`, `git@github.com:o/r.git`, `ssh://git@github.com/o/r.git`, case-insensitive en host, recorta espacios y `/` final.
  - `pub struct RepoScan { pub root: PathBuf, pub remote_url: Option<String>, pub github: Option<GithubRepoRef>, pub default_branch: Option<String>, pub files: BTreeMap<String, String> }` (contenido ≤ 256 KB por archivo).
  - `pub fn open_or_init(path: &Path, init: bool) -> AppResult<git2::Repository>`
  - `pub fn scan(path: &Path, config_files: &[&str]) -> AppResult<RepoScan>` (lee `origin`, HEAD y solo los archivos pedidos).
  - `pub fn canonical_project_path(path: &Path) -> AppResult<PathBuf>` (canonicaliza y exige directorio existente).

- [ ] **Step 1: Escribir tests de variantes**

```rust
#[test]
fn parses_all_github_remote_forms() {
    for url in [
        "https://github.com/Mla-Ex/r.git",
        "https://github.com/Mla-Ex/r",
        "git@github.com:Mla-Ex/r.git",
        "ssh://git@github.com/Mla-Ex/r.git",
        "https://GitHub.com/Mla-Ex/r.git/",
    ] {
        let r = parse_remote(url).unwrap();
        assert_eq!((r.owner.as_str(), r.repo.as_str()), ("Mla-Ex", "r"));
    }
}

#[test]
fn rejects_non_github_remote() {
    assert!(parse_remote("git@gitlab.com:o/r.git").is_none());
    assert!(parse_remote("https://github.com/o").is_none());
}
```

- [ ] **Step 2: Escribir test de scan sobre repo temporal**

```rust
#[test]
fn scan_reads_remote_and_requested_files() {
    // init repo, remote origin = https://github.com/o/r.git,
    // escribe vercel.json "{}" y otro.txt, scan(&["vercel.json"])
    // assert github == Some(o/r), files contiene solo vercel.json
}
```

- [ ] **Step 3: Ver fallar** → FAIL.

- [ ] **Step 4: Implementar** y añadir `git2 = "0.20"`, `tempfile = "3"` (dev).

- [ ] **Step 5: Verificar** → PASS.

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "feat(git): remote parsing and repo scan"
```

---

### Task 7: Detección de los seis proveedores

**Files:**
- Create: `src-tauri/src/providers/mod.rs`, `providers/detect.rs`, `providers/{vercel,firebase,netlify,cloudflare,supabase,fly}.rs`
- Test: `providers/detect.rs` + un `#[cfg(test)]` por provider

**Interfaces:**
- Consumes: `RepoScan`, `ProviderId`.
- Produces:
  - `pub enum Confidence { Exact, NameOnly }` → `"exact" | "name-only"`.
  - `pub struct Detection { pub provider: ProviderId, pub source_file: String, pub external_id: Option<String>, pub external_label: Option<String>, pub confidence: Confidence }`
  - `pub trait Detector { fn provider(&self) -> ProviderId; fn config_files(&self) -> &'static [&'static str]; fn detect(&self, scan: &RepoScan) -> Option<Detection>; }`
  - `pub fn registry() -> Vec<Box<dyn Detector>>` (orden estable) y `pub fn detect_all(scan: &RepoScan) -> Vec<Detection>`.

Tabla de detección (spec §10.2):

| Provider | Archivo | Campo → id |
|---|---|---|
| Vercel | `.vercel/project.json` | `projectId` (exact); `vercel.json` (name-only) |
| Firebase | `.firebaserc` | `projects.default` (exact) |
| Netlify | `.netlify/state.json` | `siteId` (exact); `netlify.toml` (name-only) |
| Cloudflare | `wrangler.toml` / `wrangler.jsonc` | `name` (name-only), `account_id` opcional |
| Supabase | `supabase/config.toml` | `project_id` (exact) |
| Fly | `fly.toml` | `app` (exact) |

- [ ] **Step 1: Tests por provider con archivos reales mínimos**

```rust
#[test]
fn detects_vercel_from_project_json() {
    let scan = scan_with(&[(".vercel/project.json", r#"{"projectId":"prj_1","orgId":"team_1"}"#)]);
    let d = Vercel.detect(&scan).unwrap();
    assert_eq!(d.external_id.as_deref(), Some("prj_1"));
    assert!(matches!(d.confidence, Confidence::Exact));
}

#[test]
fn corrupt_config_is_ignored_without_panic() {
    let scan = scan_with(&[("vercel.json", "{ no json")]);
    assert!(detect_all(&scan).is_empty());
}
```

Equivalentes para los otros cinco.

- [ ] **Step 2: Ver fallar** → FAIL.

- [ ] **Step 3: Implementar**

Añadir `toml = "0.8"`, `json5 = "0.4"`. Cada detector devuelve `None` ante JSON/TOML inválido o campo ausente (log `warn`), nunca `panic!`. `detect_all` deduplica por `ProviderId` prefiriendo `Exact`.

- [ ] **Step 4: Verificar** → PASS.

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(providers): file-based detection for six providers"
```

---

### Task 8: Persistencia de proyectos y links

**Files:**
- Create: `src-tauri/src/projects/mod.rs`, `projects/repo.rs`
- Modify: `src-tauri/src/db/queries.rs`
- Test: `src-tauri/src/projects/repo.rs`

**Interfaces:**
- Consumes: `Db`, `ProjectRow`, `Detection`, `ProviderId`.
- Produces:
  - `pub struct ProjectRepo { db: Db }` (`Db` ya es clonable por dentro)
  - `ProjectRepo::insert(&self, p: &NewProject) -> AppResult<ProjectRow>`
  - `ProjectRepo::link_provider(&self, project_id: &str, d: &Detection) -> AppResult<()>` (upsert + `deploy_status` `unknown`)
  - `ProjectRepo::list(&self) -> AppResult<Vec<ProjectRow>>` ordenado por `last_opened_at DESC NULLS LAST, name`
  - `ProjectRepo::touch(&self, id: &str) -> AppResult<()>`
  - `ProjectRepo::find_by_path(&self, canonical: &str) -> AppResult<Option<ProjectRow>>`
  - `NewProject { id, name, path, remote_url, default_branch, github_owner, github_repo }`

- [ ] **Step 1: Tests**

```rust
#[test]
fn insert_is_idempotent_by_path() { /* segundo insert mismo path → CONFIG */ }

#[test]
fn link_twice_updates_and_keeps_single_deploy_row() { /* count == 1 */ }

#[test]
fn list_orders_by_last_opened() { /* touch uno, queda primero */ }
```

- [ ] **Step 2: Ver fallar** → FAIL.
- [ ] **Step 3: Implementar** (transacciones; timestamps ISO-8601 UTC con `chrono`).
- [ ] **Step 4: Verificar** → PASS.
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(projects): persistence for projects and provider links"
```

---

### Task 9: Servicio de alta de proyecto local

**Files:**
- Create: `src-tauri/src/projects/service.rs`
- Test: `src-tauri/src/projects/service.rs`

**Interfaces:**
- Consumes: `ProjectRepo`, `scan`, `canonical_project_path`, `detect_all`, `is_allowed`.
- Produces:
  - `pub struct ProjectService { repo: ProjectRepo, allowlist: Vec<String> }`
  - `ProjectService::add_local(&self, path: &Path, init: bool) -> AppResult<(ProjectRow, Vec<Detection>)>`
  - Reglas: path canónico debe existir y ser directorio; si ya está registrado → `CONFIG` con el id existente en `details`; repo sin remoto se acepta como local-only; remoto GitHub con owner fuera de allowlist → `PROJECT_NOT_ALLOWED`; remoto no-GitHub se acepta sin link a GitHub.
  - `ProjectService::remove(&self, id: &str) -> AppResult<()>` (solo DB; nunca borra archivos en Fase 0).

- [ ] **Step 1: Tests**

```rust
#[test]
fn rejects_path_outside_allowed_root() { /* build path con ".." → IO/CONFIG, no insert */ }

#[test]
fn rejects_foreign_github_owner() {
    // repo temporal con origin https://github.com/otro/r.git, allowlist ["mla"]
    // → PROJECT_NOT_ALLOWED y DB vacía
}

#[test]
fn accepts_local_repo_without_remote() { /* → github_owner None, detections vacías */ }

#[test]
fn registers_detections_as_links() { /* vercel.json fixture → 1 link vercel */ }
```

- [ ] **Step 2: Ver fallar** → FAIL.
- [ ] **Step 3: Implementar** con `spawn_blocking` para escaneo Git.
- [ ] **Step 4: Verificar** → PASS.
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(projects): add local project with allowlist and detection"
```

---

### Task 10: Clonado desde GitHub

**Files:**
- Create: `src-tauri/src/git/clone.rs`
- Modify: `src-tauri/src/projects/service.rs`
- Test: `src-tauri/src/git/clone.rs`, `src-tauri/src/projects/service.rs`

**Interfaces:**
- Consumes: `SecretStore`, `ProjectService`, `parse_remote`.
- Produces:
  - `pub struct CloneOptions { pub repo_full_name: String, pub dest: PathBuf, pub pat: String }`
  - `pub fn clone_repo(opts: &CloneOptions) -> AppResult<PathBuf>` — valida `^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$`; `dest` debe no existir o estar vacío; clona `https://github.com/{full}.git` con `RemoteCallbacks` (usuario `x-access-token`, password `pat`); devuelve el path canónico.
  - `ProjectService::clone_from_github(&self, repo_full_name: &str, dest: &Path) -> AppResult<(ProjectRow, Vec<Detection>)>` — valida allowlist **antes** de tocar disco.

- [ ] **Step 1: Test de clonado con origen local**

```rust
#[test]
fn clones_local_bare_origin_and_registers_project() {
    // bare repo temporal con 1 commit; repo_full_name "mla/demo" mapeado a file://...
    // destino vacío → clone_repo_file(...) → .git existe y service lo registra
}
```
Para el test, `clone_repo` acepta un `url_override: Option<String>` solo visible en `#[cfg(test)]`.

- [ ] **Step 2: Test de validación**

```rust
#[test]
fn rejects_invalid_repo_name_before_network() { /* "../x" → CONFIG */ }
#[test]
fn rejects_existing_non_empty_dest() { /* IO */ }
```

- [ ] **Step 3: Ver fallar** → FAIL.
- [ ] **Step 4: Implementar** y verificar → PASS.
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(git): clone from github and register project"
```

---

### Task 11: Comandos Tauri y UI base

**Files:**
- Create: `src-tauri/src/commands/{mod,projects,github,settings}.rs`
- Create: `src/lib/api.ts`, `src/lib/strings.ts`, `src/app/layout.tsx`
- Create: `src/features/projects/{Sidebar,AddProjectDialog,EmptyState,hooks}.ts(x)`
- Create: `src/features/settings/SettingsPage.tsx`, `src/test/setup.ts`
- Modify: `src/App.tsx`, `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`
- Test: `src/features/projects/AddProjectDialog.test.tsx`, `Sidebar.test.tsx`

**Interfaces:**
- Consumes: todo lo anterior.
- Produces comandos: `projects_list`, `projects_add_local { path, init }`, `projects_clone { repoFullName, dest }`, `projects_remove { projectId }`, `github_connect { token }`, `github_disconnect`, `github_account`, `github_allowlist`, `app_version`.
- Eventos: `project://added`, `project://removed`, `github://connected`.
- Componentes: `<Sidebar projects selectedId onSelect onAdd />`, `<AddProjectDialog open onOpenChange onAdded />`, `<EmptyState onAdd />`.

- [ ] **Step 1: Tests de UI**

```tsx
it("muestra error si la ruta está vacía", async () => {
  render(<AddProjectDialog open onOpenChange={vi.fn()} onAdded={vi.fn()} />);
  await user.click(screen.getByRole("button", { name: /añadir/i }));
  expect(screen.getByText(/ruta obligatoria/i)).toBeInTheDocument();
});

it("lista proyectos y marca el activo", () => {
  render(<Sidebar projects={[p1, p2]} selectedId={p2.id} onSelect={vi.fn()} onAdd={vi.fn()} />);
  expect(screen.getByText("p2")).toHaveAttribute("aria-current", "true");
});

it("empty state invita a añadir", () => { /* render EmptyState → 1 botón */ });
```

- [ ] **Step 2: Configurar Vitest**

`npm i -D vitest jsdom @testing-library/react @testing-library/user-event @testing-library/jest-dom`; en `vite.config.ts` añadir `test: { environment: "jsdom", setupFiles: "./src/test/setup.ts" }`; script `"test": "vitest run"`. En `setup.ts`: `import "@testing-library/jest-dom/vitest"`.

- [ ] **Step 3: Ver fallar** → `npm test` FAIL.

- [ ] **Step 4: Implementar comandos y UI**

Comandos devuelven DTOs de `bindings.ts`; la UI usa TanStack Query (`useQuery(["projects"])`, invalidación por evento `project://added`). Elegir carpeta con `@tauri-apps/plugin-dialog` (`open({ directory: true })`): instalar `tauri-plugin-dialog` en Cargo, registrarlo en `lib.rs`, añadir `dialog:allow-open` a `capabilities/default.json` y `npm i @tauri-apps/plugin-dialog`. Ajustes: input de PAT con botón "Conectar", muestra login y allowlist, nunca el token. Rutas y textos en `strings.ts`.

- [ ] **Step 5: Verificar**

Run: `npm test` → PASS.
Run: `npm run build` → PASS.
Run: `npm run tauri dev` → la ventana abre y se puede añadir un proyecto de prueba.

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "feat(ui): project sidebar, add dialog and github settings"
```

---

### Task 12: Aceptación de fase y documentación

**Files:**
- Create: `README.md`, `docs/checklists/fase-0.md`
- Modify: `docs/superpowers/specs/2026-12-05-mlagit-design.md` (marcar Fase 0 como hecha solo si todo pasa)

- [ ] **Step 1: Checklist manual**

`docs/checklists/fase-0.md`:

```markdown
- [ ] Añadir carpeta con `vercel.json` → aparece con badge Vercel.
- [ ] Añadir carpeta repo GitHub de mi cuenta → vinculada (owner/repo visibles).
- [ ] Añadir carpeta con owner ajeno → rechazada con mensaje claro.
- [ ] Reiniciar la app → proyectos siguen y el último abierto se restaura.
- [ ] Token en Administrador de credenciales de Windows bajo "MlaGIT"; no aparece en la DB (`strings mlagit.db | findstr ghp_` sin resultados).
- [ ] Config corrupta (`vercel.json` inválido) no impide el alta.
- [ ] Clonar un repo de mi cuenta a carpeta nueva → queda registrado.
```

- [ ] **Step 2: Ejecutar la suite completa**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Run: `npm test && npm run build`
Expected: todo PASS.

- [ ] **Step 3: Commit**

```bash
git add -A && git commit -m "docs: fase 0 checklist and readme"
```

---

## Notas de ejecución

- Orden estricto: cada tarea asume las interfaces de la anterior.
- Los planes de Fase 1 (Git), 2 (GitHub), 3 (Vercel/Netlify/Cloudflare) y 4 (Firebase/Supabase/Fly + pulido) se escriben al cerrar la fase anterior, reutilizando los tipos `ProjectRow`, `ProviderId`, `Detection` y `AppError` definidos aquí.
- Fuera de alcance en Fase 0: stage/commit, polling, tokens de proveedores y cualquier llamada a APIs de deploy.
