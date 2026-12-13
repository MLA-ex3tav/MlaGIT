# Plan: entornos ligeros tipo Docker para MlaGIT

Fecha: 2026-12-13
Estado: propuesta para decidir alcance

## Decisiones tomadas (2026-12-13)

- **Runtime del MVP:** el del sistema, verificado, con runner que fija `PATH`,
  variables, logs, puerto y árbol de procesos. Sin descargas en esta etapa.
- **Plataforma:** solo Windows (Job Objects). El diseño no bloquea macOS/Linux.
- **Alcance inicial:** ejecutar y testear. Sin caché de dependencias, sin
  export/import y sin multi-servicio; eso queda para fases posteriores.

Con esto, la primera entrega es **Fase 0 + Fase 1**.


## Objetivo

Que cada proyecto de MlaGIT se ejecute en un **entorno reproducible y aislado
lo justo**, sin la peso de Docker: sin daemon, sin VM, sin permisos de
administrador y sin imágenes de gigabytes.

La idea no es competir con Docker, sino resolver lo que hoy duele al probar
proyectos:

- "en mi máquina funciona" por versiones distintas de Node/Java/Flutter;
- procesos de desarrollo que quedan vivos y bloquean puertos;
- builds que dependen de lo que haya instalado globalmente;
- no saber qué comando, versión o variables usa cada proyecto.

## Modelo mental (Docker → MlaGIT)

| Docker | MlaGIT |
|---|---|
| Imagen | **Entorno**: runtime fijado + manifiesto + dependencias |
| Contenedor | **Sesión**: proceso `dev`/`build`/`test` corriendo |
| Volumen | Carpeta del proyecto (siempre montada) |
| `docker build` | `env_prepare` (instala runtime y dependencias) |
| `docker run` | `env_run` (ejecuta un comando del manifiesto) |
| `docker ps` / `stop` | Panel **Entorno** + **Detener** |
| Registry | Exportar/importar `.mlagitbox` (fase opcional) |
| Compose | Varios servicios del mismo proyecto (fase opcional) |

## Principios

1. **Sin daemon ni admin.** Todo corre como el usuario.
2. **Reutilizar el SO.** Aislamos variables, `PATH`, puerto y árbol de
   procesos; no hacemos namespaces.
3. **Bajo demanda.** Los runtimes se descargan la primera vez y se comparten
   entre proyectos.
4. **Un manifiesto, no un Dockerfile.** JSON corto, editable y opcional:
   si no existe, se deduce de `package.json`.
5. **Nada se publica sin pasar por el entorno.** Compilar, testear y publicar
   usan el mismo runtime y las mismas variables.
6. **Aislamiento fuerte opcional.** Si algún día hace falta, se añade un
   backend WSL/Podman con el mismo manifiesto, sin rehacer la UI.

## Qué NO incluye el MVP

- Aislamiento real de sistema de archivos o red.
- Compatibilidad con imágenes Docker.
- Orquestación de varios contenedores.
- macOS/Linux (primero Windows; el diseño queda portable).

## Manifiesto

Archivo opcional `mlagit.env.json` en la raíz del proyecto:

```json
{
  "runtime": "node",
  "version": "22.12.0",
  "packageManager": "pnpm@10.4.1",
  "install": "pnpm install --frozen-lockfile",
  "commands": {
    "dev": "pnpm dev",
    "build": "pnpm build",
    "test": "pnpm test"
  },
  "env": {
    "NODE_ENV": "development"
  },
  "ports": {
    "dev": "auto"
  },
  "cache": ["node_modules", ".next/cache"]
}
```

Si falta, MlaGIT lo deduce:

- `runtime`: `node` para Next/Vite/Tauri/Electron/Capacitor; `flutter` para
  Flutter; `rust` para Rust puro.
- `version`: la de `.nvmrc`, `.node-version`, `engines.node` o la LTS actual.
- `packageManager`: `pnpm-lock.yaml` → `pnpm`, `yarn.lock` → `yarn`,
  `bun.lockb` → `bun`, resto `npm`.
- `commands.dev/build/test`: los scripts existentes.

## Arquitectura

### Backend (`src-tauri/src/env/`)

