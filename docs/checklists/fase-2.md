# Fase 2 — checklist manual (GitHub)

- [ ] Ajustes → GitHub → **Entrar con GitHub** muestra un código y abre
      `github.com/login/device`.
- [ ] Tras autorizar en GitHub, la cuenta aparece conectada y el token queda en
      el keychain (no en SQLite).
- [ ] Sin Client ID, la UI explica cómo crear la OAuth App y activar
      **Enable Device Flow**.
- [ ] "Usar token de GitHub CLI" sigue funcionando como alternativa.
- [ ] Con la cuenta conectada, la pestaña GitHub muestra el repo y el badge
      de rate limit (`API n/5000`).
- [ ] Pull requests abiertas: aparecen con número, título, autor y branches.
- [ ] Cambiar a "Cerradas" recarga la lista.
- [ ] Seleccionar una PR muestra descripción y checks (o "Sin checks").
- [ ] "Abrir en GitHub" abre la PR en el navegador.
- [ ] Crear una PR con título y branch válidos: aparece en la lista.
- [ ] Crear una PR sin título muestra validación y no llama a la API.
- [ ] Actions muestra las últimas ejecuciones con estado y enlace.
- [ ] Releases lista tags existentes y permite crear una release/borrador.
- [ ] Crear release sin tag muestra validación.
- [ ] Un proyecto sin remoto GitHub muestra "no está vinculado".
- [ ] Sin token, la pestaña pide conectar la cuenta en Ajustes.
- [ ] Un token sin permiso de checks muestra la PR igualmente, sin checks.
- [ ] Sin red, el error aparece como toast y la pestaña sigue usable.
- [ ] El rate limit baja tras varias cargas y se marca en rojo por debajo del 10%.
