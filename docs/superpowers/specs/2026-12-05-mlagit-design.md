# MlaGIT — Diseño técnico v1

Estado: aprobado; Fases 0, 1, 2, 3 y 4 implementadas (2026-12-06), pendiente de checklists manuales.
Fecha: 2026-12-05

## 1. Resumen

MlaGIT es una aplicación de escritorio **local-first** para gestionar únicamente
los proyectos propios de una persona: control de versiones real sobre el disco
(Git), operaciones de GitHub (PRs, Actions, releases) y estado de despliegues en
cinco proveedores (Vercel, Netlify, Cloudflare Pages, Supabase, Fly.io).

> Nota (2026-12-06): Firebase se descartó como proveedor por su auth OAuth2/IAM.
> Quedan cinco.

Stack: **Tauri 2 + Rust** para todo el I/O, **React 19 + TypeScript + Vite +
Tailwind 4 + shadcn/ui** para la interfaz. Sin backend propio: los tokens viven
en el keychain del sistema y las llamadas salen del proceso Rust.

> Nota de implementación (2026-12-06): el scaffold oficial generó Rust edition
> 2024 y shadcn/ui con el estilo `base-nova` (Base UI). Se mantienen ambos.

## 2. Objetivos y no-objetivos

### Objetivos

- Ver en un solo lugar el estado de mis proyectos: cambios sin commit,
  ahead/behind, último commit y último deploy.
- Hacer el ciclo diario completo sin salir de la app: revisar diff, stagear por
  hunk, commitear, push/pull, cambiar de branch, resolver conflictos.
- Operar GitHub: PRs, checks, Actions, tags y releases.
- Detectar automáticamente qué proveedor usa cada repo y mostrar su estado real.
- Funcionar offline en modo lectura con lo último cacheado.

### No-objetivos (v1)

- Servidor, multiusuario, equipos o permisos propios.
- SSH (solo HTTPS en v1), submódulos, LFS, hooks personalizados, rebase
  interactivo.
- Editor de código o terminal embebida.
- Ejecutar CI localmente.
- Repos que no estén en la allowlist de owners del usuario.

## 3. Flujos principales

**Primer uso:** conectar GitHub con un PAT → la app lee `/user` y `/user/orgs`
y guarda la allowlist → el usuario añade carpetas locales o clona un repo →
se detecta el remoto y los proveedores → dashboard.

**Ciclo diario:** cambiar archivos → la app refresca status (watcher) → revisar
diff y stagear hunks → commit → push → ver PR/checks y el deploy resultante.

**Al volver:** abrir la app → dashboard con caché + refresco en segundo plano →
badge de deploys fallidos y de PRs que piden revisión.

## 4. Requisitos funcionales

### 4.1 Proyectos

- RF-01 Añadir carpeta local existente. Si no es repo Git, ofrecer `init`.
- RF-02 Clonar un repo de la cuenta del usuario a una carpeta elegida.
- RF-03 Leer `origin`, parsear `owner/repo` y vincular a GitHub.
- RF-04 Rechazar repos cuyo owner no esté en la allowlist.
- RF-05 Persistir la lista y el último proyecto abierto entre sesiones.
- RF-06 Detectar el proveedor de deploy de cada proyecto al añadirlo.

### 4.2 Git

- RF-10 Estado del worktree (staged, unstaged, untracked, conflictos).
- RF-11 Diff por archivo y por commit, con conteo de líneas.
- RF-12 Stage/unstage por archivo y por hunk.
- RF-13 Commit con mensaje; `amend` opcional con confirmación.
- RF-14 Fetch, pull (fast-forward o merge) y push con progreso.
- RF-15 Branches: listar, crear, cambiar, borrar (con confirmación), merge.
- RF-16 Conflictos: listar, resolver por archivo (ours/theirs/manual), marcar resuelto.
- RF-17 Historial paginado con autor, fecha y asunto.
- RF-18 Nunca perder trabajo: operaciones destructivas requieren confirmación
  explícita y se registran en el log de actividad.

### 4.3 GitHub

