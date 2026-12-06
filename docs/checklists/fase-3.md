# Fase 3 — checklist manual (Vercel, Netlify, Cloudflare)

- [ ] Ajustes → Proveedores: conectar Vercel con un token válido muestra
      "Conectado como …".
- [ ] "Probar" confirma la conexión; un token revocado muestra el error.
- [ ] Deploys muestra la tarjeta de Vercel con estado, commit, URL y fecha.
- [ ] "Abrir deploy" y "Panel" abren el navegador.
- [ ] Sin token, la tarjeta dice "Configura el token en Ajustes" y no hay request.
- [ ] Un token inválido en Vercel no oculta las tarjetas de Netlify/Cloudflare.
- [ ] Netlify resuelve por `siteId` (`.netlify/state.json`) o por `repo_url`.
- [ ] Cloudflare detecta el account id al conectar y muestra sus Pages.
- [ ] Desconectar un proveedor borra el token y vuelve a "Sin conectar".
- [ ] "Actualizar" refresca los estados; con la pestaña abierta se refresca
      cada 3 minutos.
- [ ] Un proyecto sin proveedores detectados muestra el estado vacío con la pista
      de archivos (`vercel.json`, `netlify.toml`, `wrangler.toml`).
- [ ] Un deploy fallido se muestra en rojo con su commit y enlace.
