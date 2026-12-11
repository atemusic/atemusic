app-description = Native Apple Music player
test-songs = { $count ->
    [one] { $count } song
   *[other] { $count } songs
}
test-only-en = Only English

# --- Actions (context menu and toasts)
action-play-next = Play Next
action-enqueue = Play Last
action-add-to-library = Add to Library
action-in-library = In library
action-add-to-playlist = Add to Playlist…
action-go-to-album = Go to Album
action-go-to-artist = Go to Artist
action-create-station = Create Station
action-play-station = Play Station
action-station-empty = The station has no playable songs
action-station-not-found = Station not found
action-album-not-found = Album not found
action-artist-not-found = Artist not found
action-no-playable = No playable songs
action-load-failed = Couldn't load the songs: { $detail }
action-queued-next = { $count ->
    [one] { $count } song will play next
   *[other] { $count } songs will play next
}
action-queued-end = { $count ->
    [one] { $count } song added to Up Next
   *[other] { $count } songs added to Up Next
}

# --- Detail
detail-songs = { $count ->
    [one] { $count } song
   *[other] { $count } songs
}
detail-albums = { $count ->
    [one] { $count } album
   *[other] { $count } albums
}
detail-added-to-library = Added to Library
detail-add-failed = Couldn't add to Library: { $detail }
error-session-expired = Your session has expired. Sign in again.
error-offline = Offline
library-offline-cached = Offline: showing saved data
home-recently-played = Recently Played
player-live = Live
browse-no-results = No Results
search-refresh-failed = Couldn't refresh the search
podcast-feed-invalid = The show's feed isn't valid
podcast-search-failed = Couldn't search the podcast directory
podcast-refresh-failed = Couldn't refresh “{ $show }”
podcast-duration-hm = { $h } hr { $m } min
podcast-duration-m = { $m } min
podcast-minutes-left = { $m } min left
radio-error-unsupported = Unsupported format
radio-error-not-audio = The URL isn't an audio station
radio-error-add-failed = Couldn't add the station
radio-playback-cut = The station was cut off
radio-playback-unavailable = The station isn't available
radio-album-name = Radio
station-kind = Station
station-label = Station: { $name }
station-started = Station started
station-start-failed = Couldn't start the station
station-extend-failed = Couldn't extend the station
picker-empty-name = Enter a name for the playlist
picker-nothing-to-add = There are no songs to add
picker-not-editable = That playlist can't be edited
picker-failed = Couldn't complete the action: { $detail }
picker-created = Playlist created: “{ $name }”
picker-added = Added: { $count } → “{ $name }”
date-day-month = { $month } { $day }
date-day-month-year = { $month } { $day }, { $year }
month-short-1 = Jan
month-short-2 = Feb
month-short-3 = Mar
month-short-4 = Apr
month-short-5 = May
month-short-6 = Jun
month-short-7 = Jul
month-short-8 = Aug
month-short-9 = Sep
month-short-10 = Oct
month-short-11 = Nov
month-short-12 = Dec

# --- Vistas, ventana y arranque
boot-opening-session = Opening your Apple Music session
sidebar-about = About
library-refresh = Refresh
kind-album = Album
library-albums = Albums
detail-shuffle = Shuffle
radio-added-favorite = Added to Favorites
radio-add = Add
radio-add-favorite = Add to Favorites
picker-title = Add to Playlist
radio-add-url = Add URL
player-previous = Previous
kind-artist = Artist
library-artists = Artists
player-volume-down = Volume Down
search-searching = Searching…
sidebar-search = Search
radio-search-placeholder = Search stations
radio-empty = Search for a station or add a URL
podcast-empty-search = Search for a podcast to subscribe
podcast-search-placeholder = Search podcasts
common-cancel = Cancel
podcast-unsubscribe = Unsubscribe
library-songs = Songs
common-loading = Loading…
common-close = Close
sidebar-sign-out = Sign Out
login-saved-body = Quit and reopen atemusic to use the new session.
queue-title = Queue
player-queue = Queue
login-copy-link = Copy Link
common-create = Create
picker-description = Description (optional)
common-details = Details
queue-stop-station = Stop Station
search-detail-unavailable = The details aren't available
podcast-no-episodes = This show has no episodes
login-token-empty = The token is empty.
radio-added = Station added
common-got-it = Got It
login-waiting = Waiting for sign-in in the browser…
action-song-unplayable = This song can't be played
sidebar-home = Home
boot-starting = Starting…
login-sign-in = Sign In
login-with-browser = Sign In with Browser
login-onboarding-text = Sign in with your Apple Music account to search and play music.
boot-sign-in-title = Sign in to get started
search-go-to-podcast = Go to Podcast
queue-empty = The queue is empty
common-more = More
action-more = More Actions
common-later = Later
common-less = Less
player-nothing-playing = Nothing Playing
home-empty = Nothing to show yet
podcast-filter-unplayed = Unplayed
picker-name = Name
podcast-db-failed = Couldn't open the podcasts database: changes won't be saved in this session
radio-db-failed = Couldn't open the radio database: changes won't be saved in this session
search-failed = Search failed
radio-search-failed = Couldn't search for stations
podcast-subscription-failed = Couldn't change the subscription
login-sign-out-failed = Couldn't sign out
radio-save-failed = Couldn't save the station
boot-failed-title = Couldn't start
picker-no-editable = You have no editable playlists
picker-new = New Playlist…
login-paste-token = Or paste the value of the media-user-token cookie:
player-pause = Pause
kind-playlist = Playlist
library-playlists = Playlists
kind-podcast = Podcast
sidebar-podcasts = Podcasts
player-position = Position
pages-coming-soon = Coming soon
radio-removed-favorite = Removed from Favorites
radio-remove-favorite = Remove from Favorites
queue-remove = Remove from Queue
kind-radio = Radio
sidebar-radios = Radio
recent-added = Recently Added
player-unavailable = Playback unavailable
player-play = Play
podcast-play-latest = Play Latest Episode
login-saved-title = Session saved
login-signed-in = Signed in
login-copy-hint = If the browser doesn't open, copy this link:
player-next = Next
detail-empty = No content
error-no-response = No response
library-read-only = Read-only
player-volume-up = Volume Up
podcast-subscribe = Subscribe
podcast-unsubscribed = Unsubscribed
podcast-subscribed = Subscribed
podcast-filter-all = All
login-token = Token
search-top-results = Top Results
login-expired-body = Your Apple Music session has expired.
radio-url = URL
login-use-token = Use Token
common-show-less = Show Less
common-show-all = Show All
player-volume = Volume
login-relogin-title = Sign in again
podcast-subscribed-check = Subscribed ✓
podcast-mark-unplayed = Mark as Unplayed
podcast-mark-played = Mark as Played
recent-empty-added = Nothing added recently
recent-empty-played = Nothing played recently
library-empty-albums = You have no albums
library-empty-playlists = You have no playlists
library-empty-songs = You have no songs
library-genres = Genres
boot-sign-in-body = atemusic needs your Apple Music session.
sidebar-apple-music = Apple Music
sidebar-library = Library
sidebar-apple-music-playlists = Apple Music Playlists
sidebar-playlists = Playlists
sidebar-new = New
sidebar-radio = Radio