- RF-20 Autenticación con PAT almacenado en keychain; validar al guardar.
- RF-21 Dashboard batcheado vía GraphQL (un round-trip para N repos).
- RF-22 PRs: listar, abrir en navegador, crear, ver checks y estado de review.
- RF-23 Actions: últimos runs por repo, estado y enlace a logs.
- RF-24 Releases y tags: listar, crear tag/release.
- RF-25 Mostrar rate limit restante y respetar `Retry-After`/`X-RateLimit-Reset`.

### 4.4 Proveedores

- RF-30 Interfaz única `DeployProvider`; cinco implementaciones.
- RF-31 Detección por archivos de configuración del repo.
- RF-32 Verificación de credenciales por proveedor con test de conexión.
- RF-33 Resolución del recurso remoto (proyecto/site/app) por vinculación
  automática cuando la API la expone y por nombre + confirmación cuando no.
- RF-34 Estado del último deploy: estado, commit, URL, fecha.
- RF-35 Refresco manual y automático con backoff; badge en el rail.

### 4.5 Sistema

- RF-40 Command palette (Ctrl+K) para proyectos y acciones.
- RF-41 Notificaciones de escritorio para deploy fallido y PR que pide review,
  configurables y con anti-spam.
- RF-42 Log de actividad local (sin tokens) visible en Ajustes.

## 5. Arquitectura

```
┌──────────────────────────── WebView (React) ────────────────────────────┐
│  UI (shadcn) · TanStack Query · Zustand · bindings tipados (specta)      │
└───────────────▲───────────────────────────────┬─────────────────────────┘
                │ comandos tipados              │ eventos
┌───────────────┴───────────────────────────────▼─────────────────────────┐
│                          Core Rust (Tauri 2)                            │
│  commands/  ──  domain/  ──  git/  ──  github/  ──  providers/           │
│  jobs/ (scheduler)  ·  db/ (SQLite WAL)  ·  secrets/ (keyring)          │
└───────┬──────────────────┬───────────────────┬──────────────────────────┘
        │ libgit2          │ HTTPS             │ HTTPS
     disco local      api.github.com     Vercel/Netlify/CF/Supabase/Fly/Google
```

Reglas de arquitectura:

- El frontend **nunca** recibe ni envía tokens.
- Todo acceso a red y disco ocurre en Rust; el webview solo consume DTOs.
- Cada dominio expone comandos finos y testeables; la lógica de negocio no vive
  en los comandos.
- Un error de un proveedor no bloquea el resto del dashboard (aislamiento por
  plugin y por proyecto).

### 5.1 Estructura del repositorio

```
MlaGIT/
├─ package.json · vite.config.ts · tsconfig.json
├─ src/
│  ├─ app/            # layout, router, providers de estado
│  ├─ features/       # projects, changes, history, branches, pulls,
│  │                  # actions, releases, deploys, settings
│  ├─ components/ui/  # shadcn
│  └─ lib/            # bindings generados, formato, hooks
├─ src-tauri/
│  ├─ Cargo.toml · tauri.conf.json
│  ├─ migrations/
│  └─ src/
│     ├─ main.rs · lib.rs
│     ├─ commands/{projects,git,github,providers,settings}.rs
│     ├─ domain/{project,repo,deploy,error}.rs
│     ├─ git/{engine,status,diff,stage,branches,conflicts,remote}.rs
│     ├─ github/{client,auth,graphql,rest,cache,ratelimit}.rs
│     ├─ providers/{mod.rs,vercel.rs,netlify.rs,
│     │              cloudflare.rs,supabase.rs,fly.rs}
│     ├─ jobs/{scheduler,watcher,notifications}.rs
│     ├─ db/{mod,migrations,queries}.rs
│     └─ secrets/keyring.rs
└─ docs/superpowers/specs/
```

## 6. Modelo de datos

SQLite en `app_data_dir/mlagit.db`, WAL, `foreign_keys=ON`. Migraciones
versionadas con `rusqlite_migration`.

