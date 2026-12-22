# `proto-design/` — Rediseño UI completo de RustQ (Web → GPUI)

Documentación, sistema de diseño, prototipo interactivo y capturas de referencia para migrar **todas las vistas** de `crates/rustq-ui` en `samuelrubiodev/rustq` (`ui/redesign`).

## Contenido

- **[`TECHNICAL_BRIEF_UI_REDESIGN.md`](./TECHNICAL_BRIEF_UI_REDESIGN.md)** — Brief técnico base: shell, paleta Dark/Light (`ThemePalette`), cromo multiplataforma, modo Simple y pestaña Hardware.
- **[`TECHNICAL_BRIEF_TANDA_1_VIEWS.md`](./TECHNICAL_BRIEF_TANDA_1_VIEWS.md)** — Brief técnico **Tanda 1** (v3): título de ventana `RustQ`, sidebar `Motor QEMU`, vista `Motor QEMU` alineada con `QemuSource`, pestaña `Avanzado` y pestaña `Almacenamiento`.
- **[`TECHNICAL_BRIEF_TANDA_2_VIEWS.md`](./TECHNICAL_BRIEF_TANDA_2_VIEWS.md)** — Brief técnico **Tanda 2** (v4): `Nueva máquina`, `Ajustes` (4 pestañas), `Snapshots`, `Red` y `Logs`.
- **[`TECHNICAL_BRIEF_VNC_LIVE_PREVIEW.md`](./TECHNICAL_BRIEF_VNC_LIVE_PREVIEW.md)** — Brief técnico Fase 1 de previsualización en vivo embebida (`crates/rustq-display`, RFB 3.8 puro sobre loopback + `VmDisplayView` en `gpui 0.3.0`).
- **[`TECHNICAL_BRIEF_VNC_PHASE2_INTERACTIVE.md`](./TECHNICAL_BRIEF_VNC_PHASE2_INTERACTIVE.md)** — Brief técnico Fase 2: control interactivo embebido a 60 FPS (`-display none`, ratón/teclado con latencia < 1 ms, consola expandida en RustQ) + modo opcional de ventana externa enfocable por `pid`.
- **[`DESIGN.md`](./DESIGN.md)** — Sistema de diseño unificado (tokens, física óptica Dark/Light, reglas GPUI Taffy Flexbox y patrones v3/v4).
- **[`rustq-prototype.html`](./rustq-prototype.html)** — Prototipo interactivo v4 completo (abrir en navegador; soporta `?route=engine|create|settings`, `?mode=advanced&tab=hardware|storage|snapshots|network|logs|advanced`, `?theme=light`).
- **[`screenshots/`](./screenshots/)** — Capturas de referencia v3 y v4 (Dark & Light).
