# Fase 4 — checklist manual

- [ ] Ajustes muestra **cinco** proveedores: Vercel, Netlify, Cloudflare,
      Supabase y Fly.io. Firebase no aparece.
- [ ] Al compilar se crea `MlaGIT/<versión>/` con los instaladores,
      `build.log` y `manifest.json`.
- [ ] Publicar muestra "Guardado en …" y el botón "Abrir carpeta".
- [ ] Recompilar la misma versión sobrescribe los archivos de esa carpeta.
- [ ] `MlaGIT/` aparece en `.git/info/exclude` y no ensucia `git status`.
- [ ] Un proyecto Tauri con `createUpdaterArtifacts` compila **sin clave** y
      genera los instaladores (sin `.sig`).
- [ ] Firmar muestra las claves `.key` de `~/.tauri` y del proyecto, marcando
      si coinciden con la `pubkey`.
- [ ] "Elegir archivo .key" importa la clave y "Generar clave nueva" crea una,
      la guarda en el keychain y actualiza la `pubkey`.
- [ ] Importar un `client_secret...json` de Google se rechaza con un mensaje
      claro.
- [ ] "Simular actualización" descarga `latest.json`, compara la versión
      instalada, descarga el instalador y verifica la firma.
- [ ] Un `.sig` de otro archivo o de otra clave se marca en rojo antes de
      actualizar.
- [ ] `latest.json` se sube sin BOM (el updater de Tauri lo rechaza).
- [ ] Con la clave configurada, el build genera también los `.sig` y el
      `latest.json` del actualizador, y el release los sube.
- [ ] "Publicar en GitHub" crea el release y sube los archivos del último
      build con el nombre `Proyecto-<versión>.<ext>`, sin mezclar versiones.
- [ ] Un proyecto Capacitor/RN/Flutter con `android/` compila el APK
      (`assembleDebug` sin firma, `assembleRelease` con `signingConfigs`).
- [ ] El APK aparece como `Proyecto-<versión>.apk` y se sube al release.
- [ ] La lista de archivos del build aparece en Publicar.
- [ ] Al cargar o ejecutar una acción aparece una barra fina de progreso arriba.
- [ ] Las secciones muestran "Cargando…" mientras cargan y un error con
      "Reintentar" si fallan.
- [ ] Un error de red genera una notificación sin repetirse en cada polling.
- [ ] La barra no parpadea con el status cada 3 s.
- [ ] La cabecera muestra el framework con su **logo oficial** y la pestaña
      GitHub usa el logo de GitHub.
- [ ] Los botones de despliegue y los ajustes muestran los logos de Vercel,
      Netlify, Cloudflare, Supabase y Fly.io.
- [ ] La información del proyecto se ve en filas planas, con menos recuadros.
- [ ] La cabecera muestra el framework detectado (Tauri, Electron, Capacitor,
      Next.js, Flutter…) y abre carpeta/repositorio.
- [ ] Cambiar de proyecto vuelve siempre a Resumen.
- [ ] Navegación en 4 secciones; Código agrupa Cambios, Historial y Branches.
- [ ] Un proyecto Capacitor/Electron se detecta como app (no web) y ofrece
      compilar + release.
- [ ] La tarjeta muestra **Última publicada** con la release más reciente y
      enlaces para verla.
- [ ] También muestra **Última compilada** con la versión, la fecha y
      "Abrir carpeta"; se mantiene tras reiniciar la app.
- [ ] Si no hay builds archivados, la línea de última compilada no aparece.
- [ ] Los botones **Parche / Menor / Mayor** rellenan 1.0.4 / 1.1.0 / 2.0.0
      (o el salto correcto desde la última) y respetan el prefijo `v`.
- [ ] Publicar crea el tag con el estilo de las releases existentes.
- [ ] En **Resumen** aparece la tarjeta de publicación; en un proyecto web
      salen **Testear**, **Detener** y **Ver web**, y **no** aparece "Compilar".
