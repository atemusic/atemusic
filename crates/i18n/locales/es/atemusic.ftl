app-description = Reproductor nativo de Apple Music
test-songs = { $count ->
    [one] { $count } canción
   *[other] { $count } canciones
}

# --- Acciones (menú contextual y toasts)
action-play-next = Reproducir a continuación
action-enqueue = Añadir al final de la cola
action-add-to-library = Añadir a la biblioteca
action-in-library = En la biblioteca
action-add-to-playlist = Añadir a playlist…
action-go-to-album = Ir al álbum
action-go-to-artist = Ir al artista
action-create-station = Crear emisora
action-play-station = Reproducir emisora
action-station-empty = La emisora no tiene canciones reproducibles
action-station-not-found = No se encontró la emisora
action-album-not-found = No se encontró el álbum
action-artist-not-found = No se encontró el artista
action-no-playable = No hay canciones reproducibles
action-load-failed = No se pudieron cargar las canciones: { $detail }
action-queued-next = { $count ->
    [one] { $count } canción se reproducirá a continuación
   *[other] { $count } canciones se reproducirán a continuación
}
action-queued-end = { $count ->
    [one] { $count } canción añadida a la cola
   *[other] { $count } canciones añadidas a la cola
}

# --- Detalle
detail-songs = { $count ->
    [one] { $count } canción
   *[other] { $count } canciones
}
detail-albums = { $count ->
    [one] { $count } álbum
   *[other] { $count } álbumes
}
detail-added-to-library = Añadido a la biblioteca
detail-add-failed = No se pudo añadir a la biblioteca: { $detail }
error-session-expired = La sesión ha caducado. Vuelve a iniciar sesión.
error-offline = Sin conexión
library-offline-cached = Sin conexión: se muestran los datos guardados
home-recently-played = Escuchado recientemente
player-live = En directo
browse-no-results = Sin resultados
search-refresh-failed = No se pudo actualizar la búsqueda
podcast-feed-invalid = El feed del programa no es válido
podcast-search-failed = No se pudo buscar en el directorio de podcasts
podcast-refresh-failed = No se pudo actualizar «{ $show }»
podcast-duration-hm = { $h } h { $m }
podcast-duration-m = { $m } min
podcast-minutes-left = quedan { $m } min
radio-error-unsupported = Formato no soportado
radio-error-not-audio = La URL no es una emisora de audio
radio-error-add-failed = No se pudo añadir la emisora
radio-playback-cut = Se cortó la emisora
radio-playback-unavailable = La emisora no está disponible
radio-album-name = Radio
station-kind = Emisora
station-label = Emisora: { $name }
station-started = Emisora iniciada
station-start-failed = No se pudo iniciar la emisora
station-extend-failed = No se pudo ampliar la emisora
picker-empty-name = Escribe un nombre para la playlist
picker-nothing-to-add = No hay canciones que añadir
picker-not-editable = Esa playlist no se puede editar
picker-failed = No se pudo completar la acción: { $detail }
picker-created = Playlist creada: «{ $name }»
picker-added = Añadido: { $count } → «{ $name }»
date-day-month = { $day } { $month }
date-day-month-year = { $day } { $month } { $year }
month-short-1 = ene
month-short-2 = feb
month-short-3 = mar
month-short-4 = abr
month-short-5 = may
month-short-6 = jun
month-short-7 = jul
month-short-8 = ago
month-short-9 = sep
month-short-10 = oct
month-short-11 = nov
month-short-12 = dic

