# Cola: ocultar los temas ya sonados — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** El panel «Cola» muestra solo la pista actual y las siguientes. El motor conserva el historial para «Anterior».

**Architecture:** `PlayerVm` (`crates/app/src/vm/player.rs`, puro) decide qué filas se ven y cuántas hay que recortar al cambiar de pista.
La vista `crates/app/src/views/queue.rs` solo lo ejecuta en el `ListStore`. El motor (`crates/player`) no se toca.

**Tech Stack:** Rust, gtk4-rs + libadwaita.

**Spec:** `docs/plans/2026-11-26-queue-hide-played-design.md`

## Global Constraints
- No modificar `crates/player` (motor ni cola).
- Inicio visible: `start = index.unwrap_or(0)`.
- `QueueRow.index` siempre es el índice **absoluto** en la cola, nunca la posición en el `ListStore`.
- Textos visibles con `tr(...)`, en español. Comentarios en español, como el resto del código.
- `cargo test -p app` y `cargo clippy -p app --all-targets -- -D warnings` limpios.

## Review Focus
- Clic en una fila cuando la lista no empieza en 0: debe reproducir esa pista (test `play_at_usa_indice_absoluto`, y en la vista `play_at(row.index)`).
- Llegan metadatos de una fila visible con la lista desplazada: se actualiza la fila correcta (test `meta_row_updates_con_lista_recortada`).
- «Anterior» (índice baja): la pista vuelve a aparecer, así que se refresca la lista entera (test `trim_retroceder_pide_refresco`).
- Saltar hacia delante a una fila visible (clic en la 5.ª): se recortan las 4 de antes sin refrescar todo (test `trim_avanzar_varios`).
- `EndOfQueue` tras la última pista: queda una fila visible y es la actual (test `fin_de_cola_deja_la_ultima`).

---

### Task 1: Ocultar en `PlayerVm` y en la vista las filas ya sonadas

**Files:**
- Modify: `crates/app/src/vm/player.rs` (`queue_rows`, `meta_row_updates`, `current_row_updates`, y la nueva `rows_to_trim`)
- Modify: `crates/app/src/views/queue.rs` (`sync_current` y `connect_activate`)
- Test: `crates/app/tests/player_vm.rs`

**Interfaces:**
- Produces: `PlayerVm::rows_to_trim(&self, shown: &[QueueRow]) -> Option<usize>`. `Some(n)` significa quitar las `n` primeras filas mostradas (n puede ser 0) y después aplicar `current_row_updates`. `None` significa hacer `refresh()` completo.
  Regla: sea `start = index.unwrap_or(0)`. Si `shown` está vacío → `None`. Si no, se busca la posición `p` en `shown` con `shown[p].index == start`. Si existe → `Some(p)`. Si no → `None`.
- `queue_rows()` → filas `start..len` con `index` absoluto.
- `meta_row_updates` / `current_row_updates` → misma firma. Construyen con `row_for(r.index)` y comparan con `self.index == Some(r.index)`. La posición devuelta sigue siendo la del `ListStore`.

- [ ] **Step 1: Escribir los tests que fallan** en `crates/app/tests/player_vm.rs` (usan el `loaded()` existente: cola a,b,c con índice 0):

