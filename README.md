# MlaGIT

Gestor de escritorio, local-first, para **tus** proyectos: control de versiones
Git real sobre el disco, operaciones de GitHub y estado de despliegues.

Estado actual: **Fase 4** (completa). Registra proyectos locales y clonados,
aplica la allowlist de GitHub y detecta cinco proveedores. El ciclo Git diario
es funcional (status, diff, staging por archivo y hunk, commit/amend,
fetch/pull/push, historial, branches, merge y conflictos, incluida la edición
manual). La pestaña GitHub muestra PRs y checks, Actions, releases y rate limit.
La pestaña Deploys muestra el último despliegue real de **Vercel, Netlify,
Cloudflare, Supabase y Fly.io**, con aviso (toast + notificación) de deploys
fallidos. Firebase se descartó como proveedor.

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

## Conectar tokens

- **Detección automática**: Ajustes lee los tokens de las CLIs instaladas
  (GitHub CLI con `gh auth token`, Vercel, Netlify, Wrangler, Supabase y
  flyctl). Solo muestra `••••abcd` y un botón **Usar**; la verificación y el
  guardado ocurren en Rust y el token va al keychain.
- **Enlaces directos**: cada proveedor tiene **Obtener token** hacia su página
  oficial; GitHub incluye un enlace que crea el PAT con `repo`, `workflow` y
  `read:org`.
- También puedes pegar un token en su campo y pulsar **Enter**.

### Login con GitHub (OAuth Device Flow)

También puedes entrar con tu cuenta sin crear un PAT:

1. Crea una **OAuth App** en GitHub (`Settings → Developer settings → OAuth
   Apps → New OAuth App`). Como callback usa
   `http://127.0.0.1:42813/auth/callback` (el Device Flow no lo usa, pero GitHub
   lo exige).
2. En la OAuth App activa **Enable Device Flow**.
3. Copia el **Client ID** (es público; no uses el Client Secret) y pégalo en
   **Ajustes → GitHub → Client ID de la OAuth App**.
4. Pulsa **Entrar con GitHub**, abre `github.com/login/device` e introduce el
   código que muestra MlaGIT.

El token OAuth se guarda en el keychain igual que un PAT, con permisos `repo`,
`workflow` y `read:org`, y puedes revocarlo desde GitHub. Si ya tienes GitHub
CLI logueado, **Usar token de GitHub CLI** sigue siendo la vía más rápida.

## Publicar

En la página principal (**Resumen**) de cada proyecto:

- **Proyectos web** (Next.js, Nuxt, Astro, SvelteKit, Remix, Gatsby, Vite o
  proveedor Vercel/Netlify/Cloudflare): solo aparece **Ver web**; no se ofrece
  compilar porque el proveedor construye en la nube ni **Testear** porque el
  visor ya arranca el servidor de desarrollo.
  **Ver web** arranca el servidor de desarrollo si hace falta, espera a que
  responda y muestra el sitio **embebido en la propia ventana de MlaGIT**
  (no en otra app ni en un iframe: Next.js y otros frameworks envían
  `X-Frame-Options: DENY`). El visor entra en modo enfoque: la barra lateral
  se reduce a un raíl de iconos y el sitio ocupa casi toda la ventana, con
  toolbar delgada para alternar **Escritorio** (ancho completo; el proyecto
  queda oculto) y **Móvil** (panel de 610 px a la derecha, proyecto visible a
  la izquierda, cursor táctil circular estilo DevTools y desplazamiento arrastrando),
  recargar, **capturar el visor** a un PNG en `MlaGIT/captures` y copiarlo al
  portapapeles, ver los **errores de JavaScript y de red** detectados y cerrar el visor (puerto
  detectado del script o del framework: 3000 Next/Nuxt/Remix, 4321 Astro,
  5173 Vite/SvelteKit, 8000 Gatsby). Vercel relanza el último deployment con
  el último commit, Netlify lanza un build y Cloudflare abre su panel para el
  despliegue manual. El panel incluye además los **tres últimos despliegues**
  (estado, commit y acceso directo), **Comprobaciones** antes de desplegar (build,
  tipos y lint, más aviso de cambios sin commit) y una auditoría de
  **Variables de entorno** que enmascara los valores y detecta claves que
  faltan respecto a `.env.example`. La comparación con producción contrasta
  los nombres de `.env` y `.env.local` con el proveedor vinculado
  (Vercel, Netlify o Cloudflare Pages).