```sql
CREATE TABLE projects (
  id            TEXT PRIMARY KEY,
  name          TEXT NOT NULL,
  path          TEXT NOT NULL UNIQUE,
  remote_url    TEXT,
  default_branch TEXT,
  github_owner  TEXT,
  github_repo   TEXT,
  github_id     INTEGER,
  created_at    TEXT NOT NULL,
  last_opened_at TEXT
);

CREATE TABLE providers (
  id           TEXT PRIMARY KEY,      -- vercel | netlify | cloudflare | supabase | fly
  display_name TEXT NOT NULL,
  enabled      INTEGER NOT NULL DEFAULT 0,
  token_ref    TEXT,                  -- clave en keyring, nunca el token
  account_label TEXT,
  last_verified_at TEXT
);

CREATE TABLE provider_links (
  id             TEXT PRIMARY KEY,
  project_id     TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  provider_id    TEXT NOT NULL REFERENCES providers(id),
  external_id    TEXT NOT NULL,
  external_label TEXT,
  web_url        TEXT,
  auto_detected  INTEGER NOT NULL DEFAULT 1,
  config_json    TEXT,
  UNIQUE (project_id, provider_id, external_id)
);

CREATE TABLE deploy_status (
  provider_link_id TEXT PRIMARY KEY REFERENCES provider_links(id) ON DELETE CASCADE,
  state            TEXT NOT NULL,     -- success | building | queued | failed | canceled | unknown
  deploy_url       TEXT,
  commit_sha       TEXT,
  commit_message   TEXT,
  created_at       TEXT,
  checked_at       TEXT NOT NULL,
  payload_json     TEXT
);

CREATE TABLE http_cache (
  key        TEXT PRIMARY KEY,        -- metodo + url + variante
  etag       TEXT,
  body       BLOB,
  fetched_at TEXT NOT NULL
);

CREATE TABLE rate_limits (
  scope      TEXT PRIMARY KEY,        -- github | vercel | ...
  remaining  INTEGER,
  reset_at   TEXT
);

CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE activity_log (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  at         TEXT NOT NULL,
  kind       TEXT NOT NULL,
  project_id TEXT,
  summary    TEXT NOT NULL
);
```

Seed de `providers`: ids anteriores, `enabled=0`, sin token.

## 7. Contratos de comandos y eventos

Nombres en Rust `snake_case`; `tauri-specta` genera el cliente TS tipado.
Ejemplo de superficie:

```ts
projects.list(): Project[]
projects.addLocal({ path }): Project
projects.clone({ repoFullName, dest }): Project
projects.remove({ projectId, deleteFiles: false }): void

git.status({ projectId }): WorktreeStatus
git.stage({ projectId, paths }): void
git.stageHunks({ projectId, path, hunkIds }): void
git.unstage({ projectId, paths }): void
git.commit({ projectId, message, amend? }): CommitInfo
git.fetch({ projectId }): void
git.pull({ projectId, strategy: "ff" | "merge" }): PullResult
git.push({ projectId, setUpstream? }): PushResult
git.log({ projectId, cursor?, limit }): CommitPage
git.diff({ projectId, target: "worktree" | "staged" | { sha } }): FileDiff[]
git.branches({ projectId }): Branch[]
git.createBranch({ projectId, name, checkout }): Branch
git.checkout({ projectId, name }): void
git.merge({ projectId, name }): MergeResult
git.conflicts({ projectId }): ConflictFile[]
git.resolveConflict({ projectId, path, strategy: "ours" | "theirs" | "manual", content? }): void

github.connect({ token }): GithubAccount
github.disconnect(): void
github.pulls({ projectId, state }): PullRequest[]
github.createPull({ projectId, title, body, head, base, draft }): PullRequest
github.pullChecks({ projectId, number }): CheckRun[]
github.actionsRuns({ projectId, limit }): WorkflowRun[]
github.releases({ projectId }): Release[]
github.createRelease({ projectId, tag, name, body, draft }): Release

providers.list(): ProviderInfo[]
providers.setToken({ providerId, token | serviceAccountJson }): ProviderAccount
providers.test({ providerId }): ProviderHealth
providers.detect({ projectId }): Detection[]
providers.link({ projectId, providerId, externalId }): ProviderLink
providers.refresh({ projectId? }): void
```