```rust
#[test]
fn queue_rows_empieza_en_la_actual() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1) });
    let rows = vm.queue_rows();
    assert_eq!(rows.iter().map(|r| (r.index, r.id.as_str(), r.current)).collect::<Vec<_>>(), vec![(1, "b", true), (2, "c", false)]);
}

#[test]
fn queue_rows_sin_indice_muestra_todo() {
    let mut vm = PlayerVm::default();
    vm.apply(&Event::QueueChanged(vec!["a".into(), "b".into(), "c".into()]));
    assert_eq!(vm.queue_rows().len(), 3);
}

#[test]
fn play_at_usa_indice_absoluto() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1) });
    let row = &vm.queue_rows()[1]; // «c», posición 1 en la lista, índice 2 en la cola
    assert_eq!(vm.play_at(row.index), Some(Command::Load { queue: vec!["a".into(), "b".into(), "c".into()], start: 2 }));
}

#[test]
fn meta_row_updates_con_lista_recortada() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1) });
    let shown = vm.queue_rows(); // [b, c]
    vm.set_meta(meta("c"));
    let ups = vm.meta_row_updates(&shown, &["c".to_string()]);
    assert_eq!(ups.len(), 1);
    assert_eq!((ups[0].0, ups[0].1.index, ups[0].1.title.as_deref()), (1, 2, Some("Tc")));
}

#[test]
fn current_row_updates_con_lista_recortada() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1) });
    let shown = vm.queue_rows(); // [b*, c]
    assert!(vm.current_row_updates(&shown).is_empty());
}

#[test]
fn trim_avanzar_uno() {
    let mut vm = loaded();
    let shown = vm.queue_rows(); // [a*, b, c]
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1) });
    assert_eq!(vm.rows_to_trim(&shown), Some(1));
}

#[test]
fn trim_avanzar_varios() {
    let mut vm = loaded();
    let shown = vm.queue_rows();
    vm.apply(&Event::TrackChanged { index: 2, id: "c".into(), duration: ms(1) });
    assert_eq!(vm.rows_to_trim(&shown), Some(2));
}

#[test]
fn trim_retroceder_pide_refresco() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 2, id: "c".into(), duration: ms(1) });
    let shown = vm.queue_rows(); // [c]
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1) });
    assert_eq!(vm.rows_to_trim(&shown), None);
    assert_eq!(vm.rows_to_trim(&[]), None);
}

#[test]
fn fin_de_cola_deja_la_ultima() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 2, id: "c".into(), duration: ms(1) });
    vm.apply(&Event::EndOfQueue);
    let rows = vm.queue_rows();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].current && rows[0].id == "c");
}
```

Ajustar también `state_volume_and_snapshot_sync`: con la instantánea de índice 1 sobre `[p, q]`, `vm.queue_rows().len()` pasa de `2` a `1`.

- [ ] **Step 2: Comprobar que fallan**

Run: `cargo test -p app --test player_vm`
Expected: FAIL. Hay un error de compilación por `rows_to_trim` y, quitándolo, fallan `queue_rows_empieza_en_la_actual`, `play_at_usa_indice_absoluto`, etc.

- [ ] **Step 3: Implementar en `crates/app/src/vm/player.rs`**: `queue_rows` desde `start`, `meta_row_updates` / `current_row_updates` con `r.index`, y `rows_to_trim` según la regla del bloque Interfaces. Con doc-comment en español.

- [ ] **Step 4: Comprobar que pasan**

Run: `cargo test -p app --test player_vm`
Expected: PASS (todos, incluidos los anteriores).

- [ ] **Step 5: Vista `crates/app/src/views/queue.rs`**
  - `sync_current`: `match vm.rows_to_trim(&shown)`. Con `Some(n)` y `n > 0` → `store.splice(0, n, &[])`. Después, `current_row_updates` sobre lo que se muestra ahora y `replace_rows`. Con `None` → `refresh()`. Mantener `self.empty.set_visible(store.n_items() == 0)`. Ojo: `self.vm.borrow()` no puede seguir vivo mientras se llama a `refresh()`, que también lo pide prestado.
  - `list.connect_activate`: leer el `QueueRow` del `store` en `pos` (`BoxedAnyObject`) y llamar a `play_at(row.index)` en lugar de `play_at(pos)`.
  - Actualizar el doc-comment de `sync_current`.

- [ ] **Step 6: Verificación completa**

Run: `cargo test -p app && cargo clippy -p app --all-targets -- -D warnings && cargo build --release -p app`
Expected: todo en verde y sin avisos.

- [ ] **Step 7: Commit**

```bash
git add crates/app/src/vm/player.rs crates/app/src/views/queue.rs crates/app/tests/player_vm.rs
git commit -m "feat(app): la cola oculta los temas ya sonados"
```
