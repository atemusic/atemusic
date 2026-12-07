# Idiomas (i18n) — lista de pruebas manuales

Pruebas que requieren la app con una sesión gráfica y tu cuenta de Apple Music. Prueba con el binario
instalado (`~/.local/bin/atemusic`). Para cada idioma, elígelo en el menú del perfil → «Idioma»,
reinicia atemusic y recorre las pantallas. Marca cada casilla cuando el resultado coincida con el
esperado. Si algo no coincide, anota qué ves en la línea «Notas» del final.

**Estado: pendiente de prueba por el usuario.** Ninguna casilla se ha probado todavía.

## 0. Selector de idioma

- [ ] **Elegir idioma.** Menú del perfil → «Idioma»: aparecen Automático y los seis idiomas con su
  nombre propio (English, Español, Français, Deutsch, Русский, Português). Elige uno y pulsa
  «Aplicar». **Resultado esperado:** un aviso dice que el idioma cambiará al reiniciar; tras
  reiniciar, toda la interfaz está en ese idioma.
- [ ] **Automático.** Elige «Automático», reinicia: se usa el idioma de la cuenta de Apple (o el de
  Linux si aún no hay cuenta, o inglés si no es uno de los seis).

## 1. Revisión por idioma

Repite esta sección para **fr, de, ru, pt, en y es**. En cada pantalla comprueba que **no hay textos
en español** (salvo en `es`), **ni textos cortados o desbordados** en botones, pestañas, barra lateral
y reproductor, y que los plurales son correctos (en ruso prueba 1, 2, 5, 11 y 21 canciones).

- [ ] **Inicio.** Barra lateral (Inicio/Apple Music, Buscar, Biblioteca, Playlists, Podcasts, Radio),
  «Reproducido recientemente» y «Añadido recientemente».
- [ ] **Biblioteca.** Álbumes, Artistas, Canciones, Géneros, Playlists; botón de actualizar; estados
  vacíos.
- [ ] **Buscar.** Cuadro de búsqueda, «Buscando…», «Mejores resultados», «Ver todas/Ver menos», sin
  resultados.
- [ ] **Álbum.** Contador de canciones, botones de reproducir y aleatorio, menú «…» (reproducir a
  continuación, al final, añadir a la biblioteca, a playlist, ir al álbum/artista, crear emisora) y
  sus avisos.
- [ ] **Cola.** Título, cola vacía, quitar de la cola, «Detener emisora» con una emisora activa.
- [ ] **Reproductor.** Tooltips (anterior, pausa/reproducir, siguiente, volumen, posición, cola),
  «Nada en reproducción», «En directo».
- [ ] **Podcasts.** Buscar, suscribirse/anular, filtros (Todos/No escuchados), duraciones,
  «quedan N min», fechas (mes abreviado y orden día/mes), marcar como escuchado.
- [ ] **Radios.** Buscar emisoras, añadir URL, favoritas, errores de formato.
- [ ] **Perfil.** Menú con Idioma y Cerrar sesión; diálogo de idioma.
- [ ] **Login en el navegador.** Con la sesión cerrada, «Iniciar sesión con el navegador»: la página
  del navegador sale en el idioma elegido (título, botón, mensajes) y, tras entrar, «Ya puedes cerrar
  esta pestaña».
- [ ] **Un error (sin red).** Desactiva la red y reinicia o busca: el mensaje de error está en el
  idioma elegido, con el detalle técnico en inglés entre paréntesis.

## 2. Escritorio

- [ ] **`.desktop`.** Con el entorno en cada idioma, el lanzador muestra el nombre genérico y el
  comentario traducidos.

## Notas

(anota aquí lo que no coincida: idioma, pantalla y texto)
