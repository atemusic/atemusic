# Radio online — lista de pruebas manuales

Pruebas que requieren la app con sonido, una sesión gráfica y tu cuenta. Prueba con el binario
instalado (`~/.local/bin/atemusic`) y marca cada casilla cuando el resultado coincida con el esperado.
Si algo no coincide, anota qué ves en la línea «Notas» del final.

Las emisoras de ejemplo son Nectarine (MP3, `http://nectarine.from-de.com/necta192`), Streaming
Soundtracks (lista `.pls`) y SpriteLayer (videojuegos). Si alguna no está disponible en ese momento,
usa otra de la misma categoría y anótalo.

## Antes de empezar

- [ ] **Copia de seguridad de la base de radios (si existe).** Cierra atemusic y ejecuta
  `cp -a ~/.local/share/atemusic/radios.db* /tmp/`.
  **Resultado esperado:** existe `/tmp/radios.db` (y los ficheros `-wal`/`-shm` si los hay), o el
  `cp` avisa de que no hay nada que copiar.
- [ ] **Estado previo.** Abre la página Radio y anota qué emisoras tienes en favoritas.
  **Resultado esperado:** ves la lista actual (puede incluir restos de pruebas anteriores; se
  limpian en la última sección).

## 1. Escuchar tres emisoras

- [ ] **Nectarine (MP3).** En la página Radio, escribe «nectarine» en Buscar emisoras.
  **Resultado esperado:** aparece Nectarine con su carátula (o el icono genérico si no tiene logo) y
  la línea «MP3 192» bajo el nombre.
- [ ] **Reproducir Nectarine.** Pulsa la tarjeta.
  **Resultado esperado:** empieza a sonar en pocos segundos, sin errores. La barra inferior muestra
  Nectarine como artista, «En directo» en lugar del tiempo y no tiene barra de avance.
- [ ] **Streaming Soundtracks (lista `.pls`).** Busca «streaming soundtracks» y pulsa su tarjeta.
  **Resultado esperado:** suena en pocos segundos (la app sigue la lista `.pls` sin que tú hagas nada).
- [ ] **Radio de videojuegos.** Busca «spritelayer» y pulsa su tarjeta.
  **Resultado esperado:** suena en pocos segundos; la barra muestra «En directo».

## 2. Título de la canción, barra, cola y GNOME

- [ ] **Título desde la primera canción.** Pon una emisora que envíe título (Nectarine, por ejemplo)
  y mira la barra justo al empezar, sin esperar a un cambio de canción.
  **Resultado esperado:** la barra muestra el título de la canción que suena (no solo el nombre de la
  emisora), con el nombre de la emisora como artista. Si la emisora no envía título, muestra su nombre.
- [ ] **Cambio de canción.** Espera a que la emisora cambie de canción.
  **Resultado esperado:** el título de la barra se actualiza al de la nueva canción.
- [ ] **Barra sin avance.** Pasa el ratón por la barra y prueba a pulsar sobre la zona de progreso.
  **Resultado esperado:** no hay barra de avance que mover; el sonido no salta ni se reinicia.
- [ ] **Cola.** Abre la cola de reproducción mientras suena la emisora.
  **Resultado esperado:** la cola tiene solo esa emisora. Su fila muestra el título de la canción
  actual y, en la línea secundaria, «Nectarine · En directo» (o el nombre de la emisora y «En directo»).
- [ ] **Controles de GNOME.** Abre el panel de sistema (o usa las teclas multimedia) con la emisora
  sonando.
  **Resultado esperado:** muestran el título de la canción, el nombre de la emisora como artista y el
  logo de la emisora como carátula. No aparece duración ni barra de avance.
- [ ] **Pulsar otra emisora sustituye la cola.** Con Nectarine sonando, pulsa Streaming Soundtracks.
  **Resultado esperado:** suena Streaming Soundtracks y la cola contiene solo esa emisora.

## 3. Pausa, reanudar y directo

- [ ] **Pausa corta.** Pausa la emisora, espera unos 10 segundos y reanuda.
  **Resultado esperado:** vuelve a sonar en pocos segundos, en directo (no suena lo que se emitió
  durante la pausa). «En directo» sigue en la barra.
- [ ] **Pausa larga.** Pausa Nectarine durante 5 minutos o más y reanuda.
  **Resultado esperado:** vuelve a sonar en directo, en pocos segundos, con la canción que está sonando
  en ese momento. No hay error ni hace falta reiniciar la app.
