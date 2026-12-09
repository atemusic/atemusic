# Bandeja del sistema — checklist de comprobación manual

Requiere sesión gráfica real (la bandeja no se prueba bajo Broadway). Build con la rama `feat/tray`.

## (a) KDE Plasma, o GNOME con la extensión AppIndicator
- [ ] Aparece el icono de atemusic en la bandeja.
- [ ] Reproducir una pista y cerrar la ventana: la música sigue sonando y MPRIS responde (`playerctl status`, teclas multimedia).
- [ ] Clic izquierdo en el icono alterna mostrar/ocultar la ventana.
- [ ] El menú muestra «título — artista» de la pista actual y se actualiza al cambiar de pista (también con `&` o `_` en el título, mostrados literales).
- [ ] Sin pista no aparecen la entrada de pista ni Pausar/Reproducir.
- [ ] «Pausar»/«Reproducir» funciona y la etiqueta cambia con el estado.
- [ ] «Mostrar» trae la ventana al frente.
- [ ] «Cerrar» apaga la app de forma ordenada (el progreso de la pista queda guardado; MPRIS desaparece del bus).

## (b) Versión nueva (simulada)
- [ ] Con una versión más nueva disponible aparece «Actualizar» en el menú (y desaparece si deja de haberla).
- [ ] Pulsarla muestra la ventana (aunque estuviera oculta) y abre el mismo diálogo que el botón de la barra lateral; **no instala sola** hasta que el usuario confirma.

## (c) GNOME sin extensión AppIndicator (sin watcher SNI)
- [ ] No hay icono; cerrar la ventana cierra la app (no queda oculta ni sonando).

## (d) El watcher desaparece con la ventana oculta
- [ ] Con la ventana oculta en la bandeja, desactivar la extensión / reiniciar el panel: la ventana reaparece.
- [ ] Mientras no haya watcher, cerrar la ventana cierra la app.
- [ ] Si el watcher vuelve (reiniciar el shell), el icono reaparece y cerrar vuelve a ocultar.