- **Apps de escritorio y móviles** (Tauri, Electron, Capacitor, Expo, React
  Native, Flutter): versión editable y tres botones: **Compilar vX**,
  **Compilar y publicar vX** y, cuando la última compilada es más nueva que
  la publicada, **Publicar en GitHub vX**. Solo Tauri y Electron muestran
  **Testear**, porque son los únicos que se pueden abrir en el escritorio;
  los proyectos móviles necesitan un dispositivo o emulador. El botón combinado (Electron usa
  `make`/`dist`; Tauri `tauri build`; Capacitor/RN ejecutan
  Gradle `assembleDebug`/`assembleRelease`; Flutter `flutter build apk`)
  compila y, si el build termina bien, prepara la publicación en GitHub: crea
  el tag y la release en la branch actual (si esa branch no existe en GitHub,
  como en un proyecto sin remoto, usa la branch por defecto del repositorio) y
  **sube los archivos del build**: en Tauri y móvil con el nombre del
  proyecto (`MiApp-1.0.3.exe`, `MiApp-1.0.3.msi`, `MiApp-1.0.3.sig`,
  `latest.json`, `MiApp-1.0.3.apk`); en Electron se conservan los nombres de
  electron-builder (`MLA-POS-Setup-1.4.6.exe`, su `.blockmap` y `latest.yml`).
  Sin repositorio de GitHub vinculado solo aparecen **Compilar** (el
  combinado y el de publicar necesitan GitHub).

**Testear** abre la app sin empaquetar: ejecuta el comando de desarrollo
detectado (`npm run tauri dev`, `npm run dev`/`electron` en Electron,
`flutter run`, `npx cap run android`, `npm run dev` en web…) en segundo plano,
sin generar instalador, y muestra **Detener** mientras siga abierta. La salida
del comando se guarda en `MlaGIT/logs/dev.log` (enlace **Ver log**) para
diagnosticar errores de arranque.

**Móvil por Wi-Fi** (proyectos web y móviles): abre una conexión con el móvil
Android mediante **depuración inalámbrica** (`adb`), sin cable, descarga ni
empaquetado. Permite emparejar con el código de 6 dígitos (detecta el servicio
de emparejamiento por mDNS), conectar por `IP:puerto`, listar dispositivos y
desconectarlos. Con un móvil conectado:

- **Proyectos web**: arranca el servidor de desarrollo, redirige el puerto con
  `adb reverse` y abre la web en el navegador del móvil (`http://localhost:<puerto>`).
- **Capacitor**: arranca el servidor de desarrollo y ejecuta `npx cap run android
  --live-reload` sobre el móvil conectado; la app carga el servidor en modo dev
  con recarga en vivo. Al detener se restaura `capacitor.config.json` y se
  elimina la redirección.
- **Flutter**: ejecuta `flutter run -d <móvil>` en modo depuración.
- La salida se guarda en `MlaGIT/logs/wireless.log`.

Requiere `adb` (Android Platform Tools) en el `PATH`, `ANDROID_HOME`,
`LOCALAPPDATA\Android\Sdk` o `ADB_PATH`. En el móvil: Ajustes → Opciones de
desarrollador → Depuración inalámbrica → Emparejar dispositivo.

