app-description = Lecteur Apple Music natif
test-songs = { $count ->
    [one] { $count } morceau
   *[other] { $count } morceaux
}

# --- Actions (menu contextuel et toasts)
action-play-next = Écouter ensuite
action-enqueue = Écouter en dernier
action-add-to-library = Ajouter à la bibliothèque
action-in-library = Dans la bibliothèque
action-add-to-playlist = Ajouter à une playlist…
action-go-to-album = Accéder à l’album
action-go-to-artist = Accéder à l’artiste
action-create-station = Créer une station
action-play-station = Lire la station
action-station-empty = La station ne contient aucun morceau lisible
action-station-not-found = Station introuvable
action-album-not-found = Album introuvable
action-artist-not-found = Artiste introuvable
action-no-playable = Aucun morceau lisible
action-load-failed = Impossible de charger les morceaux : { $detail }
action-queued-next = { $count ->
    [one] { $count } morceau sera lu ensuite
   *[other] { $count } morceaux seront lus ensuite
}
action-queued-end = { $count ->
    [one] { $count } morceau ajouté à À suivre
   *[other] { $count } morceaux ajoutés à À suivre
}

# --- Détail
detail-songs = { $count ->
    [one] { $count } morceau
   *[other] { $count } morceaux
}
detail-albums = { $count ->
    [one] { $count } album
   *[other] { $count } albums
}
detail-added-to-library = Ajouté à la bibliothèque
detail-add-failed = Impossible d’ajouter à la bibliothèque : { $detail }
error-session-expired = Votre session a expiré. Reconnectez-vous.
error-offline = Hors ligne
library-offline-cached = Hors ligne : données enregistrées affichées
home-recently-played = Écouté récemment
player-live = En direct
browse-no-results = Aucun résultat
search-refresh-failed = Impossible d’actualiser la recherche
podcast-feed-invalid = Le flux de l’émission n’est pas valide
podcast-search-failed = Impossible de rechercher dans l’annuaire de podcasts
podcast-refresh-failed = Impossible d’actualiser « { $show } »
podcast-duration-hm = { $h } h { $m } min
podcast-duration-m = { $m } min
podcast-minutes-left = { $m } min restantes
radio-error-unsupported = Format non pris en charge
radio-error-not-audio = L’URL n’est pas une station audio
radio-error-add-failed = Impossible d’ajouter la station
radio-playback-cut = La station a été interrompue
radio-playback-unavailable = La station n’est pas disponible
radio-album-name = Radio
station-kind = Station
station-label = Station : { $name }
station-started = Station lancée
station-start-failed = Impossible de lancer la station
station-extend-failed = Impossible d’étendre la station
picker-empty-name = Saisissez un nom pour la playlist
picker-nothing-to-add = Aucun morceau à ajouter
picker-not-editable = Cette playlist n’est pas modifiable
picker-failed = Impossible de terminer l’action : { $detail }
picker-created = Playlist créée : « { $name } »
picker-added = Ajouté : { $count } → « { $name } »
date-day-month = { $day } { $month }
date-day-month-year = { $day } { $month } { $year }
month-short-1 = janv.
month-short-2 = févr.
month-short-3 = mars
month-short-4 = avr.
month-short-5 = mai
month-short-6 = juin
month-short-7 = juil.
month-short-8 = août
month-short-9 = sept.
month-short-10 = oct.
month-short-11 = nov.
month-short-12 = déc.

