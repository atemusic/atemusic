# Control de volumen fino — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Barra de volumen con paso del 1 %, botones − y + de ±1 % y etiqueta de % encima (opción B).

**Architecture:** La lógica de pasos y el % viven en `PlayerVm`, que es puro y se testea en `crates/app/tests/player_vm.rs`.
La vista `player_bar.rs` solo maqueta los widgets y envía comandos. El refresco llega por el eco `Event::Volume` → `render()`.

**Tech Stack:** Rust, gtk4-rs + libadwaita.

**Spec:** `docs/plans/2026-11-26-volume-fine-control-design.md`

## Global Constraints
- Paso del 1 %: `Scale` con rango 0.0..=1.0 y paso 0.01. Los botones aplican ±1 % sobre `round(volume·100)`.
- Ancho del `Scale`: 120 px.
- Etiqueta de %: formato `"{n}%"`, clases `caption`, `dim-label` y `numeric`, `halign End`, encima de la fila `[−][Scale][+]`.
- Iconos `list-remove-symbolic` / `list-add-symbolic`, clases `flat` + `circular`. Tooltips `tr("Bajar volumen")` / `tr("Subir volumen")`.
- Etiqueta `time`: `set_wrap(false)` y `set_single_line_mode(true)`, sin ellipsize.
- Textos visibles siempre con `tr(...)`, en español.

## Review Focus
- −1 al 0 % y +1 al 100 %: no cambia el volumen (lo cubre el test `volume_step_clamps`).
- Volumen con decimales que no son múltiplo de 1 % (0.725): el paso parte del valor redondeado, sin deriva (test `volume_step_rounds_first`).
- Volumen NaN en el VM: tratarlo como 0 % (test `volume_pct_and_nan`).
- Pulsar + o − deprisa: cada clic parte de `vm.volume`. Si el eco aún no llegó, dos clics pueden contar como uno; se acepta, pero no debe reenviar el valor del motor (el guard actual de `connect_value_changed` se mantiene).
- Mover el `Scale` debe actualizar el % al instante, sin esperar al eco.

---

### Task 1: Pasos de volumen en el VM y nuevo grupo de volumen en la barra

**Files:**
- Modify: `crates/app/src/vm/player.rs` (junto a `pub fn volume`, ~l.341)
- Modify: `crates/app/src/views/player_bar.rs` (struct `Bar` ~l.150-170, `render()` ~l.191, construcción ~l.289-312, handlers ~l.372)
- Test: `crates/app/tests/player_vm.rs`

**Interfaces:**
- Produces: `PlayerVm::volume_step(&self, delta_pct: i32) -> Command` y `PlayerVm::volume_pct(&self) -> u32`

- [ ] **Step 1: Escribir los tests que fallan** en `crates/app/tests/player_vm.rs`

```rust
#[test]
fn volume_step_moves_one_percent() {
    let mut vm = PlayerVm::default(); // o el constructor que use el fichero
    vm.volume = 0.72;
    assert_eq!(vm.volume_step(1), Command::SetVolume(0.73));
    assert_eq!(vm.volume_step(-1), Command::SetVolume(0.71));
}
#[test]
fn volume_step_clamps() {
    let mut vm = PlayerVm::default();
    vm.volume = 1.0;
    assert_eq!(vm.volume_step(1), Command::SetVolume(1.0));
    vm.volume = 0.0;
    assert_eq!(vm.volume_step(-1), Command::SetVolume(0.0));
}
#[test]
fn volume_step_rounds_first() {
    let mut vm = PlayerVm::default();
    vm.volume = 0.725; // round → 73 (o 72 por f32); el resultado debe ser múltiplo exacto de 0.01
    let Command::SetVolume(v) = vm.volume_step(-1) else { panic!() };
    assert!(((v * 100.0).round() - v * 100.0).abs() < 1e-4);
}
#[test]
fn volume_pct_and_nan() {
    let mut vm = PlayerVm::default();
    vm.volume = 0.72;
    assert_eq!(vm.volume_pct(), 72);
    vm.volume = f32::NAN;
    assert_eq!(vm.volume_pct(), 0);
}
```

Usa la misma forma de construir el `PlayerVm` que ya usan los tests existentes del fichero. `Command::SetVolume(0.73)` se compara por igualdad de `f32`, así que el valor debe calcularse como `n as f32 / 100.0`.

- [ ] **Step 2: Ejecutar los tests y comprobar que fallan**

Run: `cargo test -p app --test player_vm volume_`
Expected: error de compilación porque `volume_step` y `volume_pct` no existen.

- [ ] **Step 3: Implementar** `volume_pct` (NaN → 0, `round(v·100)` limitado a 0..=100) y `volume_step` (`(volume_pct as i32 + delta).clamp(0,100) as f32 / 100.0` → `Command::SetVolume`) en `crates/app/src/vm/player.rs`.

- [ ] **Step 4: Ejecutar los tests y comprobar que pasan**

Run: `cargo test -p app --test player_vm`
Expected: PASS, todos los tests.

- [ ] **Step 5: Cambiar la vista** en `player_bar.rs`:
  - `Scale::with_range(..., 0.01)`, `set_size_request(120, -1)`.
  - Nuevos campos `vol_label: gtk::Label`, `vol_down: gtk::Button` y `vol_up: gtk::Button` en `Bar`. Los botones se crean con `icon_button(...)` y se les añade la clase `circular`.
  - Un `gtk::Box` vertical (espaciado 2, `valign Center`) con `vol_label` arriba y debajo un `Box` horizontal (espaciado 6) con `[vol_down][volume][vol_up]`. En `right`, ese box sustituye al `volume` suelto: icono de altavoz → grupo → `queue_btn`.
  - En `render()`: `vol_label.set_label(&format!("{}%", vm.volume_pct()))`.
  - En `connect_value_changed`: actualizar también `vol_label` con `round(s.value()·100)`, aunque sea eco.
  - `vol_down` y `vol_up` en `connect_clicked` hacen `b.send(b.vm.borrow().volume_step(∓1))`.
  - `time.set_wrap(false); time.set_single_line_mode(true);`.

- [ ] **Step 6: Compilar y ejecutar los tests**

Run: `cargo build -p app && cargo test -p app`
Expected: compila sin warnings nuevos y todos los tests pasan.

- [ ] **Step 7: Commit**

```bash
git add crates/app/src/vm/player.rs crates/app/src/views/player_bar.rs crates/app/tests/player_vm.rs docs/plans/2026-11-26-volume-fine-control-*.md
git commit -m "feat(app): volumen fino con −/+ al 1 % y porcentaje visible"
```
