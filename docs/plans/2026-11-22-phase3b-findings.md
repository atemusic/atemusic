# Fase 3b — Hallazgos de la Tarea 5 (integración, medición y checklist)

Fecha: 2026-11-22. Plan: `docs/plans/2026-11-22-phase3b-ui-plan.md`, Tarea 5.

## Verificado automáticamente

- `desktop-file-validate data/io.github.atemusic.Atemusic.desktop`: sin errores ni avisos.
- `cargo test --workspace`: todos los tests en verde (código de salida 0).
- `cargo build --release -p app`: OK, sin avisos en `app` ni en `spike-cli`.
- `packaging/install.sh` con `HOME` apuntando a un directorio temporal:
  - instala binario (`~/.local/bin/atemusic`), `.desktop` e icono (`~/.local/share/...`) y el binario es idéntico al compilado;
  - una segunda ejecución no falla y deja los mismos ficheros;
  - `--uninstall` elimina los ficheros instalados, y repetirlo no falla;
  - argumentos no válidos dan código 2.
  - Efecto secundario: `update-desktop-database` y `gtk-update-icon-cache` generan `mimeinfo.cache` e `icon-theme.cache` en el HOME temporal; `--uninstall` no los borra (inocuo).
- Arranque en la sesión gráfica (Wayland): `timeout 5 ./target/release/atemusic --no-keyring` termina con código 124 (timeout) y sin pánico.
- `--measure 3` (desde un directorio temporal): escribe `measure.csv` y muestra el resumen; `--measure 0` da código 2.

### Medición en reposo (informativa, sin reproducción)

Muestra de 3 s (`--measure 3`) con la ventana abierta y sin reproducir, incluido el arranque: RSS máximo ≈ 192 MiB (Pss ≈ 59 MiB), CPU media ≈ 15 %. Los mayores consumidores de RSS son bibliotecas compartidas de GTK/Mesa (`libLLVM` ≈ 43 MB, `libnvidia-*` ≈ 35 MB) y el heap (≈ 16 MB). **Esto supera el presupuesto de 110 MiB de proceso completo reproduciendo**, aunque la cifra incluye bibliotecas compartidas y no está medida reproduciendo. Pendiente: medir con `--measure 600` reproduciendo, y desglosar el «código propio» frente a bibliotecas del sistema para comprobar el límite de 30 MiB sin CDM.

## Decisiones tomadas (rulings)

- `measure.rs` se movió a `crates/app/src/measure.rs` (fuente única). `spike-cli` lo incluye con `#[path]`. Coste si fallara: el spike depende de un fichero fuera de su directorio; no hay dependencia circular.
- `--measure N` lanza un hilo que muestrea cada segundo y termina el proceso al acabar. No pasa por el apagado ordenado de la ventana; coste: la medición no comprueba el apagado.

## Pendiente del usuario

- Recorrer la sección «Aplicación» de `docs/plans/2026-11-21-phase2-manual-checklist.md` (nueve puntos, con sesión y cuenta reales).
- Medición de 10 minutos con `--measure 600` y anotación de los valores frente a los objetivos.
- Confirmar en GNOME que el icono y la entrada de menú aparecen tras `./packaging/install.sh` (con `~/.local/bin` en `PATH`).

## Incidencias de la prueba manual del usuario (2026-11-22)

1. **Pánico al arrancar con sesión guardada.** `there is no reactor running` en `runtime.rs:116`: el `timeout` del storefront se creaba fuera del runtime. **Corregido** en 279878c, con un test de regresión (`tests/storefront.rs`).
2. **Tras `atemusic-spike logout`, la app sigue sin pedir el inicio de sesión.** **Abierto.**
   - Causas a investigar: `ATEMUSIC_MEDIA_USER_TOKEN` exportada en la shell del usuario (tiene prioridad sobre el keyring); que `KeyringStore::clear` y `load` no usen los mismos atributos, o que haya varios ítems; o que la app reutilice un token de otra fuente (caché o fichero).
   - Comprobar con `secret-tool search application atemusic`.