**Todo automático, sin configurar nada:** al abrir un proyecto MlaGIT genera
solo su `mlagit.env.json` (`runtime`, `version`, `packageManager`, puerto
`auto` cuando aplica) desde lo detectado, sin sobrescribir uno existente.
Antes de Testear/Test/Compilar instala las dependencias que falten o estén
desactualizadas (`npm ci`/`pnpm install --frozen-lockfile`/`flutter pub get`
según lockfile, con reintento sin modo estricto) y deja rastro en
`MlaGIT/logs/install.log`. El bloque **Entorno** muestra el badge
(`Node 22.12.0 · pnpm`), avisos de versión y el botón **Ejecutar test**. Un
manifiesto manual sigue siendo posible (`runtime`, `version`, `commands`,
`env`, `ports.dev`), pero no hace falta crearlo.

En **Compilaciones guardadas** aparece el historial de carpetas archivadas
`MlaGIT/<versión>/` (versión, fecha y artefactos), cada una con **Abrir
carpeta** y **Publicar**: publica esa compilación antigua tal cual está
guardada, sin recompilarla y sin crear un commit nuevo (la release de esa
versión se reutiliza y solo se suben los artefactos que falten).

Antes de compilar, MlaGIT pide confirmar la versión que se escribirá en el
proyecto y, tras un build correcto, muestra la lista de archivos que subirá a la
release (incluido `latest.json`/`latest.yml` cuando corresponda) antes de
publicar; si el build falla, no se publica nada. Al publicar crea un
commit automático con los cambios pendientes, con el mensaje
`chore(release): vX`.

### Artefactos del release

La **última publicada** se consulta en GitHub para los proyectos vinculados.
Si la carpeta no tiene remoto `origin`, MlaGIT deduce `owner/repo` desde
`build.publish` o `repository` en `package.json`, o desde `repository` en
`Cargo.toml`, y guarda el vínculo para las próximas consultas.

Cada build se archiva y se sube con el nombre que espera su updater. Tauri y
móvil usan el nombre del proyecto; Electron conserva los nombres originales:

| Proyecto | Archivos |
|---|---|
| Tauri | `MiApp-1.0.3.exe` (NSIS), `MiApp-1.0.3.msi`, `MiApp-1.0.3.sig` (actualizador) y `latest.json` |
| Capacitor / React Native / Expo | `MiApp-1.0.3.apk` |
| Flutter (con `android/`) | `MiApp-1.0.3.apk` |
| Electron | `MLA-POS-Setup-1.0.3.exe`, `MLA-POS-Setup-1.0.3.exe.blockmap` y `latest.yml` de electron-builder |

En Electron no se renombran los artefactos: `latest.yml` contiene el nombre, el
tamaño y el hash del instalador, y el updater descarga ese nombre exacto. MlaGIT
filtra por la versión actual y descarta `win-unpacked`, `elevate.exe` y los
uninstallers para no subir ejecutables auxiliares.

`latest.json` solo se genera si el build de Tauri está firmado; contiene la
firma y la URL de descarga que usa el actualizador. Si el proyecto Android tiene
`signingConfigs`, se compila `assembleRelease`; si no, `assembleDebug` (APK
instalable). Los APK se buscan en
`android/app/build/outputs/apk/{release,debug}` y
`build/app/outputs/flutter-apk`.

**Compilar vX actualiza la versión del proyecto** antes de ejecutar el build:
`package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`,
`android/app/build.gradle` (`versionName`/`versionCode`), `pubspec.yaml` y
`src/lib/app-info.ts` (el `APP_INFO.version` que muestran las apps móviles
generadas por MLAHUB) según el framework. Así los instaladores, el APK y la
versión que muestra la app salen con `X`. Ese cambio queda en
el working tree: haz **commit y push antes de publicar** para que el tag apunte a
la versión correcta.

### Simulación de actualización

En **Publicar → Simular actualización** (Tauri) se comprueba el actualizador
real sin instalar nada:

- descarga el `latest.json` del endpoint configurado,
- compara la versión **instalada** (registro de Windows) con la publicada,
- descarga el instalador y muestra su tamaño,
- compara la clave de la firma con la `pubkey` del proyecto,
- y **verifica criptográficamente** la firma del EXE.