# --- Vistas, ventana y arranque
boot-opening-session = Abriendo tu sesión de Apple Music
sidebar-about = Acerca de
library-refresh = Actualizar
kind-album = Álbum
library-albums = Álbumes
detail-shuffle = Aleatorio
radio-added-favorite = Añadida a favoritas
radio-add = Añadir
radio-add-favorite = Añadir a favoritas
picker-title = Añadir a playlist
radio-add-url = Añadir URL
player-previous = Anterior
kind-artist = Artista
library-artists = Artistas
player-volume-down = Bajar volumen
search-searching = Buscando…
sidebar-search = Buscar
radio-search-placeholder = Buscar emisoras
radio-empty = Busca una emisora o añade una URL
podcast-empty-search = Busca un podcast para suscribirte
podcast-search-placeholder = Buscar podcasts
common-cancel = Cancelar
podcast-unsubscribe = Cancelar suscripción
library-songs = Canciones
common-loading = Cargando…
common-close = Cerrar
sidebar-sign-out = Cerrar sesión
login-saved-body = Cierra y vuelve a abrir atemusic para usar la nueva sesión.
queue-title = Cola
player-queue = Cola de reproducción
login-copy-link = Copiar enlace
common-create = Crear
picker-description = Descripción (opcional)
common-details = Detalles
queue-stop-station = Detener emisora
search-detail-unavailable = El detalle no está disponible
podcast-no-episodes = El programa no tiene episodios
login-token-empty = El token está vacío.
radio-added = Emisora añadida
common-got-it = Entendido
login-waiting = Esperando el inicio de sesión en el navegador…
action-song-unplayable = Esta canción no se puede reproducir
sidebar-home = Inicio
boot-starting = Iniciando…
login-sign-in = Iniciar sesión
login-with-browser = Iniciar sesión con el navegador
login-onboarding-text = Inicia sesión con tu cuenta de Apple Music para buscar y reproducir música.
boot-sign-in-title = Inicia sesión para empezar
search-go-to-podcast = Ir al podcast
queue-empty = La cola está vacía
common-more = Más
action-more = Más acciones
common-later = Más tarde
common-less = Menos
player-nothing-playing = Nada en reproducción
home-empty = Nada que mostrar todavía
podcast-filter-unplayed = No escuchados
picker-name = Nombre
podcast-db-failed = No se pudo abrir la base de datos de podcasts: los cambios no se guardarán en esta sesión
radio-db-failed = No se pudo abrir la base de datos de radios: los cambios no se guardarán en esta sesión
search-failed = No se pudo buscar
radio-search-failed = No se pudo buscar emisoras
podcast-subscription-failed = No se pudo cambiar la suscripción
login-sign-out-failed = No se pudo cerrar la sesión
radio-save-failed = No se pudo guardar la emisora
boot-failed-title = No se pudo iniciar
picker-no-editable = No tienes playlists editables
picker-new = Nueva playlist…
login-paste-token = O pega el valor de la cookie media-user-token:
player-pause = Pausa
kind-playlist = Playlist
library-playlists = Playlists
kind-podcast = Podcast
sidebar-podcasts = Podcasts
player-position = Posición
pages-coming-soon = Próximamente
radio-removed-favorite = Quitada de favoritas
radio-remove-favorite = Quitar de favoritas
queue-remove = Quitar de la cola
kind-radio = Radio
sidebar-radios = Radios
recent-added = Añadido recientemente
player-unavailable = Reproducción no disponible
player-play = Reproducir
podcast-play-latest = Reproducir el último episodio
login-saved-title = Sesión guardada
login-signed-in = Sesión iniciada
login-copy-hint = Si el navegador no se abre, copia este enlace:
player-next = Siguiente
detail-empty = Sin contenido
error-no-response = Sin respuesta
library-read-only = Solo lectura
player-volume-up = Subir volumen
podcast-subscribe = Suscribirse
podcast-unsubscribed = Suscripción cancelada
podcast-subscribed = Suscrito
podcast-filter-all = Todos
login-token = Token
search-top-results = Mejores resultados
login-expired-body = Tu sesión de Apple Music ha caducado.
radio-url = URL
login-use-token = Usar token
common-show-less = Ver menos
common-show-all = Ver todas
player-volume = Volumen
login-relogin-title = Vuelve a iniciar sesión
podcast-subscribed-check = Suscrito ✓
podcast-mark-unplayed = Marcar como no escuchado
podcast-mark-played = Marcar como escuchado
recent-empty-added = Nada añadido recientemente
recent-empty-played = Nada escuchado recientemente
library-empty-albums = No tienes álbumes
library-empty-playlists = No tienes playlists
library-empty-songs = No tienes canciones
library-genres = Géneros
boot-sign-in-body = atemusic necesita tu sesión de Apple Music.
sidebar-apple-music = Apple Music
sidebar-library = Biblioteca
sidebar-apple-music-playlists = Playlists de Apple Music
sidebar-playlists = Playlists
sidebar-new = Nuevo
sidebar-radio = Radio

