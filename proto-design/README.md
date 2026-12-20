# `proto-design/` — Rediseño UI de RustQ (Web → GPUI)

Documentación, sistema de diseño, prototipo interactivo y capturas de referencia para migrar `crates/rustq-ui` en `samuelrubiodev/rustq` (`ui/redesign`).

## Contenido

- **[`TECHNICAL_BRIEF_UI_REDESIGN.md`](./TECHNICAL_BRIEF_UI_REDESIGN.md)** — Brief técnico base del shell, paleta Dark/Light (`ThemePalette`), cromo multiplataforma, modo Simple y pestaña Hardware.
- **[`TECHNICAL_BRIEF_TANDA_1_VIEWS.md`](./TECHNICAL_BRIEF_TANDA_1_VIEWS.md)** — Brief técnico exhaustivo de la **Tanda 1** (v3): título de ventana `RustQ`, sidebar `Motor QEMU`, vista `Motor QEMU` alineada con `QemuSource`, pestaña `Avanzado` y pestaña `Almacenamiento`.
- **[`DESIGN.md`](./DESIGN.md)** — Sistema de diseño unificado (tokens, física óptica Dark/Light, reglas GPUI Taffy Flexbox y patrones de vistas internas).
- **[`rustq-prototype.html`](./rustq-prototype.html)** — Prototipo interactivo v3 (abrir directamente en cualquier navegador; soporta `?route=engine`, `?mode=advanced&tab=advanced`, `?mode=advanced&tab=storage`, `?theme=light`).
- **[`screenshots/`](./screenshots/)** — Capturas de referencia v2 y v3 (Dark & Light).
