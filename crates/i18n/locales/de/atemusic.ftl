app-description = Nativer Apple-Music-Player
test-songs = { $count ->
    [one] { $count } Titel
   *[other] { $count } Titel
}

# --- Aktionen (Kontextmenü und Toasts)
action-play-next = Als Nächstes spielen
action-enqueue = Als Letztes spielen
action-add-to-library = Zur Mediathek hinzufügen
action-in-library = In der Mediathek
action-add-to-playlist = Zu Playlist hinzufügen …
action-go-to-album = Zum Album
action-go-to-artist = Zum Künstler
action-create-station = Sender erstellen
action-play-station = Sender abspielen
action-station-empty = Der Sender enthält keine abspielbaren Titel
action-station-not-found = Sender nicht gefunden
action-album-not-found = Album nicht gefunden
action-artist-not-found = Künstler nicht gefunden
action-no-playable = Keine abspielbaren Titel
action-load-failed = Die Titel konnten nicht geladen werden: { $detail }
action-queued-next = { $count ->
    [one] { $count } Titel wird als Nächstes gespielt
   *[other] { $count } Titel werden als Nächstes gespielt
}
action-queued-end = { $count ->
    [one] { $count } Titel zu „Als Nächstes“ hinzugefügt
   *[other] { $count } Titel zu „Als Nächstes“ hinzugefügt
}

# --- Detail
detail-songs = { $count ->
    [one] { $count } Titel
   *[other] { $count } Titel
}
detail-albums = { $count ->
    [one] { $count } Album
   *[other] { $count } Alben
}
detail-added-to-library = Zur Mediathek hinzugefügt
detail-add-failed = Das Hinzufügen zur Mediathek ist fehlgeschlagen: { $detail }
error-session-expired = Deine Sitzung ist abgelaufen. Melde dich erneut an.
error-offline = Offline
library-offline-cached = Offline: Gespeicherte Daten werden angezeigt
home-recently-played = Zuletzt gehört
player-live = Live
browse-no-results = Keine Ergebnisse
search-refresh-failed = Die Suche konnte nicht aktualisiert werden
podcast-feed-invalid = Der Feed der Sendung ist ungültig
podcast-search-failed = Das Podcast-Verzeichnis konnte nicht durchsucht werden
podcast-refresh-failed = „{ $show }“ konnte nicht aktualisiert werden
podcast-duration-hm = { $h } Std. { $m } Min.
podcast-duration-m = { $m } Min.
podcast-minutes-left = { $m } Min. übrig
radio-error-unsupported = Format wird nicht unterstützt
radio-error-not-audio = Die URL ist kein Audiosender
radio-error-add-failed = Der Sender konnte nicht hinzugefügt werden
radio-playback-cut = Der Sender wurde unterbrochen
radio-playback-unavailable = Der Sender ist nicht verfügbar
radio-album-name = Radio
station-kind = Sender
station-label = Sender: { $name }
station-started = Sender gestartet
station-start-failed = Der Sender konnte nicht gestartet werden
station-extend-failed = Der Sender konnte nicht erweitert werden
picker-empty-name = Gib einen Namen für die Playlist ein
picker-nothing-to-add = Es gibt keine Titel zum Hinzufügen
picker-not-editable = Diese Playlist kann nicht bearbeitet werden
picker-failed = Die Aktion konnte nicht abgeschlossen werden: { $detail }
picker-created = Playlist erstellt: „{ $name }“
picker-added = Hinzugefügt: { $count } → „{ $name }“
date-day-month = { $day }. { $month }
date-day-month-year = { $day }. { $month } { $year }
month-short-1 = Jan.
month-short-2 = Feb.
month-short-3 = März
month-short-4 = Apr.
month-short-5 = Mai
month-short-6 = Juni
month-short-7 = Juli
month-short-8 = Aug.
month-short-9 = Sept.
month-short-10 = Okt.
month-short-11 = Nov.
month-short-12 = Dez.

