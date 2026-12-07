# Persistir el volumen entre ejecuciones — diseño

## Intención
Hoy el volumen arranca siempre al 100 % (`PipeWireOutput` y el slider empiezan en 1.0). Si el usuario lo baja al 10 % y cierra la app, al volver debe seguir al 10 %.

## Objetivos / no-objetivos
- Objetivo: recordar el volumen interno de la app entre ejecuciones.
- No-objetivo: otras preferencias (shuffle, repeat), volumen del sistema, un sistema de configuración general.
- Anti-objetivo: escribir en disco en cada paso del arrastre del slider, o bloquear el hilo de GTK.

## Enfoques
1. **Fichero `volume` en `~/.local/share/atemusic/`** (elegido): mismo patrón que `storefront`; mínimo.
2. GSettings / TOML de configuración: desproporcionado para un valor.
3. Guardar solo al salir: se pierde si la app se cierra de golpe.

## Diseño
- Módulo pequeño en `crates/app` con `load(path) -> Option<f32>` y `save(path, f32)`. Texto plano; ausente, ilegible, no numérico o NaN → `None` (arranque al 100 %); valores fuera de rango se limitan a 0..=1.
- `Services::bootstrap` (`runtime.rs`): tras `Engine::spawn`, si hay volumen guardado, `send(Command::SetVolume(v))`. El slider se sincroniza solo por el estado/eco del motor (`PlayerVm`), sin tocar la vista.
- `app.rs`, en el reenvío de eventos del motor: ante `Event::Volume(v)`, si difiere del último guardado, escribir el fichero fuera del hilo de GTK (p. ej. `rt.spawn_blocking` o un hilo corto). Escritura atómica (temporal + rename) para no dejar el fichero a medias.
- Fallos de E/S: se ignoran en silencio (como `storefront`); nunca rompen la reproducción.

## Pruebas
Unitarias del módulo: ida y vuelta, fichero ausente, basura, NaN, fuera de rango, creación del directorio.

## A cargo del constructor
Nombre del módulo, mecanismo exacto de hilo, y cómo cablear el valor inicial sin sobrescribirlo antes de que llegue el primer `Event::Volume`.