# User-facing errors (the English technical detail is appended in parentheses)
error-generic = Something went wrong
error-connection = Couldn't connect to Apple Music
error-rate-limited = Too many requests. Try again in a moment.
error-playlist-not-editable = That playlist can't be edited
error-forbidden = Apple doesn't allow this operation
error-flavor-unavailable = This song isn't available for playback
error-license-denied = Apple denied the playback license
error-cdm-missing = libwidevinecdm.so not found. Searched paths:
error-cdm-install-hint = Install Google Chrome, or open Firefox once with DRM enabled (or set ATEMUSIC_WIDEVINE_PATH).
error-cdm-failed = Couldn't load the Widevine CDM
error-audio-output = Couldn't open the audio output
error-playback-failed = Playback failed
error-playback-network = Playback was interrupted by a network problem
error-drm = Couldn't decrypt the song (DRM)
boot-offline = No connection and no saved data
boot-cache-failed = Couldn't prepare the cache
boot-runtime-failed = Couldn't create the runtime
boot-session-failed = Couldn't read the saved session
boot-thread-failed = Couldn't start the startup task
login-start-failed = Couldn't start the sign-in
login-browser-failed = Couldn't open the browser
login-token-failed = Couldn't get the Apple Music token
login-timeout = Sign-in timed out without receiving the token
login-save-failed = Couldn't save the session to the keyring

# Login page (browser)
login-page-title = atemusic: sign in
login-page-connecting = Connecting to Apple Music…
login-page-button = Sign in with Apple Music
login-page-failed = Couldn't sign in.
login-page-paste-hint = Close this tab, go back to atemusic and use the "Use Token" option on the sign-in screen: copy the value of the media-user-token cookie from music.apple.com and paste it there.
login-page-timeout = Timed out
login-page-no-token = Apple Music returned no token.
login-page-done = You can close this tab now.

# Language picker
language-menu = Language
language-auto = Automatic (Apple account)
language-dialog-heading = Language
language-dialog-body = Choose the interface language.
language-cancel = Cancel
language-apply = Apply
language-restart-toast = The language will change when you restart atemusic
renderer-menu = Rendering
renderer-dialog-heading = Rendering
renderer-dialog-body = GPU is the default. Cairo uses less memory but may be slower on large screens.
renderer-gpu = GPU (default)
renderer-cairo = Cairo (less memory)
renderer-cancel = Cancel
renderer-apply = Apply
renderer-restart-toast = Rendering will change when you restart atemusic

install-done = atemusic has been added to the applications menu.
install-not-appimage = --install only works from the AppImage. If you built atemusic yourself, use packaging/install.sh.
install-failed = Could not install the menu entry: { $detail }
uninstall-done = atemusic has been removed from the applications menu.
sidebar-update = Update to version { $version }
update-downloading = Downloading the update…
update-failed = Could not update: { $detail }
update-error-network = Network error
update-error-checksum = The download is corrupted (checksum mismatch)
update-error-io = Could not write the file
update-error-unexpected = Unexpected response from the server
update-error-cancelled = Cancelled
update-new-version-link = A new version is available. Download it from the releases page.
update-open-release = Open releases page

tray-show = Show atemusic
tray-play = Play
tray-pause = Pause
tray-update = Update to version { $version }
tray-quit = Quit
player-shuffle = Shuffle
player-repeat-off = Repeat: off
player-repeat-all = Repeat all
player-repeat-one = Repeat one
