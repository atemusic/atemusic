# Emisoras («Crear emisora») — lista de pruebas manuales

Pruebas que requieren la app con sonido, una sesión gráfica y tu cuenta de Apple Music con
suscripción. Prueba con el binario instalado (`~/.local/bin/atemusic`) y marca cada casilla cuando el
resultado coincida con el esperado. Si algo no coincide, anota qué ves en la línea «Notas» del final.

**Estado: pendiente de prueba por el usuario.** Ninguna casilla se ha probado todavía.

## 1. Crear emisora desde una canción

- [ ] **Desde una canción.** En la biblioteca o en un álbum, pulsa «…» (o clic derecho) sobre una
  canción y elige «Crear emisora».
  **Resultado esperado:** la cola se sustituye por la emisora y empieza a sonar en pocos segundos. La
  emisora suena con canciones similares a la elegida; la canción elegida puede no sonar (la semilla
  no se antepone).

## 2. Crear emisora desde un artista

- [ ] **Buscar y crear desde artista.** Busca un artista, abre su ficha o su fila en el buscador,
  pulsa «…» (o clic derecho) y elige «Crear emisora».
  **Resultado esperado:** la cola se sustituye por la emisora del artista y empieza a sonar. Las
  canciones son de temas similares o del propio artista.

## 3. Crear emisora desde un álbum

- [ ] **Desde un álbum.** Pulsa «…» (o clic derecho) sobre un álbum y elige «Crear emisora».
  **Resultado esperado:** suena una emisora que parte de la primera canción del álbum. La cola se
  sustituye por la emisora. No aparece ningún error.

## 4. Sonido inmediato y relleno de la cola

- [ ] **Sustituye la cola.** Con una cola previa con varias canciones, crea una emisora.
  **Resultado esperado:** la cola anterior desaparece y la cola contiene solo la emisora, que suena de
  inmediato.
- [ ] **Saltar rápido hasta el final de la cola.** Con la emisora sonando, pulsa «Siguiente» varias
  veces seguidas hasta llegar al final de la cola.
  **Resultado esperado:** la emisora sigue activa, se piden más canciones y suena la primera canción
  nueva (no vuelve a la canción 1).
- [ ] **30+ minutos sin que se acabe.** Deja la emisora sonando 30 minutos o más, sin tocar nada.
  **Resultado esperado:** la música no se para. La cola se rellena sola (lotes de 2 canciones cuando
  quedan 3 o menos), y nunca se queda vacía. No hace falta reiniciar la app.

## 5. Lo que desactiva la emisora

- [ ] **Lanzar otro álbum.** Con la emisora sonando, pulsa Reproducir sobre otro álbum.
  **Resultado esperado:** suena el álbum y la cola deja de rellenarse con la emisora. Al terminar el
  álbum no se añaden canciones de la emisora.
- [ ] **Lanzar un álbum que contenga una canción de la emisora.** Con la emisora sonando, reproduce un
  álbum que incluya una canción ya servida por la emisora.
  **Resultado esperado:** suena el álbum y la emisora deja de rellenar la cola.
- [ ] **Lanzar una playlist.** Con la emisora sonando, reproduce una playlist.
  **Resultado esperado:** suena la playlist y la emisora deja de rellenar la cola.
- [ ] **Añadir al final no la desactiva.** Con la emisora sonando, elige «Añadir al final» sobre una
  canción.
  **Resultado esperado:** la canción se añade al final de la cola y la emisora sigue rellenándola.
- [ ] **Reproducir a continuación no la desactiva.** Con la emisora sonando, elige «Reproducir a
  continuación» sobre una canción.
  **Resultado esperado:** la canción suena después de la actual y la emisora sigue rellenando la cola.

## 6. Stations en Home y en Recientes

- [ ] **Doble clic en Home.** Ve a la Home y localiza una tarjeta de emisora.
  **Resultado esperado:** la tarjeta se muestra; al hacer doble clic suena la misma emisora, con la
  cola sustituida.
- [ ] **Menú «Reproducir emisora» en Home.** Pulsa clic derecho (o «…») sobre la tarjeta de emisora de
  Home y elige «Reproducir emisora».
  **Resultado esperado:** suena la emisora igual que con el doble clic.
