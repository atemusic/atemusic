# Fase 2 — Checklist manual (requiere cuenta real de Apple Music)

Lo verificado sin sesión (`--help` de cada subcomando y el error «No hay sesión» con código 2) está cubierto por `crates/spike-cli/tests/no_session.rs`. Lo de abajo necesita tu cuenta.

Requisitos: sesión gráfica con Secret Service (GNOME Keyring) desbloqueado y `cargo build --release -p spike-cli`. Usa `target/release/atemusic-spike` (`ATE` abajo). Si `ATEMUSIC_MEDIA_USER_TOKEN` está definida, tiene prioridad sobre el keyring: desdefínela para estas pruebas.

| # | Comando | Resultado esperado | Resultado |
|---|---------|--------------------|-----------|
| 1 | `ATE login` | Se abre el navegador con la página de login (si no, imprime la URL). Tras iniciar sesión, imprime «Sesión guardada (token xxxxxx…)» con solo 6 caracteres. El proceso termina; no queda ningún puerto abierto. Si cierras el navegador sin acabar, a los 5 min falla con «el login expiró». | |
| 2 | `ATE logout` y luego `ATE login --paste` | Pide el valor de la cookie `media-user-token` (de music.apple.com) sin eco; acepta el valor suelto o `media-user-token=…`. Imprime «Sesión guardada» con el token redactado. | |
| 3 | `ATE search "AC/DC"` y `ATE search Beyoncé` | Imprime hasta 5 canciones, álbumes, artistas y playlists con su id; los resultados corresponden a la búsqueda (la consulta con `/` y `é` va bien codificada). | |
| 4 | `ATE library playlists` | Lista tus playlists de la biblioteca (`p.…`), marcando las de solo lectura. Con más de 100 elementos aparecen todos. | |
| 5 | `ATE add --album <id de search>` | «1 elemento(s) añadidos a la biblioteca.» En music.apple.com el álbum aparece en tu biblioteca; `ATE library albums` lo lista. | |
| 6 | `ATE playlist create "atemusic prueba" <id> <id>` | «Playlist creada: p.…  atemusic prueba»; aparece en music.apple.com con las 2 canciones. Anota el id. | |
| 7 | `ATE playlist add <playlist-id> <id>` | «1 canción(es) añadidas a …»; la canción aparece en la playlist. Con una playlist de solo lectura falla con «la playlist no es editable». | |
| 8 | `ATE queue --playlist <id de biblioteca>` | Carga la playlist (`p.…`), muestra «N canciones en la lista» y reproduce con las teclas habituales. | |
| 9 | `ATE logout` y luego `ATE search AC/DC` | «Sesión cerrada.»; después, «No hay sesión: ejecuta `atemusic-spike login`» y código de salida 2 (`echo $?`). | |

## MPRIS

| # | Comando | Resultado esperado | Resultado |
|---|---------|--------------------|-----------|
| 1 | `ATE queue --playlist <id de biblioteca>` (con sonido) | Los controles multimedia de GNOME muestran el título, el artista y la carátula de la pista actual. Sin carátula cacheada aparece tras la primera descarga (la siguiente vez ya sale de caché). | |
| 2 | Con `queue` sonando, pulsa la tecla multimedia play/pausa | Alterna la reproducción (la línea de estado cambia a Paused/Playing). | |
| 3 | `playerctl -p atemusic next` (si `playerctl` está instalado) | Pasa a la siguiente pista de la cola y la línea de estado y los controles de GNOME se actualizan. | |

## Aplicación

Requiere una cuenta real de Apple Music y la sesión gráfica del usuario. Instalación previa: `cargo build --release -p app && ./packaging/install.sh` (instala en `~/.local`, sin sudo; `./packaging/install.sh --uninstall` la quita). Asegúrate de que `~/.local/bin` está en `PATH`.

| # | Acción | Resultado esperado | Resultado |
|---|--------|--------------------|-----------|
| 1 | Abrir «atemusic» desde el menú de aplicaciones (sin sesión guardada) | Aparece el primer inicio con «Iniciar sesión con el navegador» y «Pegar token»; tras iniciar sesión se muestra la biblioteca. Sin pánico ni ventana vacía. | |
| 2 | Escribir «AC/DC» en Buscar y reproducir una canción | Los resultados aparecen tras ~300 ms de pausa al escribir; al pulsar una canción suena y la barra muestra título, artista y carátula. | |
| 3 | Abrir un álbum desde la búsqueda y pulsar «Reproducir» | Suena el álbum de principio a fin; la transición entre pistas es gapless (sin silencio audible). | |
| 4 | En el detalle de un álbum, «Añadir a la biblioteca» | Toast de confirmación; el álbum aparece en Biblioteca › Álbumes y en music.apple.com. | |
| 5 | Biblioteca › Mis playlists › «Nueva playlist…», luego añadir canciones desde Buscar con «Añadir a playlist…» | La playlist se crea y contiene las canciones; aparece en music.apple.com. | |
| 6 | Abrir la cola, reordenar dos pistas arrastrándolas y quitar una | El orden cambia en la cola y en la reproducción siguiente; la pista quitada no vuelve a sonar. | |
| 7 | Controles multimedia de GNOME (panel de sistema o teclas multimedia) | Muestran título, artista y carátula; play/pausa, siguiente y anterior funcionan. | |
| 8 | Cerrar la ventana mientras suena | La ventana se cierra y el audio se detiene en menos de 2 s; el proceso termina (`pgrep atemusic` vacío). | |
| 9 | Medición de 10 min: `cd /tmp && /ruta/a/target/release/atemusic --measure 600`, reproducir una playlist durante el tiempo | Termina a los 600 s, escribe `measure.csv` en el directorio de trabajo e imprime RSS máximo y CPU media. Objetivos (diseño §2): proceso completo ≤ 110 MiB reproduciendo; nuestro código ≤ 30 MiB sin CDM. Anota los valores en los hallazgos. | |