- [ ] **Sin avance ni retroceso.** Con la emisora sonando, usa los controles de avance y retroceso (de
  la barra o de GNOME).
  **Resultado esperado:** no pasa nada, o solo vuelve a directo; el sonido no salta ni se queda mudo.

## 4. Cortar la red

- [ ] **Cortar la red.** Con la emisora sonando, desactiva la red (Wi-Fi o `nmcli networking off`) y
  espera unos 20 segundos.
  **Resultado esperado:** el sonido se corta. La app no se cierra ni se queda bloqueada.
- [ ] **Volver a conectar.** Vuelve a activar la red.
  **Resultado esperado:** la emisora vuelve a sonar en directo en pocos segundos, sin que tengas que
  pulsar nada.
- [ ] **Red que no vuelve.** Si la red tarda mucho en volver (o no vuelve), comprueba qué ves.
  **Resultado esperado:** la app reintenta unas veces y después muestra un aviso. No se queda muda sin
  decir nada.

## 5. Añadir por URL

- [ ] **Diálogo.** En la página Radio, pulsa «Añadir URL».
  **Resultado esperado:** se abre el diálogo «Añadir URL» con los campos «Nombre» y «URL». El botón
  «Añadir» está desactivado hasta que ambos campos tienen texto.
- [ ] **URL buena.** Escribe el nombre «Nectarine» y la URL `http://nectarine.from-de.com/necta192`,
  y pulsa «Añadir».
  **Resultado esperado:** aparece el aviso «Emisora añadida», el diálogo se cierra y la emisora aparece
  en la rejilla de favoritas.
- [ ] **Lista `.m3u8` (HLS, no soportado).** Abre «Añadir URL», escribe un nombre y una URL `.m3u8`
  (cualquiera que conozcas) y pulsa «Añadir».
  **Resultado esperado:** el diálogo no se cierra y muestra el error «Formato no soportado». Se conservan
  el nombre y la URL escritos. La emisora no se guarda en favoritas. Cancela el diálogo.
- [ ] **Página que no es audio (opcional).** Añade una URL de una página web normal (p. ej.
  `https://example.com`).
  **Resultado esperado:** el diálogo muestra «La URL no es una emisora de audio» y no guarda nada.

## 6. Favoritas en la página Radio

- [ ] **Marcar.** Busca «nectarine», haz clic derecho (o pulsación larga) sobre su tarjeta y elige
  «Añadir a favoritas». Vuelve a abrir el menú de la misma tarjeta.
  **Resultado esperado:** el menú ofrece «Reproducir» y, en el segundo intento, «Quitar de favoritas».
  Al borrar el campo de búsqueda, Nectarine aparece en la rejilla de favoritas.
- [ ] **Quitar.** Clic derecho sobre Nectarine en favoritas y elige «Quitar de favoritas».
  **Resultado esperado:** la tarjeta desaparece de la rejilla de favoritas.
- [ ] **Volver a marcar.** Vuelve a añadir Nectarine a favoritas.
  **Resultado esperado:** aparece en la rejilla de favoritas.
- [ ] **Reabrir la app.** Cierra atemusic del todo (`pgrep atemusic` no devuelve nada), vuelve a abrirla
  y ve a Radio con el campo de búsqueda vacío.
  **Resultado esperado:** Nectarine y la emisora añadida por URL siguen en favoritas.

## 7. Buscador general: radios

- [ ] **Sección Radios.** En el buscador (campo «Buscar» de la barra lateral), escribe «nectarine».
  **Resultado esperado:** aparece la sección «Radios» con la fila de Nectarine, su carátula (o el
  icono genérico) y el subtítulo «Radio · MP3 192». Hay un botón «Ver todas» si hay más resultados.
- [ ] **Reproducir desde el buscador.** Haz doble clic en la fila de Nectarine.
  **Resultado esperado:** suena en directo, con la misma barra y cola que en la página Radio.
- [ ] **Menú «…» de una radio.** Pulsa «…» en la fila de Nectarine.
  **Resultado esperado:** el menú ofrece «Reproducir» y «Añadir a favoritas» (o «Quitar de favoritas» si
  ya lo es).
- [ ] **Añadir a favoritas desde el buscador.** Elige «Añadir a favoritas» (si Nectarine no lo es ya).
  **Resultado esperado:** aparece el aviso «Añadida a favoritas». Al volver a abrir «…» en la misma fila,
  la opción dice «Quitar de favoritas». Y en la página Radio, Nectarine está en favoritas.