# Errores para el usuario (el detalle técnico en inglés se añade entre paréntesis)
error-generic = Algo ha fallado
error-connection = No se pudo conectar con Apple Music
error-rate-limited = Demasiadas peticiones. Inténtalo de nuevo en un momento.
error-playlist-not-editable = Esa playlist no se puede editar
error-forbidden = Apple no permite esta operación
error-flavor-unavailable = Esta canción no está disponible para reproducir
error-license-denied = Apple ha denegado la licencia de reproducción
error-cdm-missing = No se encontró libwidevinecdm.so. Rutas buscadas:
error-cdm-install-hint = Instala Google Chrome o abre Firefox con DRM activado una vez (o define ATEMUSIC_WIDEVINE_PATH).
error-cdm-failed = No se pudo cargar el CDM de Widevine
error-audio-output = No se pudo abrir la salida de audio
error-playback-failed = La reproducción ha fallado
error-playback-network = La reproducción se ha interrumpido por un problema de red
error-drm = No se pudo descifrar la canción (DRM)
boot-offline = Sin conexión y sin datos guardados
boot-cache-failed = No se pudo preparar la caché
boot-runtime-failed = No se pudo crear el entorno de ejecución
boot-session-failed = No se pudo leer la sesión guardada
boot-thread-failed = No se pudo iniciar el arranque
login-start-failed = No se pudo iniciar el login
login-browser-failed = No se pudo abrir el navegador
login-token-failed = No se pudo obtener el token de Apple Music
login-timeout = El login ha caducado sin recibir el token
login-save-failed = No se pudo guardar la sesión en el llavero

# Página de login (navegador)
login-page-title = atemusic: iniciar sesión
login-page-connecting = Conectando con Apple Music…
login-page-button = Iniciar sesión con Apple Music
login-page-failed = No se pudo iniciar sesión.
login-page-paste-hint = Cierra esta pestaña, vuelve a atemusic y usa la opción «Usar token» de la pantalla de login: copia el valor de la cookie media-user-token de music.apple.com y pégalo ahí.
login-page-timeout = Tiempo agotado
login-page-no-token = Apple Music no devolvió ningún token.
login-page-done = Ya puedes cerrar esta pestaña.

# Selector de idioma
language-menu = Idioma
language-auto = Automático (cuenta de Apple)
language-dialog-heading = Idioma
language-dialog-body = Elige el idioma de la interfaz.
language-cancel = Cancelar
language-apply = Aplicar
language-restart-toast = El idioma se aplicará al reiniciar atemusic
renderer-menu = Renderizado
renderer-dialog-heading = Renderizado
renderer-dialog-body = GPU es el predeterminado. Cairo usa menos memoria, pero puede ir peor en pantallas grandes.
renderer-gpu = GPU (predeterminado)
renderer-cairo = Cairo (menos memoria)
renderer-cancel = Cancelar
renderer-apply = Aplicar
renderer-restart-toast = El renderizado se aplicará al reiniciar atemusic

install-done = atemusic se ha añadido al menú de aplicaciones.
install-not-appimage = --install solo funciona desde la AppImage. Si has compilado atemusic, usa packaging/install.sh.
install-failed = No se pudo instalar la entrada del menú: { $detail }
uninstall-done = atemusic se ha quitado del menú de aplicaciones.
sidebar-update = Actualizar a la versión { $version }
update-downloading = Descargando la actualización…
update-failed = No se pudo actualizar: { $detail }
update-error-network = Error de red
update-error-checksum = La descarga está dañada (la suma de verificación no coincide)
update-error-io = No se pudo escribir el fichero
update-error-unexpected = Respuesta inesperada del servidor
update-error-cancelled = Cancelado
update-new-version-link = Hay una versión nueva disponible. Descárgala desde la página de releases.
update-open-release = Abrir la página de la versión

tray-show = Mostrar atemusic
tray-play = Reproducir
tray-pause = Pausar
tray-update = Actualizar a la versión { $version }
tray-quit = Cerrar
player-shuffle = Aleatorio
player-repeat-off = Repetir: desactivado
player-repeat-all = Repetir todo
player-repeat-one = Repetir canción
