# Control de volumen fino — diseño

## Intención
Ajustar el volumen con más precisión. Con la barra se pone el volumen más o menos donde se quiere,
y con los botones − y + se afina en pasos del 1 %. Además, el % actual se ve siempre.

## Diseño elegido (opción B de la maqueta)
Grupo de volumen en la parte derecha de `player_bar`:

```
                 72%        ← caption, dim-label, numeric, alineado a la derecha del grupo
 🔊  (−) ━━━━━━━●──── (+)   ☰
```

- Un `gtk::Box` vertical contiene, arriba, la etiqueta `%` (`halign End`) y, abajo, una fila horizontal
  `[−] [Scale] [+]` (espaciado 6).
- `−` y `+`: botones pequeños circulares (`list-remove-symbolic` / `list-add-symbolic`, clases
  `flat` + `circular`, con un borde fino vía CSS si hace falta), tooltips «Bajar volumen» / «Subir volumen».
- `Scale`: ancho 120 px (antes 90) y paso de 0.01 (antes 0.05), así que arrastrar también va de 1 en 1 %.
- Etiqueta `%`: clases `caption`, `dim-label`, `numeric`, con el formato `"{n}%"`, donde
  `n = round(volume·100)`. Se refresca en `render()` y al mover la barra.
- Se mantienen el icono de altavoz a la izquierda y el botón de cola a la derecha.
- Etiqueta de tiempo (`time`): siempre en una sola línea (`set_wrap(false)`, `set_single_line_mode(true)`,
  sin ellipsize). Así no puede partirse al estrechar la barra.

## Lógica
- `PlayerVm::volume_step(delta_pct: i32) -> Command` toma `round(volume·100) + delta`, lo limita a
  0..=100 y envía `SetVolume(n/100)`. Partir del valor redondeado evita la deriva de los float.
- Los botones envían el comando, y el refresco de la barra y del % llega con el eco
  `Event::Volume`, igual que ahora.

## Approaches
- **A:** botones planos cuadrados, barra de 90 px, % encima del extremo de la barra.
- **B (elegida):** botones circulares finos, barra de 120 px, % encima del grupo.

## Fuera de alcance
Atajos de teclado y rueda del ratón para el volumen.

## Tests
Unitarios de `volume_step`: 72 % +1 → 0.73; 100 % +1 → 1.0; 0 % −1 → 0.0; 0.725 −1 → 0.72.