- [ ] **Quitar desde el buscador.** Abre «…» otra vez y elige «Quitar de favoritas».
  **Resultado esperado:** aparece «Quitada de favoritas» y la opción vuelve a decir «Añadir a favoritas».
  Vuelve a añadirla al final de la prueba si la quieres conservar.

## 8. Buscador general: podcasts

- [ ] **Sección Podcasts.** En el buscador, escribe «la ruina».
  **Resultado esperado:** aparece la sección «Podcasts» con la fila de «La Ruina» y el subtítulo
  «Podcast · autor». La fila muestra la carátula del programa (o el icono genérico si no tiene).
- [ ] **Abrir la ficha.** Haz clic (una vez) en la fila de «La Ruina».
  **Resultado esperado:** se abre la ficha del programa.
- [ ] **Menú «…» de un podcast.** Pulsa «…» en la fila de «La Ruina» en el buscador.
  **Resultado esperado:** el menú ofrece «Suscribirse» (o «Cancelar suscripción» si ya lo estás),
  «Ir al podcast» y «Reproducir el último episodio».
- [ ] **Suscribirse desde el menú.** Elige «Suscribirse».
  **Resultado esperado:** aparece el aviso «Suscrito». Al volver a abrir «…», la opción dice
  «Cancelar suscripción». El programa aparece en la rejilla de Podcasts.
- [ ] **Ir al podcast.** Abre «…» y elige «Ir al podcast».
  **Resultado esperado:** se abre la ficha de «La Ruina».
- [ ] **Reproducir el último episodio.** Abre «…» y elige «Reproducir el último episodio».
  **Resultado esperado:** empieza a sonar el episodio más reciente del programa (o retoma donde lo
  dejaste si ya lo habías empezado). La cola contiene solo ese episodio, y la barra muestra el tiempo
  transcurrido y total, no «En directo».
- [ ] **Cancelar la suscripción (opcional).** Abre «…» y elige «Cancelar suscripción».
  **Resultado esperado:** aparece «Suscripción cancelada» y el programa deja de aparecer en Podcasts.
  Vuelve a suscribirte si lo quieres conservar.
- [ ] **Estado vacío.** Borra el texto del buscador.
  **Resultado esperado:** el estado vacío dice «Buscar», no «Buscar en Apple Music».

## 9. Memoria (RAM) con la radio

Con Nectarine sonando, en una terminal:

- [ ] **Medición de 30 minutos.** Ejecuta `cd /tmp && ~/.local/bin/atemusic --measure 1800`, deja
  Nectarine sonando durante todo el tiempo y no cierres la app antes.
  **Resultado esperado:** la app termina sola a los 1800 s, escribe `/tmp/measure.csv` e imprime el
  RSS máximo y la CPU media.
  **Objetivo:** la columna de RSS de `/tmp/measure.csv` se queda plana (no sube de forma sostenida con
  el tiempo). Nuestro código, sin el CDM de Widevine, usa **≤ 30 MiB** de RSS; anota ambas cifras si las
  ves. Anota los valores en «Notas».

## 10. Volver a la música y a los podcasts

- [ ] **Música tras la radio.** Con la radio parada, reproduce un álbum o una playlist de Apple Music.
  **Resultado esperado:** la música suena igual que antes: sin cortes, con gapless entre pistas, y la
  barra muestra título, artista y carátula. La barra muestra el tiempo y se puede avanzar (no aparece
  «En directo»).
- [ ] **Controles de GNOME con música.** Con música sonando, usa los controles de GNOME.
  **Resultado esperado:** muestran los datos de la canción (no los de una emisora).
- [ ] **Podcast tras la radio.** Reproduce un episodio de un programa suscrito.
  **Resultado esperado:** suena desde el punto guardado, la barra muestra tiempo y carátula, y el
  avance y el retroceso funcionan.

## 11. Limpieza (opcional)

Las pruebas dejaron `~/.local/share/atemusic/radios.db` con Nectarine sin marcar como favorita.

- [ ] **Borrar la base de radios de pruebas.** Si no quieres conservar las emisoras de prueba (también
  la añadida por URL), cierra atemusic y ejecuta `rm ~/.local/share/atemusic/radios.db*`.
  **Resultado esperado:** al volver a abrir Radio, las favoritas están vacías (o solo las que hayas
  añadido después). Si quieres conservarlas, no hagas nada.

## Notas

Anota aquí lo que no coincida con lo esperado, con el paso y, si aplica, la cifra de RAM:

-