- [ ] **Ver web** arranca el servidor de desarrollo, espera a que responda y
      abre el sitio en una ventana de vista previa de MlaGIT; **Detener** lo
      cierra.
- [ ] "Compilar vX", "Compilar y publicar vX" y, con compilación pendiente,
      "Publicar en GitHub vX" aparecen a la vez. El combinado ejecuta el
      build, muestra salida/duración/resultado y, al terminar bien, abre la
      revisión de archivos para publicar; si el build falla no publica nada.
- [ ] "Publicar en GitHub vX" publica la compilación pendiente sin recompilar.
- [ ] "Testear" abre el proyecto en modo desarrollo (sin instalador), muestra
      "Detener" y guarda la salida en `MlaGIT/dev.log`; "Detener" cierra el
      proceso y la app.
- [ ] **Móvil por Wi-Fi** detecta `adb`, permiten emparejar (código de 6
      dígitos) y conectar por `IP:puerto`; con el móvil conectado, un proyecto
      web abre el servidor de desarrollo en el navegador del móvil y una app
      Capacitor/Flutter se ejecuta en modo dev sin empaquetar. **Detener**
      cierra la sesión y restaura la configuración.
- [ ] "Compilaciones guardadas" lista todas las carpetas `MlaGIT/<versión>`
      con fecha y artefactos; su botón Publicar republica esa versión antigua
      sin recompilar ni crear commit nuevo.
- [ ] Con el proyecto en 1.0.3, compilar v1.0.4 actualiza `package.json`,
      `tauri.conf.json` y `Cargo.toml`, y genera `*1.0.4*.exe/.msi`.
- [ ] En un proyecto móvil, compilar v1.0.4 actualiza `versionName`/`versionCode`
      (o `pubspec.yaml`), `src/lib/app-info.ts` y genera `*1.0.4.apk`.
- [ ] La app móvil instalada muestra la versión nueva (`APP_INFO.version`), no
      la anterior, tras actualizar el APK.
- [ ] En Electron, compilar vX conserva `MLA-POS-Setup-<versión>.exe`, su
      `.blockmap` y `latest.yml`; publicar los sube con esos nombres.
- [ ] En Electron no se suben `elevate.exe`, `win-unpacked` ni instaladores de
      versiones anteriores.
- [ ] Tras compilar, "Última compilada" muestra 1.0.4 y la carpeta `MlaGIT/1.0.4`.
- [ ] Vercel/Netlify se lanzan desde Resumen y Cloudflare abre su panel.
- [ ] En una app de escritorio, "Publicar vX en GitHub" crea tag y release.
- [ ] Una versión inválida se rechaza con mensaje.
- [ ] Con GitHub CLI instalado, aparece "GitHub CLI · ••••xxxx" y el botón
      "Usar token de GitHub CLI" conecta la cuenta.
- [ ] Si hay tokens de Vercel/Netlify/Wrangler/Supabase/flyctl, aparecen en
      "Credenciales detectadas" y "Usar" los conecta.
- [ ] "Obtener token" abre la página correcta de cada proveedor; el enlace de
      GitHub crea un PAT con los scopes necesarios.
- [ ] Pegar un token y pulsar Enter lo conecta.
- [ ] Un proyecto con `.firebaserc`/`firebase.json` ya no muestra badge Firebase.
- [ ] Al actualizar desde una versión anterior, los links de Firebase
      desaparecen (migración 0003).
- [ ] Conectar Supabase con un PAT válido muestra "N proyectos".
- [ ] La tarjeta de Supabase refleja el estado del proyecto (`OK`, pausado…).
- [ ] Conectar Fly.io y ver la última release con estado y fecha.
- [ ] Un merge con conflicto permite "Editar", guardar y commitear el merge.
- [ ] Un deploy fallido genera un toast y una notificación del sistema una sola
      vez por commit.
- [ ] El botón "Actualizar" refresca los cinco proveedores sin bloquear la UI.
- [ ] Los errores de un proveedor no ocultan las tarjetas de los demás.
