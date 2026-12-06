# Fase 1 — checklist manual (Git)

Ejecutar con `npm run tauri dev` sobre un repo de prueba o uno real con backup.

- [ ] La pestaña Cambios muestra branch, upstream y ahead/behind.
- [ ] Un archivo modificado aparece en "Sin preparar"; se puede preparar y
      quitar del stage con los botones.
- [ ] Un archivo nuevo aparece en "Sin seguimiento" y se puede preparar.
- [ ] Con dos cambios separados en el mismo archivo, preparar solo un hunk
      deja el otro en "Sin preparar".
- [ ] Commit con mensaje: desaparece de Cambios y aparece en Historial.
- [ ] Amend reemplaza el último commit sin crear uno nuevo.
- [ ] Fetch actualiza el contador ahead/behind.
- [ ] Pull fast-forward trae cambios del remoto.
- [ ] Pull con cambios locales sin commitear se bloquea con mensaje claro.
- [ ] Push publica la branch y configura el upstream.
- [ ] Crear una branch con checkout cambia HEAD y aparece como ACTUAL.
- [ ] Merge de una branch sin conflictos avanza o crea commit de merge.
- [ ] Merge con conflicto muestra el banner; "Usar mis cambios" reescribe el
      archivo y permite commitear el merge.
- [ ] Editar un archivo fuera de la app actualiza el status en ≤ 3 s.
- [ ] Historial muestra commits ordenados y el diff por archivo.
- [ ] Un repo sin commits no rompe Cambios, Historial ni Branches.
- [ ] Un remoto inexistente produce error claro y no corrompe el repo.
