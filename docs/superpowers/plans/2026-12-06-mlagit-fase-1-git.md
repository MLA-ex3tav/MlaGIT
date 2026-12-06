# MlaGIT — Fase 1 (Git) · Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Operar el ciclo Git diario sobre los proyectos registrados: ver cambios, stagear por archivo y por hunk, commitear, sincronizar con el remoto, revisar historial, gestionar branches y resolver conflictos básicos.

**Architecture:** Un `GitService` resuelve la ruta del proyecto y el PAT; cada operación abre un `git2::Repository` en `spawn_blocking` y devuelve DTOs tipados. La UI consume comandos y refresca con TanStack Query. Sin watcher en esta fase: status con polling de 3 s en foco y botón de refresco.

**Tech Stack:** git2/libgit2 · Rust 2024 · Tauri 2 · React 19 · TanStack Query · Vitest.

**Spec:** `docs/superpowers/specs/2026-12-05-mlagit-design.md` §4.2, §8, §16-Fase 1.

**Estado:** implementada (2026-12-06). Verificación: 100 tests Rust, 13 tests UI,
build de producción y smoke test real por WebView2 DevTools (Cambios, Historial
y Branches con un repositorio existente). Checklist: `docs/checklists/fase-1.md`.

## Global Constraints

- Nunca perder trabajo: `pull`, `checkout` y `merge` se bloquean con `GIT_DIRTY_WORKTREE` si hay cambios staged/unstaged.
- HTTPS únicamente; el PAT se lee del keychain en el momento de la operación.
- Diff truncado a 5000 líneas por archivo (`truncated = true`).
- Errores con `AppError`; un fallo de red es `retryable`.
- `git2` es bloqueante: todo corre en `spawn_blocking`.
- Stage por hunk usa `Repository::apply(ApplyLocation::Index)` con `hunk_callback`.
- UI en español; textos en `strings.ts`.

## Review Focus

1. **Stage parcial**: seleccionar hunks no contiguos debe aplicar solo esos y dejar el resto en el worktree. *Test en Task 3.*
2. **Pull/merge con worktree sucio**: debe abortar sin tocar archivos. *Tests en Task 4/5.*
3. **Remoto sin upstream / branch nueva**: push debe publicar y dejar upstream configurado. *Test en Task 4 (con remoto local).*
4. **Conflictos**: merge debe reportarlos y permitir ours/theirs sin corromper el index. *Test en Task 5.*
5. **Repo sin commits (unborn HEAD)**: status, log y commit inicial no deben panickear. *Tests en Task 1/3.*

---

## File Structure

```
src-tauri/src/
├─ domain/git.rs                # DTOs de Git
├─ git/
│  ├─ service.rs                # project lookup + PAT + open repo
│  ├─ status.rs                 # worktree status
│  ├─ diff.rs                   # diffs worktree/staged/commit
│  ├─ stage.rs                  # stage/unstage, hunks
│  ├─ commit.rs                 # commit / amend
│  ├─ history.rs                # log paginado
│  ├─ branches.rs               # list/create/checkout/delete/merge
│  ├─ conflicts.rs              # listar y resolver ours/theirs
│  └─ sync.rs                   # fetch/pull/push
├─ commands/git.rs              # comandos Tauri
└─ lib.rs                       # registro de comandos
src/features/git/
├─ hooks.ts · ChangesTab · DiffView · HistoryTab · BranchesTab
└─ ProjectWorkspace.tsx         # tabs Resumen/Cambios/Historial/Branches
```

---

### Task 1: Dominio y servicio

**Files:** `domain/git.rs`, `domain/mod.rs`, `git/service.rs`, `git/mod.rs`, `commands/mod.rs`, `lib.rs`

**Interfaces:**
- `GitService::new(ProjectRepo, Arc<dyn SecretStore>)`
- `GitService::with_repo<T>(project_id, f: FnOnce(&Repository, Option<String>) -> AppResult<T>)`
- DTOs de la spec §7 (`WorktreeStatus`, `FileDiff`, `CommitSummary`, `BranchInfo`, `MergeResult`, `CommitResult`, `ConflictFile`).

- [ ] DTOs con `specta::Type`, camelCase y sin enteros de 64 bits.
- [ ] `map_git_error` clasifica auth/network/conflict.
- [ ] Test: repositorio temporal abre y `with_repo` recibe el PAT del `MemoryStore`.

### Task 2: Status y diffs

- [ ] `status()` con branch/upstream/ahead/behind, staged/unstaged/untracked/conflicted.
- [ ] Repo unborn: branch desde `HEAD` simbólico, sin panic.
- [ ] `worktree_diff`, `staged_diff`, `commit_diff` con hunks, líneas y truncado.
- [ ] Tests: status con archivo staged+modificado; diff de commit tras dos commits.

### Task 3: Stage y commit

- [ ] `stage_paths` (add o remove según exista el archivo), `unstage_paths` (reset_default).
- [ ] `stage_hunks(path, ids)` con hunk callback.
- [ ] `commit(message, amend)` con tree del index y firma del repo.
- [ ] Tests: stage por archivo, stage de un solo hunk de dos, commit inicial, amend.

### Task 4: Sync

- [ ] `fetch`, `push` (con `push_update_reference`), upstream automático.
- [ ] `pull`: bloquea worktree sucio, ff y merge normal.
- [ ] Tests con remoto `file://` bare: push y pull ff.

### Task 5: Branches y conflictos

- [ ] list/create/checkout/delete/merge.
- [ ] Conflicto de merge: devuelve rutas, no commitea.
- [ ] `resolve_conflict(path, ours|theirs)` reescribe el archivo y limpia el index.
- [ ] Tests: checkout con cambios que colisionan, merge conflicto + resolución ours.

### Task 6: Comandos y bindings

- [ ] `commands/git.rs` con `git_status`, `git_diff`, `git_commit_diff`, `git_stage`, `git_unstage`, `git_stage_hunks`, `git_commit`, `git_fetch`, `git_pull`, `git_push`, `git_log`, `git_branches`, `git_create_branch`, `git_checkout`, `git_delete_branch`, `git_merge`, `git_conflicts`, `git_resolve_conflict`.
- [ ] Registro en `specta_builder`; `cargo test` exporta bindings.

### Task 7: UI

- [ ] `ProjectWorkspace` con tabs Resumen/Cambios/Historial/Branches.
- [ ] Cambios: status, selector de archivo, diff con checkboxes de hunk, stage/unstage, commit/amend, fetch/pull/push, polling 3 s.
- [ ] Historial: lista + diff del commit seleccionado.
- [ ] Branches: listar, crear, checkout, merge, borrar.
- [ ] Tests Vitest: DiffView selecciona hunks; BranchesTab valida nombre vacío.

### Task 8: Verificación

- [ ] `cargo test`, `npm test`, `npm run build`.
- [ ] Smoke test con `tauri dev` + captura de ventana.
- [ ] Checklist `docs/checklists/fase-1.md`.