# --- Vues, fenêtre et démarrage
boot-opening-session = Ouverture de votre session Apple Music
sidebar-about = À propos
library-refresh = Actualiser
kind-album = Album
library-albums = Albums
detail-shuffle = Aléatoire
radio-added-favorite = Ajoutée aux favoris
radio-add = Ajouter
radio-add-favorite = Ajouter aux favoris
picker-title = Ajouter à une playlist
radio-add-url = Ajouter une URL
player-previous = Précédent
kind-artist = Artiste
library-artists = Artistes
player-volume-down = Baisser le volume
search-searching = Recherche…
sidebar-search = Rechercher
radio-search-placeholder = Rechercher des stations
radio-empty = Recherchez une station ou ajoutez une URL
podcast-empty-search = Recherchez un podcast pour vous abonner
podcast-search-placeholder = Rechercher des podcasts
common-cancel = Annuler
podcast-unsubscribe = Se désabonner
library-songs = Morceaux
common-loading = Chargement…
common-close = Fermer
sidebar-sign-out = Se déconnecter
login-saved-body = Quittez atemusic et rouvrez-le pour utiliser la nouvelle session.
queue-title = À suivre
player-queue = À suivre
login-copy-link = Copier le lien
common-create = Créer
picker-description = Description (facultatif)
common-details = Détails
queue-stop-station = Arrêter la station
search-detail-unavailable = Les détails ne sont pas disponibles
podcast-no-episodes = Cette émission n’a aucun épisode
login-token-empty = Le jeton est vide.
radio-added = Station ajoutée
common-got-it = Compris
login-waiting = En attente de la connexion dans le navigateur…
action-song-unplayable = Ce morceau ne peut pas être lu
sidebar-home = Accueil
boot-starting = Démarrage…
login-sign-in = Se connecter
login-with-browser = Se connecter via le navigateur
login-onboarding-text = Connectez-vous avec votre compte Apple Music pour rechercher et écouter de la musique.
boot-sign-in-title = Connectez-vous pour commencer
search-go-to-podcast = Accéder au podcast
queue-empty = La file est vide
common-more = Plus
action-more = Plus d’actions
common-later = Plus tard
common-less = Moins
player-nothing-playing = Aucune lecture
home-empty = Rien à afficher pour le moment
podcast-filter-unplayed = Non écoutés
picker-name = Nom
podcast-db-failed = Impossible d’ouvrir la base de données des podcasts : les modifications ne seront pas enregistrées durant cette session
radio-db-failed = Impossible d’ouvrir la base de données des radios : les modifications ne seront pas enregistrées durant cette session
search-failed = La recherche a échoué
radio-search-failed = Impossible de rechercher des stations
podcast-subscription-failed = Impossible de modifier l’abonnement
login-sign-out-failed = Impossible de se déconnecter
radio-save-failed = Impossible d’enregistrer la station
boot-failed-title = Impossible de démarrer
picker-no-editable = Vous n’avez aucune playlist modifiable
picker-new = Nouvelle playlist…
login-paste-token = Ou collez la valeur du cookie media-user-token :
player-pause = Pause
kind-playlist = Playlist
library-playlists = Playlists
kind-podcast = Podcast
sidebar-podcasts = Podcasts
player-position = Position
pages-coming-soon = Bientôt disponible
radio-removed-favorite = Retirée des favoris
radio-remove-favorite = Retirer des favoris
queue-remove = Retirer de la file
kind-radio = Radio
sidebar-radios = Radios
recent-added = Ajouté récemment
player-unavailable = Lecture indisponible
player-play = Lecture
podcast-play-latest = Lire le dernier épisode
login-saved-title = Session enregistrée
login-signed-in = Connecté
login-copy-hint = Si le navigateur ne s’ouvre pas, copiez ce lien :
player-next = Suivant
detail-empty = Aucun contenu
error-no-response = Aucune réponse
library-read-only = Lecture seule
player-volume-up = Augmenter le volume
podcast-subscribe = S’abonner
podcast-unsubscribed = Désabonné
podcast-subscribed = Abonné
podcast-filter-all = Tous
login-token = Jeton
search-top-results = Meilleurs résultats
login-expired-body = Votre session Apple Music a expiré.
radio-url = URL
login-use-token = Utiliser le jeton
common-show-less = Afficher moins
common-show-all = Tout afficher
player-volume = Volume
login-relogin-title = Reconnectez-vous
podcast-subscribed-check = Abonné ✓
podcast-mark-unplayed = Marquer comme non écouté
podcast-mark-played = Marquer comme écouté
recent-empty-added = Rien d’ajouté récemment
recent-empty-played = Rien d’écouté récemment
library-empty-albums = Vous n’avez aucun album
library-empty-playlists = Vous n’avez aucune playlist
library-empty-songs = Vous n’avez aucun morceau
library-genres = Genres
boot-sign-in-body = atemusic a besoin de votre session Apple Music.
sidebar-apple-music = Apple Music
sidebar-library = Bibliothèque
sidebar-apple-music-playlists = Playlists Apple Music
sidebar-playlists = Playlists
sidebar-new = Nouveautés
sidebar-radio = Radio