El resultado muestra `latest.json`, versión instalada/disponible, instalador,
key ids y si la firma es válida. Si el `.sig` no corresponde al EXE actual o a la
`pubkey`, la simulación lo marca en rojo antes de que el usuario intente
actualizar.

La cabecera muestra el framework detectado (con su logo oficial) y accesos
directos para abrir la carpeta y el repositorio. Debajo, **Última publicada**
indica la release más reciente (GitHub o tag local) y **Última compilada** la
última carpeta `MlaGIT/<versión>/` con su fecha y acceso directo. Los botones
**Parche / Menor / Mayor** proponen la siguiente versión (1.0.3 → 1.0.4 ·
1.1.0 · 2.0.0), respetando el prefijo `v` de las releases existentes. La
navegación queda en cuatro secciones: **Resumen**, **Código** (Cambios,
Historial y Branches), **GitHub** y **Deploys**. Cada proyecto abre siempre en
Resumen.

Los logos de frameworks y proveedores son los oficiales (Simple Icons vía
`react-icons`). La interfaz es deliberadamente plana: la acción principal queda
a la vista y la información secundaria (ficha del proyecto, firma, comando de
build) vive en desplegables para no saturar la pantalla.

## Feedback

- **Barra de progreso** fina en la parte superior mientras hay consultas o
  acciones en curso. El polling de estado y de rate limit no la enciende.
- Cada sección muestra **Cargando…** y, si algo falla, el error con un botón
  **Reintentar**.
- Los errores también aparecen como **notificación** (toast), deduplicada para
  no repetirse en cada ciclo de polling.

### Firma de actualizaciones (Tauri)

Si el proyecto tiene `bundle.createUpdaterArtifacts`, la app usa la clave privada
de Tauri (`TAURI_SIGNING_PRIVATE_KEY`) si la configuras, y la guarda en el
keychain (solo se inyecta al proceso de build). Si no hay clave, compila sin
artefactos de updater: los instaladores se generan igual y se pueden subir a
GitHub. También se detecta la variable de entorno si ya está definida.

En **Publicar → Firma de actualizaciones** la app lista las claves `.key` que
encuentra en `~/.tauri` y en el proyecto, e indica si su clave pública coincide
con la `pubkey` configurada en `tauri.conf.json`. Desde ahí puedes **usar una
clave existente**, **elegir un archivo `.key`** o **generar una nueva** (esta
última actualiza la `pubkey` del proyecto). Las instalaciones antiguas deberán
instalar esa versión manualmente una vez para recibir las siguientes
actualizaciones.

> Un `client_secret_....apps.googleusercontent.com.json` es un secreto OAuth de
> Google/Firebase, **no** una clave de Tauri. La clave de firma es un archivo
> `.key` generado con `tauri signer generate`. MlaGIT rechaza el JSON con un
> mensaje explícito si intentas usarlo.

Cada compilación se archiva en **`MlaGIT/<versión>/`** dentro del proyecto:
archivos del release, `build.log` y `manifest.json`. La carpeta se añade sola a
`.git/info/exclude` para no ensuciar `git status`. En Publicar aparece
"Guardado en …" con un botón para abrirla.

## Scripts

| Script | Qué hace |
|---|---|
| `npm run dev` | Solo el frontend (Vite) en `localhost:6670`. |
| `npm run build` | Type-check + build del frontend. |
| `npm test` | Tests de UI con Vitest. |
| `npm run tauri dev` | App completa. |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Tests de Rust. |

## Arquitectura

- `src/` — React 19 + TypeScript + Tailwind 4 + shadcn/ui (estilo base-nova).
  Solo consume comandos tipados generados por `tauri-specta` en
  `src/lib/bindings.ts`; nunca ve tokens.
- `src/index.css` — sistema visual: superficies grafito/verde, acento latón,
  Newsreader para títulos, Geist para interfaz y Geist Mono para datos.
  El pie de la barra lateral alterna entre tema oscuro (por defecto) y claro.
