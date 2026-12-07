# Persistir volumen — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans, con superpowers:test-driven-development.

**Spec:** `docs/plans/2026-12-01-persist-volume-design.md`

## Global Constraints
- Rust, workspace existente. Textos visibles con `tr(...)` (aquí no hay).
- No bloquear el hilo de GTK. No añadir dependencias.
- No dejar artefactos de compilación de la rama al terminar (ver Tarea única, último paso).

## Tarea 1 (única): guardar y restaurar el volumen
Archivos: nuevo módulo en `crates/app/src/` (declarar en `lib.rs`), `crates/app/src/runtime.rs` (`bootstrap`, `data_dir(&home).join("volume")`), `crates/app/src/app.rs` (cierre de `bridge::spawn_forward`, ~línea 298).

- [ ] Test primero: `load`/`save` (ida y vuelta, ausente, basura, NaN, fuera de rango, crea el directorio padre). Ver que falla.
- [ ] Implementar `load`/`save` (escritura atómica con temporal + rename; errores ignorados al llamar).
- [ ] `bootstrap`: tras `Engine::spawn`, enviar `SetVolume` con el valor guardado si existe.
- [ ] `app.rs`: en `Event::Volume(v)`, guardar si cambió respecto al último guardado, fuera del hilo de GTK.
- [ ] `cargo test -p app` y `cargo clippy` sin avisos nuevos; `cargo build`.
- [ ] Commit en rama `feat/persist-volume` (worktree). Al terminar, borrar `target/` del worktree si se crea uno.

## Review Focus
- El valor restaurado no se pisa con el 1.0 inicial del motor/VM antes de llegar el primer eco (no guardar 1.0 al arrancar).
- Sin escrituras repetidas del mismo valor; sin trabajo en el hilo de GTK.
- Fichero corrupto o ausente → 100 % sin pánico.
