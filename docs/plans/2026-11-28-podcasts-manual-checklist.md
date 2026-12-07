# Podcasts — lista de pruebas manuales

Pruebas que requieren la app con sonido, una sesión gráfica y tu cuenta. Prueba con el binario
instalado (`~/.local/bin/atemusic`, ver la tarea de empaquetado) y marca cada casilla cuando el
resultado coincida con el esperado. Si algo no coincide, anota qué ves en la línea «Notas» del paso.

## Antes de empezar

- [ ] **Copia de seguridad de la base de datos.** Cierra atemusic y ejecuta
  `cp -a ~/.local/share/atemusic/podcasts.db* /tmp/`.
  **Resultado esperado:** existe `/tmp/podcasts.db` (y los ficheros `-wal`/`-shm` si los hay).
  Así puedes volver al estado anterior si algo sale mal.
- [ ] **Estado previo.** Antes de probar, anota qué programas tienes suscritos en Podcasts.
  **Resultado esperado:** ves la lista actual (puede incluir restos de pruebas anteriores; se
  limpian en la última sección).

## 1. Buscar y suscribirse

- [ ] **Buscar.** En la sección Podcasts, escribe «la ruina» en Buscar podcasts.
  **Resultado esperado:** aparecen resultados con carátula y autor tras una breve pausa al escribir.
- [ ] **Abrir la ficha.** Pulsa un resultado.
  **Resultado esperado:** se abre la ficha con carátula, título, autor, descripción plegable
  («Más» / «Menos») y el botón «Suscribirse».
- [ ] **Suscribirse.** Pulsa «Suscribirse».
  **Resultado esperado:** el botón pasa a «Suscrito ✓» y la app vuelve a la rejilla de Podcasts, donde
  aparece el programa. Con el cuadro de búsqueda vacío, la rejilla muestra solo los suscritos.
- [ ] **Persistencia.** Cierra y reabre la app y vuelve a Podcasts.
  **Resultado esperado:** el programa sigue suscrito.

## 2. Escuchar un episodio de un programa con rastreadores

Elige un programa cuyos enlaces de episodio pasen por rastreadores (p. ej. iVoox o Podtrac).

- [ ] **Reproducir.** En la ficha, pulsa un episodio.
  **Resultado esperado:** empieza a sonar en pocos segundos; la barra muestra el título del episodio
  y el tiempo transcurrido / total. No aparece ningún error.
- [ ] **Avanzar y retroceder.** Con el episodio sonando, usa el control de avance y retroceso de la barra
  (o las flechas de la barra de progreso) para saltar hacia delante y hacia atrás.
  **Resultado esperado:** el audio salta a la nueva posición y sigue sonando sin silencios largos ni
  repetir el inicio; el tiempo mostrado cambia en consecuencia.
- [ ] **Pausar.** Pulsa pausa.
  **Resultado esperado:** el sonido se detiene y el tiempo deja de avanzar.

## 3. Pausar, cerrar, reabrir y retomar

- [ ] **Cerrar con pausa.** Con el episodio pausado a mitad, cierra la ventana.
  **Resultado esperado:** la app se cierra sin errores; `pgrep atemusic` no devuelve nada.
- [ ] **Reabrir y retomar.** Abre atemusic, ve a Podcasts, abre el programa y reproduce el mismo episodio.
  **Resultado esperado:** el episodio empieza en el punto donde lo dejaste (± unos segundos), no al
  principio.

## 4. Episodio que termina y siguiente no escuchado

- [ ] **Terminar un episodio.** Escucha un episodio corto, o avanza hasta el último minuto, hasta que
  termine.
  **Resultado esperado:** al acabar, el episodio se marca como escuchado y empieza a sonar el
  siguiente episodio no escuchado de la cola; no se reproducen los ya escuchados.
- [ ] **Marcado al terminar.** Abre la ficha del programa con el filtro «No escuchados» activo.
  **Resultado esperado:** el episodio terminado ya no aparece en la lista.

## 5. Marcar como escuchado o no escuchado a mano

- [ ] **Menú contextual.** Haz clic derecho sobre un episodio de la ficha (o pulsación larga).
  **Resultado esperado:** sale un menú junto a la fila pulsada con «Reproducir» y
  «Marcar como escuchado» (o «Marcar como no escuchado» si ya lo está).
- [ ] **Marcar como escuchado.** Elige «Marcar como escuchado».
  **Resultado esperado:** con el filtro «No escuchados» el episodio desaparece; con el filtro «Todos»
  aparece atenuado.
- [ ] **Marcar como no escuchado.** Vuelve a abrir el menú del mismo episodio y elige
  «Marcar como no escuchado».
  **Resultado esperado:** el episodio vuelve a aparecer en «No escuchados» sin atenuar.

## 6. Un episodio empezado

- [ ] **Indicación de tiempo restante.** Reproduce un episodio unos segundos, pausa y vuelve a la ficha.
  **Resultado esperado:** la fila muestra «quedan N min» (N se redondea hacia arriba y nunca es 0).