- `manifest.rs`: lee/valida `mlagit.env.json` y deduce valores.
- `runtime.rs`: resuelve el runtime activo.
  - MVP: usa el del sistema y solo **verifica** versión.
  - Fase 2: descarga Node oficial a
    `%LOCALAPPDATA%\MlaGIT\runtimes\node\<versión>\`, verifica SHA-256 y lo
    extrae.
- `runner.rs`: lanza comandos con:
  - `PATH` con el runtime pinneado delante;
  - variables del manifiesto + `PORT` asignado;
  - `cwd` del proyecto;
  - Job Object de Windows (matar el árbol, límite opcional de memoria);
  - salida a `MlaGIT/logs/<acción>.log`.
- `cache.rs`: caché de dependencias y estado.
  - Clave: `hash(lockfile + runtime + os)`.
  - Store compartido del gestor (`pnpm store`, `npm cache`, `yarn cache`).
  - Tamaño, fecha y limpieza por proyecto.
- `ports.rs`: elige un puerto libre, lo guarda en la sesión y lo inyecta como
  `PORT` (y `--port` cuando el framework lo admite). El visor web usa ese
  puerto.

### Estado

- En memoria: sesiones activas (proceso, runtime, puerto, log).
- En SQLite: entorno por proyecto (`runtime`, `version`, `prepared_at`,
  `last_command`, `cache_bytes`).
- En disco: runtimes, logs y caché global.

### Comandos Tauri

- `env_info(project_id)`: manifiesto detectado, runtime disponible, versiones.
- `env_prepare(project_id)`: asegura runtime + dependencias.
- `env_run(project_id, action)`: ejecuta `dev|build|test` del manifiesto.
- `env_stop(project_id)`: cierra la sesión y su árbol.
- `env_clean(project_id)`: limpia caché del proyecto.
- `env_export/import` (fase opcional): `.mlagitbox` (tar + zstd).

### UI

- Tarjeta **Entorno** en Resumen:
  - badge `Node 22.12 · pnpm 10`;
  - estado: listo / falta preparar / actualización disponible;
  - botones **Preparar**, **Limpiar caché**, tamaño en disco;
  - **Testear** y **Ver web** usan la sesión del entorno.
- En **Compilar y publicar**, la compilación corre dentro del entorno y el
  `build.log` indica runtime y versión usados.
- Si el runtime no está listo: aviso con acción **Preparar** en vez de fallar
  a mitad del build.

## Fases

### Fase 0 — Manifiesto y detección (0,5–1 día)

**Tareas**

1. Crear `src-tauri/src/env/manifest.rs`:
   - leer `mlagit.env.json` si existe;
   - validar `runtime`, `version`, `packageManager`, `commands`, `env`,
     `ports`;
   - deducir valores cuando falten:
     - runtime: `node` si hay `package.json`, `flutter` si `pubspec.yaml`,
       `rust` si `Cargo.toml`;
     - versión: `.nvmrc`, `.node-version`, `engines.node`, si no `None`;
     - gestor: `pnpm-lock.yaml` → `pnpm`, `yarn.lock` → `yarn`,
       `bun.lockb` → `bun`, si no `npm`;
     - comandos: `scripts.dev`, `scripts.build`, `scripts.test`;
     - puerto: script (`--port`, `PORT=`) o framework (3000/4321/5173/8000).
2. Crear `EnvironmentInfo` en `domain/publish.rs` y añadirlo a `BuildInfo`:
   `runtime`, `version`, `packageManager`, `commands`, `port`, `manifestPath`,
   `source` (`manifest` | `detected`).
3. Exponerlo en `publish_info` (ya devuelve `BuildInfo`).
4. Tests de parsing, deducción y manifiesto inválido.

**Aceptación:** un proyecto sin manifiesto muestra runtime/gestor/comandos
detectados; uno con `mlagit.env.json` respeta sus valores; un manifiesto
inválido da un error claro y no rompe el panel.

### Fase 1 — Runner con runtime del sistema (1–2 días)

**Tareas**

1. Crear `src-tauri/src/env/runner.rs` con una sesión por proyecto:
   - `action` (`dev`|`build`|`test`), comando resuelto, `pid`, `logPath`,
     `port`, `startedAt`;
   - `PATH` con el runtime del sistema delante (Node/Flutter/Rust);
   - variables del manifiesto + `PORT` si hay puerto;
   - `cwd` del proyecto;
   - Job Object (`CREATE_NO_WINDOW`, kill-tree) y límite opcional;
   - salida a `MlaGIT/logs/<acción>.log` con cabecera de runtime y comando.
2. Comandos Tauri:
   - `env_status(project_id)`;
   - `env_run(project_id, action)`;
   - `env_stop(project_id)`;
   - `env_log(project_id, action)` (texto para la UI).
3. Reutilizar el registro actual de **Testear** (`publish_dev_*`) sobre el
   runner: `Testear` = `env_run(dev)`, `Detener` = `env_stop`.
4. `publish_build` ejecuta el build con las variables del entorno y escribe en
   el log la versión de runtime usada; el pipeline de firma/archivo no cambia.
5. UI:
   - badge en Resumen: `Node 22.12 · pnpm` (o `Flutter`/`Rust`);
   - **Entorno** (Disclosure): runtime, versión, gestor, comandos detectados,
     ruta del manifiesto, abrir log;
   - aviso si el runtime no coincide con el manifiesto (sin bloquear en MVP).
6. Tests:
   - resolución de comando y variables;
   - puerto libre vs ocupado;
   - sesión duplicada devuelve la existente;
   - stop mata el árbol (integración manual en Windows);
   - UI: badge y comandos visibles; Testear/Detener sigue pasando.

**Aceptación:** dos proyectos no comparten sesión; **Detener** no deja hijos;
`MlaGIT/logs/dev.log` identifica runtime, versión y comando; `Compilar` usa las
mismas variables que `Testear`; todo sigue pasando tests y build.

### Fase 2 — Node portátil pinneado (después, 2–3 días)

- Descarga oficial + SHA-256 + extracción a `%LOCALAPPDATA%`.
- Resolución de versión (`.nvmrc`, `engines`, LTS) y selector manual.
- Verificación de que `node -v` coincide; fallback al sistema con aviso.
- Proxies/corporativo: respetar `HTTPS_PROXY` y permitir URL espejo.

**Aceptación:** con Node 20 instalado en el sistema y el proyecto en 22, el
build usa 22 sin tocar el Node global.

### Fase 3 — Dependencias y caché (2–3 días)

- `env_prepare`: instala con el gestor y lockfile detectados.
- Caché por hash de lockfile; store compartido.
- Estado y limpieza; no duplicar `node_modules` entre versiones idénticas.
- Aviso si el lockfile cambió desde la última preparación.

**Aceptación:** preparar de cero, borrar caché y volver a preparar produce el
mismo resultado; se ve el espacio usado y se puede liberar.

### Fase 4 — Integración y robustez (1–2 días)

- `Compilar/Publicar` exige entorno preparado (o lo prepara).
- Visor web con puerto de la sesión.
- Límites opcionales (memoria/CPU) y modo offline.
- Manejo de antivirus/path largo en Windows.

**Aceptación:** publicar una versión usa el runtime del entorno; sin red, los
proyectos ya preparados siguen compilando.

### Fase 5 — Opcional (3–5 días)

- Exportar/importar `.mlagitbox`.
- Multi-servicio (web + API) con puertos y dependencias.
- Backend Podman/WSL para quien necesite aislamiento real.

## Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Módulos nativos (`better-sqlite3`, Electron) atados a ABI de Node | Pinnear la misma versión con la que se instaló; reconstruir en `prepare` |
| Descargas corporativas bloqueadas | URL espejo + proxy + fallback al runtime del sistema |
| Antivirus ralentiza extracción | Extraer en carpeta excluida y cachear; una sola vez |
| Tamaño de runtimes (Node ~30 MB comprimido) | Bajo demanda y compartido entre proyectos |
| Rust/Flutter son toolchains grandes | MVP solo Node; Rust/Flutter usan el del sistema con verificación |
| Falsa sensación de aislamiento | La UI dice "entorno reproducible", no "contenedor seguro" |

## Alternativas descartadas para el MVP

| Opción | Por qué no |
|---|---|
| Docker Desktop | Pesado, daemon, licencia, admin |
| Podman/WSL | GBs y WSL; buen backend opcional, no base |
| Windows Sandbox | Solo Pro/Enterprise y efímero |
| VMs por proyecto | Lento y caro |
| Solo variables de entorno | No resuelve versiones ni dependencias |

## Recomendación

Empezar por **Fase 0 + Fase 1** (2–3 días): manifiesto, entorno detectado,
runner único con logs/puertos y **Testear/Ver web/Compilar** usándolo. Eso ya
aporta el 80% de la sensación "tipo Docker" sin descargar nada.

Después, **Fase 2** (Node portátil) para la reproducibilidad real, y **Fase 3**
para caché. El aislamiento fuerte queda como backend opcional.

## Decisiones resueltas

1. **Runtime:** el del sistema, verificado. Node portátil llega en Fase 2.
2. **Plataforma:** solo Windows en la primera versión.
3. **Estado:** sesiones en memoria; logs en `<proyecto>/MlaGIT/logs/`; runtimes
   portátiles (cuando existan) globales en `%LOCALAPPDATA%\MlaGIT\runtimes\`.

## Siguiente paso

Implementar Fase 0 + Fase 1 en este orden:

1. `env/manifest.rs` + `EnvironmentInfo` + tests.
2. `env/runner.rs` + comandos `env_run/env_stop/env_status`.
3. Migrar **Testear** al runner y aplicar el entorno a **Compilar**.
4. Badge/Disclosure **Entorno** en Resumen.
5. Tests y build; luego commit.