DTOs clave:

```ts
type WorktreeStatus = {
  branch: string | null
  upstream: string | null
  ahead: number
  behind: number
  staged: FileChange[]
  unstaged: FileChange[]
  untracked: string[]
  conflicts: string[]
  clean: boolean
}

type FileChange = {
  path: string
  oldPath?: string
  status: "added" | "modified" | "deleted" | "renamed" | "typechange"
  additions: number
  deletions: number
  hunks: Hunk[]   // solo en git.diff
}

type Detection = {
  providerId: ProviderId
  sourceFile: string
  externalId?: string
  externalLabel?: string
  confidence: "exact" | "name-only"
}

type DeploySnapshot = {
  state: "success" | "building" | "queued" | "failed" | "canceled" | "unknown"
  deployUrl?: string
  commitSha?: string
  commitMessage?: string
  createdAt?: string
  checkedAt: string
}
```

Eventos (payload tipado): `project://status`, `git://progress`,
`github://rate-limit`, `provider://deploy`, `job://error`,
`notification://deploy-failed`, `notification://review-requested`.

## 8. Capa Git

Motor: `git2` sobre el repo real. Sin abstracción de "repo virtual": la app
opera el `.git` que ya existe.

- **Status**: `Repository::statuses` con `StatusOptions` (include untracked,
  recurse untracked dirs, rename detection). Debounce de 400 ms por watcher.
- **Diff**: `Diff::print` no; se serializa `Diff` a `FileDiff` con `hunks`,
  `lines` (origin + contenido) y conteos. Límite de 2 MB por archivo y 5000
  líneas; por encima se muestra resumen y botón "abrir en editor externo".
- **Stage por hunk**: se construye un parche unificado solo con los hunks
  seleccionados, `Diff::from_buffer` + `Repository::apply(ApplyLocation::Index)`.
  Unstage: `reset_default` sobre la ruta en el index.
- **Commit**: `Index::write_tree` + `Repository::commit`. `amend` reescribe el
  HEAD previa confirmación.
- **Remotos**: HTTPS únicamente. Credenciales por `RemoteCallbacks`:
  `Cred::userpass_plaintext(login, pat)`; fallback `x-access-token`. El PAT se
  lee del keyring en el momento del push, nunca se serializa a disco.
- **Pull**: `AnnotatedCommit` + `merge_analysis`; fast-forward automático,
  merge normal si hay divergencia, conflicto reportado como resultado (no error
  fatal).
- **Conflictos**: `Index::conflicts`; se guardan los tres blobs (ancestor, ours,
  theirs). Resolución ours/theirs escribe el blob y `index.add_path`;
  manual escribe el contenido editado. Al quedar cero conflictos se permite
  commit de merge.
- **Watcher**: `notify` sobre la raíz del repo, ignorando `.git` salvo
  `HEAD`/`index`, con debounce y tope de 1 evento/segundo por proyecto.

Reglas de seguridad:

- Prohibido `reset --hard`, `clean -fdx` y borrado de ramas sin confirmación
  tipada (`borrar <branch>`).
- `pull` nunca descarta cambios locales: si el worktree está sucio, se bloquea
  con mensaje claro.
- Toda operación escribe en `activity_log` salvo lecturas.

## 9. Capa GitHub

- **Auth**: PAT fine-grained (repositorios propios, `Contents: RW`,
  `Pull requests: RW`, `Actions: R`, `Metadata: R`) o classic. Se valida con
  `GET /user`; se guarda en keyring como `github/pat` y `github/login`.
- **Allowlist**: `GET /user` + `GET /user/orgs` (paginado) al conectar y a
  demanda. Se guarda en `settings`.
- **Dashboard**: una query GraphQL con aliases para hasta 50 repos
  (`defaultBranchRef`, `stargazerCount`, `pullRequests(states: OPEN)`,
  `object(expression: "HEAD")`). Resultado cacheado 60 s.
- **REST** para escrituras y listados largos: PRs, checks, Actions, releases.
- **Caché**: `If-None-Match` + ETag en `http_cache`; 304 actualiza `fetched_at`.
  TTL duro por recurso (60 s dashboard, 5 min releases, 30 s Actions en foco).