## 7. Controles de GNOME con un episodio

- [ ] **Controles de GNOME.** Con un episodio sonando, abre el panel de sistema (o usa las teclas
  multimedia) y mira los controles.
  **Resultado esperado:** muestran el título del episodio, el nombre del programa y su carátula.
- [ ] **Pausa y reanudación desde GNOME.** Pulsa play/pausa desde esos controles.
  **Resultado esperado:** alterna la reproducción y la barra de atemusic se actualiza.

## 8. Carátula en barra, cola y GNOME

- [ ] **Carátula en la barra.** Reproduce un episodio.
  **Resultado esperado:** la barra inferior muestra la carátula del programa, no un hueco vacío.
- [ ] **Carátula en la cola.** Abre la cola de reproducción mientras suena el episodio.
  **Resultado esperado:** la fila del episodio actual muestra su carátula.
- [ ] **Carátula en GNOME.** (Ya comprobado en el punto 7.)
  **Resultado esperado:** la carátula del programa aparece también en los controles de GNOME.

## 9. Siguiente con un episodio a medias en la cola

- [ ] **Preparar la cola.** Reproduce el episodio A de un programa, escúchalo unos minutos (o pausa a
  mitad) y luego reproduce el episodio B.
  **Resultado esperado:** B suena; A queda en la cola con su posición guardada.
- [ ] **Pulsar «Siguiente».** Mientras suena B, pulsa «Siguiente».
  **Resultado esperado:** pasa al siguiente elemento de la cola sin romper la reproducción.
- [ ] **Volver a A.** Vuelve a reproducir A desde la cola o la ficha.
  **Resultado esperado:** A retoma donde lo dejaste (± unos segundos), no desde el principio.

## 10. Títulos con caracteres especiales

- [ ] **Títulos con «&».** Busca un programa o episodio cuyo título contenga «&» (p. ej. «Rock &
  Roll», o cualquier título que lo use).
  **Resultado esperado:** el «&» se ve tal cual en la búsqueda, la ficha, la barra y la cola; no aparecen
  textos como «&amp;» ni «&nbsp;».

## 11. Ficha con muchos episodios

- [ ] **Desplazamiento fluido.** Abre la ficha de un programa con cientos de episodios y desplázate
  arriba y abajo rápidamente.
  **Resultado esperado:** la lista se desplaza con fluidez, sin tirones ni pausas largas.
- [ ] **Menú junto a la fila.** Haz clic derecho en un episodio situado hacia la mitad o al final de la lista.
  **Resultado esperado:** el menú sale junto a la fila pulsada, no arriba de la ventana ni en otro sitio.

## 12. Volver a la música

- [ ] **Música tras podcasts.** Con un episodio sonando, reproduce un álbum o una playlist de Apple Music.
  **Resultado esperado:** la música suena igual que antes de los cambios: sin cortes, con gapless
  entre pistas y con la barra mostrando título, artista y carátula.
- [ ] **Controles de GNOME con música.** Con música sonando, usa los controles de GNOME.
  **Resultado esperado:** muestran los datos de la canción (no los de un episodio).

## 13. Memoria (RAM)

Con un episodio sonando, en una terminal:

- [ ] **Medición de 10 minutos.** Ejecuta `cd /tmp && ~/.local/bin/atemusic --measure 600`, reproduce un
  episodio durante todo el tiempo y no lo cierres antes.
  **Resultado esperado:** la app termina sola a los 600 s, escribe `/tmp/measure.csv` e imprime el RSS
  máximo y la CPU media.
  **Objetivo:** nuestro código, sin el CDM de Widevine, usa **≤ 30 MiB** de RSS (el proceso completo
  con el CDM puede superarlo; anota ambas cifras si las ves). Anota los valores en «Notas».

## 14. Deshacer los restos de pruebas anteriores

Las pruebas de la tarea de Broadway tocaron tu base de datos real. Revisa esto y deshaz lo que no
quieras conservar:

- [ ] **La Ruina suscrita.** Si «La Ruina» aparece en Podcasts y no la quieres, abre su ficha y pulsa
  «Suscrito ✓» para desuscribirla.
  **Resultado esperado:** vuelve a «Suscribirse» y el programa deja de aparecer en la rejilla de suscritos.
- [ ] **Episodio 333 marcado.** Si el episodio 333 de «La Ruina» aparece como escuchado y quieres
  escucharlo, abre el menú de la fila y elige «Marcar como no escuchado».
  **Resultado esperado:** vuelve a aparecer en el filtro «No escuchados».
- [ ] **Restaurar (opcional).** Si prefieres volver al estado exacto de antes, cierra atemusic y ejecuta
  `cp -a /tmp/podcasts.db* ~/.local/share/atemusic/`.
  **Resultado esperado:** la base de datos vuelve a la copia de seguridad.

## Notas

Anota aquí lo que no coincida con lo esperado, con el paso y, si aplica, la cifra de RAM:

-
