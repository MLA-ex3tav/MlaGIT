# Fase 0 — checklist manual

Ejecutar con `npm run tauri dev`, en una máquina Windows limpia si es posible.

- [ ] Conectar GitHub con un PAT válido → muestra tu login y tus owners.
- [ ] Añadir una carpeta local con `vercel.json` → aparece con badge Vercel.
- [ ] Añadir una carpeta con `.vercel/project.json` → badge con `projectId`.
- [ ] Añadir un repo de tu cuenta → muestra `owner/repo` y el remoto.
- [ ] Añadir una carpeta con un remoto de otro owner → se rechaza con mensaje.
- [ ] Reiniciar la app → los proyectos siguen y el último abierto se restaura.
- [ ] El token aparece en el Administrador de credenciales de Windows bajo
      `MlaGIT` y **no** en la DB:
      `Select-String -Path "$env:APPDATA\com.mlagit.app\mlagit.db" -Pattern "ghp_" -SimpleMatch`
      no devuelve nada.
- [ ] Un `vercel.json` corrupto no impide dar de alta el proyecto.
- [ ] Clonar `tu-usuario/un-repo` a una carpeta nueva → queda registrado.
- [ ] Clonar con un token inválido → error claro, sin proyecto a medias.
- [ ] Quitar un proyecto → desaparece de la lista y no se borra nada del disco.
- [ ] Ruta con espacios y acentos (`C:\Proyectos\ñandú app`) → funciona.
- [ ] Ruta con `..` → se guarda la ruta canónica.