- **Rate limit**: cabeceras `X-RateLimit-*`; se muestra en barra de estado. Con
  `remaining < 10%` se pausa el polling y se avisa. 403/429 con
  `Retry-After` → backoff exponencial 1, 2, 4, 8, 16, 32 s (máx. 5 min).

## 10. Proveedores

### 10.1 Interfaz

```rust
#[async_trait]
pub trait DeployProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn capabilities(&self) -> Capabilities; // supports_auto_link, supports_logs, ...
    fn detect(&self, scan: &RepoScan) -> Vec<Detection>;
    fn auth_kind(&self) -> AuthKind;       // Token | GoogleServiceAccount | None
    async fn verify(&self, cred: &Credential) -> Result<AccountInfo, ProviderError>;
    async fn resolve(
        &self,
        ctx: &ProjectCtx,
        det: &Detection,
        cred: &Credential,
    ) -> Result<Option<ExternalTarget>, ProviderError>;
    async fn status(
        &self,
        target: &ExternalTarget,
        cred: &Credential,
    ) -> Result<DeploySnapshot, ProviderError>;
    fn web_url(&self, target: &ExternalTarget) -> String;
}
```

`RepoScan` contiene la ruta, archivos de config encontrados (contenido
limitado a 256 KB) y el `owner/repo` remoto. Cada provider declara sus
archivos; el escaneo los lee una vez.

### 10.2 Detección y vinculación

| Proveedor | Archivos | ID extraído | Vinculación al repo |
|---|---|---|---|
| Vercel | `vercel.json`, `.vercel/project.json` | `projectId`, `orgId` | API expone `link.type=github` → automática |
| Netlify | `netlify.toml`, `.netlify/state.json` | `siteId` | API expone `repo_url` → automática |
| Cloudflare | `wrangler.toml`, `wrangler.jsonc` | project/app name, `account_id` | API expone `source.config.repo_name` → automática |
| Supabase | `supabase/config.toml` | `project_id` | No expone repo → match por nombre + confirmación |
| Fly.io | `fly.toml` | `app` | No expone repo → match por nombre + confirmación |

Si no hay archivo de config, el proyecto no se asocia a proveedor; el usuario
puede vincularlo manualmente desde el tab Deploys.

### 10.3 APIs y credenciales

| Proveedor | Base | Auth | Endpoint de estado |
|---|---|---|---|
| Vercel | `api.vercel.com` | Bearer token | `GET /v6/deployments?projectId=…&limit=1` |
| Netlify | `api.netlify.com/api/v1` | Bearer PAT | `GET /sites/{site_id}/deploys?per_page=1` |
| Cloudflare | `api.cloudflare.com/client/v4` | Bearer API token | `GET /accounts/{id}/pages/projects/{name}/deployments?per_page=1` |
| Supabase | `api.supabase.com/v1` | Bearer PAT (`sbp_…`) | `GET /projects` + `status` por id |
| Fly.io | `api.fly.io/graphql` | Bearer token | query `app(name){ releases{…} }` |

Notas:

- **Supabase** no tiene "deploy" por commit: el snapshot usa el estado del
  proyecto (`ACTIVE_HEALTHY`, etc.) y `created_at` del último cambio; la UI lo
  rotula como "estado del proyecto".
- **Fly.io** no publica una fecha de deploy por commit de forma directa: se usa
  la release más reciente y su `createdAt`.
- Todos los clientes usan `reqwest` con `rustls`, timeout 15 s, reintentos
  idempotentes y `User-Agent: MlaGIT/0.1`.

## 11. UI / UX

Layout de dos columnas + barra de estado:

- **Rail izquierdo**: proyectos con nombre, branch y semáforo (limpio/sucio,
  ahead/behind, deploy ok/fallando). Buscador y botón "+".
- **Panel principal**: tabs `Resumen · Cambios · Historial · Branches · PRs ·
  Actions · Releases · Deploys`.