# --- Ansichten, Fenster und Start
boot-opening-session = Deine Apple-Music-Sitzung wird geöffnet
sidebar-about = Über
library-refresh = Aktualisieren
kind-album = Album
library-albums = Alben
detail-shuffle = Zufällig
radio-added-favorite = Zu Favoriten hinzugefügt
radio-add = Hinzufügen
radio-add-favorite = Zu Favoriten hinzufügen
picker-title = Zu Playlist hinzufügen
radio-add-url = URL hinzufügen
player-previous = Zurück
kind-artist = Künstler
library-artists = Künstler
player-volume-down = Leiser
search-searching = Suche läuft …
sidebar-search = Suchen
radio-search-placeholder = Sender suchen
radio-empty = Suche einen Sender oder füge eine URL hinzu
podcast-empty-search = Suche einen Podcast, um ihn zu abonnieren
podcast-search-placeholder = Podcasts suchen
common-cancel = Abbrechen
podcast-unsubscribe = Abo beenden
library-songs = Titel
common-loading = Wird geladen …
common-close = Schließen
sidebar-sign-out = Abmelden
login-saved-body = Beende atemusic und öffne es erneut, um die neue Sitzung zu verwenden.
queue-title = Als Nächstes
player-queue = Als Nächstes
login-copy-link = Link kopieren
common-create = Erstellen
picker-description = Beschreibung (optional)
common-details = Details
queue-stop-station = Sender beenden
search-detail-unavailable = Die Details sind nicht verfügbar
podcast-no-episodes = Diese Sendung hat keine Folgen
login-token-empty = Das Token ist leer.
radio-added = Sender hinzugefügt
common-got-it = Verstanden
login-waiting = Warten auf die Anmeldung im Browser …
action-song-unplayable = Dieser Titel kann nicht abgespielt werden
sidebar-home = Jetzt hören
boot-starting = Wird gestartet …
login-sign-in = Anmelden
login-with-browser = Mit Browser anmelden
login-onboarding-text = Melde dich mit deinem Apple-Music-Account an, um Musik zu suchen und abzuspielen.
boot-sign-in-title = Melde dich an, um zu beginnen
search-go-to-podcast = Zum Podcast
queue-empty = Die Warteschlange ist leer
common-more = Mehr
action-more = Weitere Aktionen
common-later = Später
common-less = Weniger
player-nothing-playing = Keine Wiedergabe
home-empty = Noch nichts anzuzeigen
podcast-filter-unplayed = Ungehört
picker-name = Name
podcast-db-failed = Die Podcast-Datenbank konnte nicht geöffnet werden: Änderungen werden in dieser Sitzung nicht gespeichert
radio-db-failed = Die Radio-Datenbank konnte nicht geöffnet werden: Änderungen werden in dieser Sitzung nicht gespeichert
search-failed = Die Suche ist fehlgeschlagen
radio-search-failed = Die Sendersuche ist fehlgeschlagen
podcast-subscription-failed = Das Abonnement konnte nicht geändert werden
login-sign-out-failed = Das Abmelden ist fehlgeschlagen
radio-save-failed = Der Sender konnte nicht gespeichert werden
boot-failed-title = Start fehlgeschlagen
picker-no-editable = Du hast keine bearbeitbaren Playlists
picker-new = Neue Playlist …
login-paste-token = Oder füge den Wert des Cookies media-user-token ein:
player-pause = Pause
kind-playlist = Playlist
library-playlists = Playlists
kind-podcast = Podcast
sidebar-podcasts = Podcasts
player-position = Position
pages-coming-soon = Demnächst verfügbar
radio-removed-favorite = Aus Favoriten entfernt
radio-remove-favorite = Aus Favoriten entfernen
queue-remove = Aus Warteschlange entfernen
kind-radio = Radio
sidebar-radios = Radiosender
recent-added = Zuletzt hinzugefügt
player-unavailable = Wiedergabe nicht verfügbar
player-play = Wiedergabe
podcast-play-latest = Neueste Folge abspielen
login-saved-title = Sitzung gespeichert
login-signed-in = Angemeldet
login-copy-hint = Falls sich der Browser nicht öffnet, kopiere diesen Link:
player-next = Weiter
detail-empty = Kein Inhalt
error-no-response = Keine Antwort
library-read-only = Schreibgeschützt
player-volume-up = Lauter
podcast-subscribe = Abonnieren
podcast-unsubscribed = Abo beendet
podcast-subscribed = Abonniert
podcast-filter-all = Alle
login-token = Token
search-top-results = Top-Ergebnisse
login-expired-body = Deine Apple-Music-Sitzung ist abgelaufen.
radio-url = URL
login-use-token = Token verwenden
common-show-less = Weniger anzeigen
common-show-all = Alle anzeigen
player-volume = Lautstärke
login-relogin-title = Erneut anmelden
podcast-subscribed-check = Abonniert ✓
podcast-mark-unplayed = Als ungehört markieren
podcast-mark-played = Als gehört markieren
recent-empty-added = Zuletzt wurde nichts hinzugefügt
recent-empty-played = Zuletzt wurde nichts gehört
library-empty-albums = Du hast keine Alben
library-empty-playlists = Du hast keine Playlists
library-empty-songs = Du hast keine Titel
library-genres = Genres
boot-sign-in-body = atemusic benötigt deine Apple-Music-Sitzung.
sidebar-apple-music = Apple Music
sidebar-library = Mediathek
sidebar-apple-music-playlists = Apple-Music-Playlists
sidebar-playlists = Playlists
sidebar-new = Neu
sidebar-radio = Radio