# Erreurs affichées à l’utilisateur (le détail technique en anglais est ajouté entre parenthèses)
error-generic = Une erreur s’est produite
error-connection = Impossible de se connecter à Apple Music
error-rate-limited = Trop de requêtes. Réessayez dans un instant.
error-playlist-not-editable = Cette playlist n’est pas modifiable
error-forbidden = Apple n’autorise pas cette opération
error-flavor-unavailable = Ce morceau n’est pas disponible en lecture
error-license-denied = Apple a refusé la licence de lecture
error-cdm-missing = libwidevinecdm.so introuvable. Chemins explorés :
error-cdm-install-hint = Installez Google Chrome, ou ouvrez Firefox une fois avec les DRM activés (ou définissez ATEMUSIC_WIDEVINE_PATH).
error-cdm-failed = Impossible de charger le CDM Widevine
error-audio-output = Impossible d’ouvrir la sortie audio
error-playback-failed = La lecture a échoué
error-playback-network = La lecture a été interrompue par un problème réseau
error-drm = Impossible de déchiffrer le morceau (DRM)
boot-offline = Aucune connexion et aucune donnée enregistrée
boot-cache-failed = Impossible de préparer le cache
boot-runtime-failed = Impossible de créer l’environnement d’exécution
boot-session-failed = Impossible de lire la session enregistrée
boot-thread-failed = Impossible de lancer la tâche de démarrage
login-start-failed = Impossible de lancer la connexion
login-browser-failed = Impossible d’ouvrir le navigateur
login-token-failed = Impossible d’obtenir le jeton Apple Music
login-timeout = La connexion a expiré sans recevoir le jeton
login-save-failed = Impossible d’enregistrer la session dans le trousseau

# Page de connexion (navigateur)
login-page-title = atemusic : connexion
login-page-connecting = Connexion à Apple Music…
login-page-button = Se connecter avec Apple Music
login-page-failed = Impossible de se connecter.
login-page-paste-hint = Fermez cet onglet, retournez dans atemusic et utilisez l’option « Utiliser le jeton » de l’écran de connexion : copiez la valeur du cookie media-user-token depuis music.apple.com et collez-la là.
login-page-timeout = Délai dépassé
login-page-no-token = Apple Music n’a renvoyé aucun jeton.
login-page-done = Vous pouvez fermer cet onglet.

# Sélecteur de langue
language-menu = Langue
language-auto = Automatique (compte Apple)
language-dialog-heading = Langue
language-dialog-body = Choisissez la langue de l’interface.
language-cancel = Annuler
language-apply = Appliquer
language-restart-toast = La langue changera au redémarrage d’atemusic
renderer-menu = Rendu
renderer-dialog-heading = Rendu
renderer-dialog-body = GPU est le mode par défaut. Cairo utilise moins de mémoire, mais peut être plus lent sur les grands écrans.
renderer-gpu = GPU (par défaut)
renderer-cairo = Cairo (moins de mémoire)
renderer-cancel = Annuler
renderer-apply = Appliquer
renderer-restart-toast = Le rendu changera au redémarrage d’atemusic

install-done = atemusic a été ajouté au menu des applications.
install-not-appimage = --install ne fonctionne que depuis l’AppImage. Si vous avez compilé atemusic, utilisez packaging/install.sh.
install-failed = Impossible d’installer l’entrée de menu : { $detail }
uninstall-done = atemusic a été retiré du menu des applications.
sidebar-update = Mettre à jour vers la version { $version }
update-downloading = Téléchargement de la mise à jour…
update-failed = Impossible de mettre à jour : { $detail }
update-error-network = Erreur réseau
update-error-checksum = Le téléchargement est corrompu (somme de contrôle incorrecte)
update-error-io = Impossible d'écrire le fichier
update-error-unexpected = Réponse inattendue du serveur
update-error-cancelled = Annulé
update-new-version-link = Une nouvelle version est disponible. Téléchargez-la depuis la page des versions.
update-open-release = Ouvrir la page de la version

tray-show = Afficher atemusic
tray-play = Lecture
tray-pause = Pause
tray-update = Mettre à jour vers la version { $version }
tray-quit = Quitter
player-shuffle = Lecture aléatoire
player-repeat-off = Répéter : désactivé
player-repeat-all = Répéter tout
player-repeat-one = Répéter le titre