- [ ] **Doble clic en Recientes.** Ve a «Recientes» y localiza una emisora.
  **Resultado esperado:** la emisora se muestra como tarjeta; al hacer doble clic suena la emisora.
- [ ] **Menú «Reproducir emisora» en Recientes.** Pulsa clic derecho (o «…») sobre la emisora de
  Recientes y elige «Reproducir emisora».
  **Resultado esperado:** suena la emisora igual que con el doble clic.
- [ ] **Radios en directo fuera.** Revisa Home y Recientes.
  **Resultado esperado:** las radios en directo de Apple Music (Apple Music 1, Hits, etc.) no aparecen
  como emisoras.

## 7. Fallos

- [ ] **Sin red al crear emisora.** Desactiva la red (Wi-Fi o `nmcli networking off`), con una cola
  sonando, y pulsa «Crear emisora» sobre una canción.
  **Resultado esperado:** aparece un aviso (toast) de error. La cola actual queda intacta y sigue
  sonando lo que sonaba. Vuelve a activar la red al terminar.
- [ ] **Fallo del primer lote.** Si puedes provocar un fallo al pedir el primer lote de canciones de la
  emisora (p. ej. cortando la red justo después de pulsar «Crear emisora»), comprueba qué ves.
  **Resultado esperado:** aparece el aviso de error y la cola que estaba sonando no se toca.

## 8. Cerrar y reabrir

- [ ] **Reabrir la app.** Con una emisora sonando o parada, cierra atemusic del todo (`pgrep atemusic`
  no devuelve nada), vuelve a abrirla y mira la cola y la barra.
  **Resultado esperado:** ninguna emisora está activa. La cola no contiene la emisora anterior ni se
  rellena sola. Para volver a escuchar la emisora, usa «Reproducir emisora» en Home o Recientes.

## Seguimientos

Pruebas de los seguimientos (etiqueta «Emisora», «Detener emisora», toast de fallo y umbral solo con
canciones de la emisora). Pendientes de prueba por el usuario.

- [ ] **Etiqueta al crear emisora.** Crea una emisora desde una canción.
  **Resultado esperado:** la cola muestra la etiqueta «Emisora: {nombre}» con el nombre de la emisora.
- [ ] **Etiqueta al lanzar otra cola.** Con la emisora sonando, lanza un álbum o una playlist.
  **Resultado esperado:** la etiqueta «Emisora: …» desaparece.
- [ ] **Detener emisora no corta la música.** Con la emisora sonando, pulsa «Detener emisora».
  **Resultado esperado:** la música sigue sonando sin cortarse, la cola no cambia (mismas canciones y
  mismo orden) y la emisora deja de pedir canciones nuevas al avanzar.
- [ ] **Relleno parado tras detener.** Tras pulsar «Detener emisora», avanza hasta el final de la cola.
  **Resultado esperado:** no se añaden canciones de la emisora (el relleno ha dejado de pedir lotes).
- [ ] **Toast único sin red.** Con la emisora sonando, corta la red (Wi-Fi o `nmcli networking off`) y
  avanza hasta que el relleno falle.
  **Resultado esperado:** aparece un único toast «No se pudo ampliar la emisora» (no uno por canción).
- [ ] **Vuelve a avisar tras recuperar la red.** Con el toast ya mostrado, restaura la red, deja que se
  rellene un lote correctamente y después corta la red de nuevo hasta que vuelva a fallar.
  **Resultado esperado:** aparece otra vez el toast «No se pudo ampliar la emisora».
- [ ] **Añadir 12 canciones no frena el relleno.** Con la emisora sonando, añade unas 12 canciones a la
  cola desde el menú «…» (p. ej. «Añadir al final»).
  **Resultado esperado:** la emisora sigue pidiendo lotes y la cola se rellena con canciones de la
  emisora cuando quedan pocas de la emisora (no espera a agotar las 12 añadidas).
- [ ] **Nombre desde una station de Home.** Ve a Home, reproduce o usa «Reproducir emisora» sobre una
  station y luego crea una emisora desde una canción (o desde un artista) desde esa station.
  **Resultado esperado:** la etiqueta muestra el nombre de la nueva emisora («Emisora: {nombre}»).

## Notas

Anota aquí lo que no coincida con lo esperado, con el paso y, si aplica, la hora de la prueba:

-