# Fehlermeldungen für Nutzer (die technische Angabe auf Englisch wird in Klammern angehängt)
error-generic = Etwas ist schiefgelaufen
error-connection = Verbindung zu Apple Music nicht möglich
error-rate-limited = Zu viele Anfragen. Versuche es gleich noch einmal.
error-playlist-not-editable = Diese Playlist kann nicht bearbeitet werden
error-forbidden = Apple erlaubt diesen Vorgang nicht
error-flavor-unavailable = Dieser Titel ist nicht zur Wiedergabe verfügbar
error-license-denied = Apple hat die Wiedergabelizenz verweigert
error-cdm-missing = libwidevinecdm.so nicht gefunden. Durchsuchte Pfade:
error-cdm-install-hint = Installiere Google Chrome oder öffne Firefox einmal mit aktiviertem DRM (oder setze ATEMUSIC_WIDEVINE_PATH).
error-cdm-failed = Das Widevine-CDM konnte nicht geladen werden
error-audio-output = Der Audioausgang konnte nicht geöffnet werden
error-playback-failed = Die Wiedergabe ist fehlgeschlagen
error-playback-network = Die Wiedergabe wurde durch ein Netzwerkproblem unterbrochen
error-drm = Der Titel konnte nicht entschlüsselt werden (DRM)
boot-offline = Keine Verbindung und keine gespeicherten Daten
boot-cache-failed = Der Cache konnte nicht vorbereitet werden
boot-runtime-failed = Die Laufzeitumgebung konnte nicht erstellt werden
boot-session-failed = Die gespeicherte Sitzung konnte nicht gelesen werden
boot-thread-failed = Die Startaufgabe konnte nicht gestartet werden
login-start-failed = Die Anmeldung konnte nicht gestartet werden
login-browser-failed = Der Browser konnte nicht geöffnet werden
login-token-failed = Das Apple-Music-Token konnte nicht abgerufen werden
login-timeout = Zeitüberschreitung bei der Anmeldung, ohne dass ein Token ankam
login-save-failed = Die Sitzung konnte nicht im Schlüsselbund gespeichert werden

# Anmeldeseite (Browser)
login-page-title = atemusic: Anmelden
login-page-connecting = Verbindung zu Apple Music wird hergestellt …
login-page-button = Mit Apple Music anmelden
login-page-failed = Die Anmeldung ist fehlgeschlagen.
login-page-paste-hint = Schließe diesen Tab, kehre zu atemusic zurück und nutze auf dem Anmeldebildschirm die Option „Token verwenden“: Kopiere den Wert des Cookies media-user-token von music.apple.com und füge ihn dort ein.
login-page-timeout = Zeitüberschreitung
login-page-no-token = Apple Music hat kein Token zurückgegeben.
login-page-done = Du kannst diesen Tab jetzt schließen.

# Sprachauswahl
language-menu = Sprache
language-auto = Automatisch (Apple-Account)
language-dialog-heading = Sprache
language-dialog-body = Wähle die Sprache der Oberfläche.
language-cancel = Abbrechen
language-apply = Anwenden
language-restart-toast = Die Sprache wird beim Neustart von atemusic geändert
renderer-menu = Darstellung
renderer-dialog-heading = Darstellung
renderer-dialog-body = GPU ist die Standardeinstellung. Cairo braucht weniger Speicher, kann aber auf großen Bildschirmen langsamer sein.
renderer-gpu = GPU (Standard)
renderer-cairo = Cairo (weniger Speicher)
renderer-cancel = Abbrechen
renderer-apply = Anwenden
renderer-restart-toast = Die Darstellung wird beim Neustart von atemusic geändert

install-done = atemusic wurde zum Anwendungsmenü hinzugefügt.
install-not-appimage = --install funktioniert nur aus der AppImage. Wenn Sie atemusic selbst kompiliert haben, verwenden Sie packaging/install.sh.
install-failed = Der Menüeintrag konnte nicht installiert werden: { $detail }
uninstall-done = atemusic wurde aus dem Anwendungsmenü entfernt.
sidebar-update = Auf Version { $version } aktualisieren
update-downloading = Update wird heruntergeladen …
update-failed = Aktualisierung fehlgeschlagen: { $detail }
update-error-network = Netzwerkfehler
update-error-checksum = Der Download ist beschädigt (Prüfsumme stimmt nicht überein)
update-error-io = Die Datei konnte nicht geschrieben werden
update-error-unexpected = Unerwartete Antwort des Servers
update-error-cancelled = Abgebrochen
update-new-version-link = Eine neue Version ist verfügbar. Laden Sie sie von der Seite mit den Releases herunter.
update-open-release = Release-Seite öffnen

tray-show = atemusic anzeigen
tray-play = Wiedergabe
tray-pause = Pause
tray-update = Auf Version { $version } aktualisieren
tray-quit = Beenden
player-shuffle = Zufallswiedergabe
player-repeat-off = Wiederholen: aus
player-repeat-all = Alle wiederholen
player-repeat-one = Titel wiederholen
