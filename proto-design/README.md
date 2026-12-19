# `proto-design/` — Rediseño UI de RustQ (Web → GPUI)

Esta carpeta contiene toda la documentación técnica, el sistema de diseño y el prototipo web interactivo aprobado para el rediseño de `crates/rustq-ui` en la rama `ui/redesign`.

## Archivos incluidos

1. **[`TECHNICAL_BRIEF_UI_REDESIGN.md`](./TECHNICAL_BRIEF_UI_REDESIGN.md)** — **Leer primero.** Brief técnico exhaustivo para implementar el rediseño en `crates/rustq-ui`: arquitectura, máquina de estados de VM, tabla completa de `ThemePalette`, cromo multiplataforma, componentes `RenderOnce` vs `Entity<T>`, reglas Taffy Flexbox, plan en 6 fases y checklist de aceptación.
2. **[`DESIGN.md`](./DESIGN.md)** — Especificación compacta del sistema de diseño (principios anti-slop, tokens Dark/Light en `Hsla` y mapa 1:1 Web → GPUI).
3. **[`rustq-prototype.html`](./rustq-prototype.html)** — Prototipo web interactivo v2 (HTML/CSS/JS autocontenido, sin dependencias). Ábrelo directamente en cualquier navegador para probar:
   - Tema Oscuro (Obsidiana) y Tema Claro (Cerámica cálida).
   - Modo Simple y Modo Avanzado coherentes entre sí.
   - Popover preflight de `rustq-compat`, sliders discretos con edición en frío, `LaunchPlan` plegable y vistas de *Nueva máquina*, *Descargas* y *Ajustes*.