- **Barra de estado**: repo actual, sync, rate limit de GitHub, jobs en curso.
- **Ajustes**: cuentas y tokens, allowlist, polling, notificaciones, logs.

Pantallas por tab:

- **Resumen**: branch, ahead/behind, últimos 5 commits, última PR, último deploy.
- **Cambios**: árbol de archivos, diff unificado con selección de hunks,
  editor de mensaje, commit y push.
- **Historial**: lista virtualizada + detalle de commit con diffs.
- **Branches**: lista, crear, checkout, merge; conflictos inline.
- **PRs**: abiertas/cerradas, checks, botón crear.
- **Actions**: runs con estado y enlace.
- **Releases**: tags y releases, crear release.
- **Deploys**: tarjeta por proveedor con estado, commit, hora y enlace.

Accesibilidad y teclado: navegación completa por teclado, foco visible,
contraste AA, Ctrl+K, Ctrl+Enter para commit. Textos en español, centralizados
en un módulo `strings.ts` para poder i18n después.

## 12. Seguridad

- Tokens en keychain (`keyring` v3, servicio `MlaGIT`). La DB solo guarda
  `token_ref`.
- Tokens nunca en logs, ni en mensajes de error, ni en el frontend. Redacción
  central en el logger.
- `path` de proyecto canonicalizado; todo acceso de archivos debe quedar dentro
  de la raíz registrada (sin `..`).
- CSP estricta: `default-src 'self'`; sin contenido remoto en el webview.
- Updater de Tauri con firma obligatoria; sin auto-update silencioso.
- El PAT de GitHub se usa también para git HTTPS; no se escribe en
  `~/.git-credentials` ni en la config global de Git.

## 13. Rendimiento y offline

- Dashboard: 1 request GraphQL para ≤50 repos; pintado < 300 ms con caché.
- Status de Git: debounce 400 ms, cálculo en `spawn_blocking`, sin bloquear UI.
- SQLite WAL; escrituras en transacción; índices en `projects(path)` y
  `provider_links(project_id)`.
- Polling: dashboard 60 s en foco / 5 min en segundo plano; deploys 3 min en
  foco / 15 min atrás; todo cancelable y con jitter.
- Offline: lecturas desde `http_cache` y `deploy_status`; mutaciones
  deshabilitadas con banner "sin conexión". No hay cola de escrituras en v1.

## 14. Errores y observabilidad

```rust
pub struct AppError {
    pub code: ErrorCode,   // enum estable
    pub message: String,   // apto para UI
    pub retryable: bool,
    pub details: Option<String>, // redactado
}
```

Códigos: `GIT_DETACHED`, `GIT_CONFLICT`, `GIT_AUTH`, `GIT_DIRTY_WORKTREE`,
`GIT_NOT_REPO`, `AUTH_MISSING`, `AUTH_INVALID`, `RATE_LIMITED`, `NETWORK`,
`NOT_FOUND`, `PROVIDER_UNSUPPORTED`, `PROVIDER_RESOLVE_FAILED`, `IO`,
`CONFIG`.

- Cada job reporta fallo por evento y se registra en `activity_log`.
- Logs rotativos en `app_log_dir` con nivel configurable; sin secretos.
- Un fallo de proveedor afecta solo a su tarjeta.

## 15. Pruebas

- **Rust unit**: git sobre repos temporales (`tempfile`): status, stage por
  hunk, commit, merge, conflicto resuelto ours/theirs, pull ff/divergente.
- **Proveedores**: `wiremock` con fixtures reales anonimizadas por endpoint;
  detección con repos fixture.
- **Caché/rate limit**: tests de 304, backoff y pausa por presupuesto.
- **DB**: migraciones desde cero y desde v1 simulada; constraints.
- **Frontend**: Vitest + Testing Library para selección de hunks, formulario de
  commit, tarjetas de deploy y estados vacíos/error.
- **E2E**: Playwright contra el build de Tauri con `tauri-driver` (Windows),
  flujo: añadir proyecto fixture → commit → ver dashboard.
- **Manual por fase**: checklist en el plan.

## 16. Fases y criterios de aceptación

### Fase 0 — Base