- `src-tauri/src/commands/` — superficie IPC: proyectos, GitHub y Git.
- `src-tauri/src/domain/` — tipos y `AppError` con códigos estables.
- `src-tauri/src/db/` — SQLite (WAL), migraciones y queries.
- `src-tauri/src/git/` — motor Git: status, diff, stage por hunk, commit,
  sync, branches, historial y conflictos con libgit2.
- `src-tauri/src/github/` — cliente REST, verificación de PAT y allowlist.
- `src-tauri/src/providers/` — detección por archivo + plugins de deploy
  (Vercel, Netlify, Cloudflare, Supabase, Fly.io) con estado real.
- `src-tauri/src/projects/` — servicio que orquesta alta, allowlist y detección.
- `src/features/git/` — workspace del proyecto: Cambios, Historial y Branches.
- `src/features/github/` — pestaña GitHub: PRs, checks, Actions y releases.
- `src/features/deploys/` — pestaña Deploys y ajustes de proveedores.

## Seguridad

- Tokens solo en el keychain del SO (`MlaGIT`), nunca en SQLite, logs ni UI.
- Remotos con credenciales embebidas se limpian antes de persistirse.
- Los paths se canonicalizan antes de guardarse.
- CSP estricta y cero contenido remoto en el webview.
- La app solo acepta repos de los owners de tu cuenta u organizaciones cuando
  la allowlist está configurada.

## MCP (opencode)

`opencode.json` registra el servidor local **`mlagit`** (`mcp/mlagit-server.mjs`),
que expone los comandos de la app como herramientas MCP. Habla con MlaGIT por
CDP, así que usa el mismo backend, base de datos y keychain.

Inicia la app con el puerto de depuración:

```powershell
powershell -ExecutionPolicy Bypass -File mcp/start-mlagit.ps1
```

Herramientas: `status`, `list_projects`, `publish_info`, `last_version`,
`simulate_update`, `build`, `release`, `github_releases`, `github_rate_limit`,
`git_status`, `git_log`, `import_signing`, `clear_signing` y
`generate_signing`. En todas, `project` acepta **nombre, ruta o id**.

`build` y `release` son acciones reales; revisa antes `publish_info`,
`last_version` y `simulate_update`. OpenCode recarga la configuración en
caliente; si el servidor no aparece, usa `/reload`.

> La configuración usa rutas absolutas a `D:\Projects\MlaGIT`; ajústalas si
> mueves el repositorio.

## Solución de problemas

- **La ventana no abre y el log dice `Found another Vite dev process for this
  project at http://localhost:6670`**: quedó un Vite huérfano de una ejecución
  anterior ocupando el puerto. Libéralo y mata instancias viejas de la app:

  ```powershell
  Get-NetTCPConnection -LocalPort 6670 -State Listen | Select-Object OwningProcess
  Stop-Process -Id <PID> -Force
  Get-Process mlagit -ErrorAction SilentlyContinue | Stop-Process -Force
  ```

  Vite 8 bloquea el arranque si detecta otro servidor del mismo proyecto.
- **La ventana abre pero se ve en blanco en desarrollo**: pulsa `Ctrl+Shift+I`
  y revisa la consola de DevTools; el CSP estricto solo se aplica al build de
  producción.
- **`A public key has been found, but no private key`**: el proyecto Tauri firma
  actualizaciones (`createUpdaterArtifacts`). Pega la clave privada en
  **Publicar → Firma de actualizaciones** o define `TAURI_SIGNING_PRIVATE_KEY`
  antes de abrir MlaGIT. Si no la tienes, MlaGIT compila sin `.sig` y sube los
  instaladores a GitHub igualmente.

## Documentación

- Spec de diseño: `docs/superpowers/specs/2026-12-05-mlagit-design.md`
- Plan de Fase 0: `docs/superpowers/plans/2026-12-06-mlagit-fase-0-base.md`
- Checklist manual: `docs/checklists/fase-0.md`, `fase-1.md`, `fase-2.md`,
  `fase-3.md` y `fase-4.md`