3. **La barra de seek no funcionaba**: el `GestureClick` en fase de captura nunca recibía `released`, porque el `Scale` se quedaba con el puntero. **Corregido** en b2ca215 (debounce de 200 ms sobre `change-value`), con test de regresión y confirmado por el usuario.
4. **RAM y CPU de la app reproduciendo**, medidas por el usuario con `--measure 600` y el renderizador por defecto (Vulkan, NVIDIA 615.71.09):
   - RSS máximo: **412,3 MiB**
   - CPU media: **3,65 %**
   - `RssAnon` 194 MiB, `RssFile` 202 MiB, `RssShmem` 26 MiB, `Private_Dirty` 206 MiB
   - Mayores entradas: `[heap]` 71,5 MiB; `[anon]` 58,4 + 16,5 + 12,9 MiB; `libLLVM` 30,3 + 12,9 MiB; `libnvidia-gpucomp` 16,7 MiB; CDM 13,9 MiB.
   
   No cumple los objetivos (≤ 110 MiB y < 2 %). La memoria anónima es casi 8 veces la del CLI (unos 25 MiB propios), así que la causa principal no son las librerías compartidas.
   
   Pendiente: comparar `GSK_RENDERER=ngl`, `GSK_RENDERER=cairo` y `MALLOC_ARENA_MAX=2` en 3 minutos cada uno; perfilar el heap (heaptrack) y los redibujados (`GTK_DEBUG=…`/inspector).
5. **Confirmado por el usuario:** gapless OK, añadir una canción a la cola OK, reordenar la cola OK, seek OK (tras b2ca215).
6. **Medición con `GSK_RENDERER=ngl`** (renombrado a `gl` en GTK 4.24), 3 min: RSS máximo **434,6 MiB**, CPU **6,86 %** (la incluye el arranque), `RssAnon` 216 MiB, `[heap]` 86,5 MiB. No mejora respecto a Vulkan.
   - `libLLVM` sigue cargada (~43 MB), así que no la trae el ICD de Vulkan.
   - La causa principal sigue siendo la memoria anónima del proceso.
7. **Medición con `GSK_RENDERER=cairo`**, 3 min: RSS máximo **196,5 MiB**, CPU **2,76 %**, `RssAnon` 114 MiB, `[heap]` 19 MiB. Desaparecen `libLLVM` y `libnvidia-*`.
   - Unos 215 MiB del RSS con Vulkan/GL son del renderizado por GPU (memoria del driver de NVIDIA dentro del proceso).
   - El bloque `[anon]` de 58 MiB es igual con los tres renderizadores; encaja con el heap del CDM (unos 55 MB en la Fase 1).
   - Con cairo: CDM unos 76 MiB, y GTK + código propio + librerías unos 120 MiB.
8. **No hay un botón independiente para crear una playlist.** «Nueva playlist…» solo existe dentro de «Añadir a playlist…» (menú de una canción). El usuario decidió que no hace falta (2026-11-22): basta con crearla desde «Añadir a playlist…». **Descartado.**
9. **Doble clic y menú contextual de la cola** (diseño `2026-11-22-play-actions-design.md`, commits 4305934 y 08a58e8): **confirmado por el usuario** en la app real.
10. **Confirmado por el usuario:** añadir a una playlist existente OK, quitar de la cola OK, y cerrar la ventana mientras suena OK (`pgrep atemusic` vacío).
11. **Crear una playlist falla** con el toast «No se pudo completar la acción: respuesta no válida: expected value at line 1 column 1»: la respuesta de `POST /me/library/playlists` viene vacía o no es JSON. **Causa:** Apple responde 201 con `Content-Encoding: gzip`, y reqwest se compiló sin la feature `gzip`; la playlist sí se crea. **Corregido** en 5091f71 (features `gzip`, `brotli` y `deflate` de reqwest); confirmado por el usuario.
12. **No hay opción «Añadir a la biblioteca» para un álbum** (solo «Añadir a playlist…»), aunque el diseño de las acciones la incluye. **Abierto.**
13. **«Añadir a la biblioteca» de un álbum funciona** (sin error), pero el álbum **no aparece en Biblioteca › Álbumes**. Posibles causas: invalidación de caché con la clave equivocada (tras el cambio de tipo a `library_album`), la vista ya cargada no se refresca, o Apple tarda en reflejarlo. **Abierto.**
14. **Petición del usuario:** borrar playlists propias. La API pública de Apple no lo permite; se intentará `DELETE` sobre amp-api, como hace la web. La API y el CLI están hechos (67aa368), pero **el usuario descartó la función** (2026-11-22); no se integra en la app.

## Logout y login (resuelto, 2026-11-23)
- **El logout no pedía iniciar sesión:** la variable `ATEMUSIC_MEDIA_USER_TOKEN` estaba definida en el entorno del usuario y tiene prioridad sobre el keyring, que el logout sí vaciaba. No era un bug; el usuario quitó la variable.
- **El login con el navegador nunca había funcionado:**
  - `page.html` no cargaba MusicKit JS y la CSP bloqueaba `blob:` (corregido en c5d70d7);
  - `no-referrer` impedía que el popup de authorize devolviera el token: se pasó a `referrer=origin` y se añadió un botón para que el popup se abra con un gesto del usuario (ad04223).
  - **Confirmado por el usuario:** el login funciona con el token web desde `127.0.0.1`.
