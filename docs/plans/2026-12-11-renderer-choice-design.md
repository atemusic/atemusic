# Elección de renderer (GPU / Cairo) — diseño

Fecha: 2026-12-11. Aprobado por el usuario en la conversación.

## Intención y porqué

Medición del 2026-12-11 (binario release, 40 s en reposo): con el renderer por defecto (GPU) el RSS
es 375 MiB y con `GSK_RENDERER=cairo` 215 MiB (RssFile 198 → 86 MiB: libLLVM y libnvidia-glcore).
El usuario quiere poder probar Cairo y volver a GPU desde la propia app, sin tocar variables de
entorno, para decidir después si cambia el valor por defecto.

## Objetivos

- Entrada «Renderizado» en el menú de la cuenta (junto a «Idioma») con un diálogo de dos opciones:
  «GPU (predeterminado)» y «Cairo (menos memoria)».
- Elección persistida y aplicada al reiniciar.

## No objetivos

- Sin opción «Automático».
- No se cambia el valor por defecto (sigue siendo GPU = no tocar nada).
- No se mide ni se optimiza el rendimiento gráfico de Cairo.

## Diseño

- Patrón idéntico al de idioma: `renderer_store.rs` (análogo a `language_store.rs`) con fichero
  `renderer` en `data_dir`; `views/renderer.rs` (análogo a `views/language.rs`) con un
  `adw::AlertDialog` de dos `CheckButton`; entrada nueva en el menú de `views/sidebar.rs` y
  conexión en `views/profile.rs`.
- Fichero ausente, ilegible o con valor desconocido → GPU.
- Escribir con el mismo escritor atómico que el idioma (reutilizarlo, no duplicarlo).
- Aplicación en `main()` antes de `RelmApp::new` (y por tanto antes de iniciar GTK): si la elección
  es Cairo y `GSK_RENDERER` **no** está definida en el entorno, `set_var("GSK_RENDERER", "cairo")`.
  Con GPU no se toca el entorno. Si `GSK_RENDERER` ya está definida, manda el entorno.
- Tras aplicar: toast «El renderizado se aplicará al reiniciar atemusic» (clave i18n nueva).
- Textos en los seis idiomas (es, en, fr, de, pt, ru); el test `i18n_ids` debe seguir pasando.

## Aproximaciones consideradas

1. **Copiar el patrón de idioma** (elegida): mínimo, coherente, testeable.
2. Un `settings.json` general de preferencias: estructura nueva para una sola preferencia.
3. Solo documentar la variable de entorno: no cumple lo pedido.

## Lo que queda al implementador

Nombres exactos de las claves i18n y de las funciones; reutilizar o extraer el escritor atómico de
`language_store`; ubicación exacta del `set_var` respecto a `i18n::init`.
