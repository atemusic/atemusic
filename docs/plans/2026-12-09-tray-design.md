# Residente en la bandeja del sistema — diseño

## Intención
Que atemusic siga viva al cerrar la ventana, con un icono junto al reloj (como Telegram o Flameshot), y que la música siga sonando. Salir de verdad solo con «Cerrar» en el menú contextual del icono.

## Objetivos
- Cerrar la ventana la oculta; el motor, la reproducción y MPRIS siguen activos.
- Icono en la bandeja (StatusNotifierItem) con menú de clic derecho:
  - Pista actual «Título — Artista» (informativa, se actualiza al cambiar de pista; oculta/gris si no suena nada).
  - Mostrar atemusic.
  - Pausar / Reproducir (propuesta mía).
  - **Actualizar** (solo si hay versión nueva): muestra la ventana y abre el aviso de actualización existente, donde el usuario confirma. No descarga ni reinicia por sí solo.
  - Cerrar: apagado ordenado (el actual `close()`).
- Clic izquierdo: mostrar/ocultar la ventana.

## No objetivos
- Notificaciones de escritorio, miniventana de reproductor, configuración «cerrar a bandeja» sí/no.
- Soporte de bandejas sin StatusNotifierItem.

## Anti-objetivos
- Un proceso invisible sin forma de cerrarlo.

## Restricciones
- GTK4/libadwaita/relm4: no hay bandeja nativa. GNOME puro solo la muestra con la extensión AppIndicator.
- Textos nuevos en los 6 idiomas existentes (crate `i18n`).
- Reiniciar con música sonando exige confirmación: el menú solo abre el aviso en la ventana; el flujo de descarga/instalación/reinicio es el ya existente (apagado ordenado incluido).

## Approaches
1. **Crate `ksni`** (elegida): SNI puro en Rust, menú dbusmenu incluido, ligero. Una dependencia nueva.
2. SNI a mano con `zbus` (ya en el árbol por MPRIS): sin crates nuevos, pero hay que escribir el protocolo dbusmenu. Más trabajo, mismo resultado.
3. `tray-icon` (Tauri): GTK3/libayatana, choca con GTK4. Descartada.

## Decisiones (mías, a corregir)
- Si no hay bandeja disponible (el watcher SNI no está en el bus), cerrar la ventana cierra la app como hoy. Se comprueba al cerrar, no solo al arrancar.
- Nuevo módulo `tray` en `crates/app`; `Msg::CloseRequested` oculta la ventana si hay bandeja; el menú «Cerrar» envía un mensaje nuevo (p. ej. `Msg::Quit`) que ejecuta el `close()` actual.
- El icono usa el icono ya instalado de la app.
- Estado del menú (pista, pausa, actualización) se alimenta de los mismos view-models que ya usan la UI y MPRIS.

## Pendiente para el plan
- Nombre exacto de los mensajes, claves i18n, y cómo se expone el estado de actualización al módulo `tray`.
- Prueba manual (bandeja real, Broadway no la tiene): checklist en `docs/plans/`.