Shell Tauri 2, tema, SQLite + migraciones, keychain, alta de proyecto local y
clonado, allowlist, escaneo y detección (sin estado remoto).

*Aceptación*: añado una carpeta, se detecta el remoto y el proveedor, persiste
tras reiniciar, y el token de GitHub aparece en el Administrador de credenciales
pero no en la DB.

### Fase 1 — Git

Status, diff, staging por hunk, commit, fetch/pull/push, historial, branches.

*Aceptación*: ciclo completo contra un repo real; pull divergente genera merge o
conflicto sin perder trabajo; diff de 10k líneas no congela la UI.

### Fase 2 — GitHub

Dashboard GraphQL, PRs, checks, Actions, releases, rate limit.

*Aceptación*: dashboard con 20 repos en una sola llamada; crear PR real; ver
checks; el límite de API se muestra y el polling se pausa al 10%.

### Fase 3 — Proveedores I

Framework de plugins + Vercel, Netlify, Cloudflare con auto-vinculación.

*Aceptación*: cada tarjeta muestra el último deploy con SHA y URL; token
inválido produce error claro y aislado.

### Fase 4 — Proveedores II y pulido

Supabase y Fly.io; resolución manual de conflictos; notificación de deploys
fallidos. (Firebase descartado.)

*Aceptación*: los cinco proveedores muestran estado; notificación de deploy
fallido sin duplicados; conflicto resuelto manualmente permite commit de merge.

## 17. Riesgos

| Riesgo | Mitigación |
|---|---|
| Supabase/Fly no exponen repo → match frágil | Confirmación manual persistida; nunca re-vincular en silencio |
| Rate limit de GitHub con muchos repos | GraphQL batcheado, ETag y pausa por presupuesto |
| Watcher en Windows con bloqueos de archivo | Debounce, reintentos de lectura y tolerancia a `os error 32` |
| libgit2 y credenciales HTTPS | Test de push real en fase 1; fallback `x-access-token` |
| Alcance grande | Fases con app usable en cada una; sin features a medias |

## 18. Decisiones fijadas
- Nombre: **MlaGIT**. UI en español desde el inicio.
- React 19 + TS + Vite + Tailwind 4 + shadcn/ui + TanStack Query + Zustand.
- Tauri 2, Rust edition 2024, `git2`, `reqwest` (rustls), `rusqlite`,
  `keyring`, `notify`, `tokio`, `tauri-specta`.
- HTTPS únicamente en v1; una sola ventana con command palette.
- Polling: 60 s dashboard en foco, 3 min deploys en foco.
- Publicar (2026-12-06): en la página principal del proyecto. Los proyectos web
  solo muestran despliegue (sin compilar); las apps de escritorio compilan con la
  versión y publican un release en GitHub. Detección de frameworks: Tauri,
  Electron, Capacitor, Expo, React Native, Flutter y los principales frameworks
  web; navegación en cuatro secciones (Resumen, Código, GitHub, Deploys). La
  publicación muestra la última versión subida y sugiere parche/menor/mayor
  respetando el prefijo del tag. Logos oficiales (Simple Icons) y secciones
  planas para reducir recuadros. Feedback: barra de progreso global, estados de
  carga por sección y notificaciones de error deduplicadas. Builds Tauri con
  updater: si hay clave privada se firma; si no, se compila sin artefactos de
  updater. "Publicar en GitHub" sube los archivos del último build con el
  nombre `Proyecto-<versión>.<ext>`: MSI/EXE, `.sig` y `latest.json` en Tauri,
  y `.apk` en proyectos móviles (Capacitor, React Native, Expo, Flutter). Cada
  compilación se archiva en `MlaGIT/<versión>/` (archivos, log y manifiesto)
  y esa carpeta se excluye de git. Antes de compilar, la versión escrita en la
  UI se guarda en `package.json`, `tauri.conf.json`, `Cargo.toml`,
  `android/app/build.gradle` o `pubspec.yaml`, para que los binarios salgan con
  esa versión. La UI muestra la última versión publicada y la última compilada.
- Sin backend, sin telemetría, sin cuentas propias.
