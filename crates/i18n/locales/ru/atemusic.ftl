app-description = Нативный проигрыватель Apple Music
test-songs = { $count ->
    [one] { $count } песня
    [few] { $count } песни
    [many] { $count } песен
   *[other] { $count } песни
}

# --- Действия (контекстное меню и уведомления)
action-play-next = Играть следующей
action-enqueue = Играть последней
action-add-to-library = Добавить в медиатеку
action-in-library = В медиатеке
action-add-to-playlist = Добавить в плейлист…
action-go-to-album = Перейти к альбому
action-go-to-artist = Перейти к исполнителю
action-create-station = Создать станцию
action-play-station = Слушать станцию
action-station-empty = В станции нет песен для воспроизведения
action-station-not-found = Станция не найдена
action-album-not-found = Альбом не найден
action-artist-not-found = Исполнитель не найден
action-no-playable = Нет песен для воспроизведения
action-load-failed = Не удалось загрузить песни: { $detail }
action-queued-next = { $count ->
    [one] { $count } песня будет воспроизведена следующей
    [few] { $count } песни будут воспроизведены следующими
    [many] { $count } песен будут воспроизведены следующими
   *[other] { $count } песни будут воспроизведены следующими
}
action-queued-end = { $count ->
    [one] { $count } песня добавлена в «Далее»
    [few] { $count } песни добавлены в «Далее»
    [many] { $count } песен добавлено в «Далее»
   *[other] { $count } песни добавлены в «Далее»
}

# --- Подробности
detail-songs = { $count ->
    [one] { $count } песня
    [few] { $count } песни
    [many] { $count } песен
   *[other] { $count } песни
}
detail-albums = { $count ->
    [one] { $count } альбом
    [few] { $count } альбома
    [many] { $count } альбомов
   *[other] { $count } альбома
}
detail-added-to-library = Добавлено в медиатеку
detail-add-failed = Не удалось добавить в медиатеку: { $detail }
error-session-expired = Сеанс истёк. Войдите снова.
error-offline = Нет сети
library-offline-cached = Нет сети: показаны сохранённые данные
home-recently-played = Недавно прослушанное
player-live = В эфире
browse-no-results = Нет результатов
search-refresh-failed = Не удалось обновить поиск
podcast-feed-invalid = Лента передачи недействительна
podcast-search-failed = Не удалось выполнить поиск в каталоге подкастов
podcast-refresh-failed = Не удалось обновить «{ $show }»
podcast-duration-hm = { $h } ч { $m } мин
podcast-duration-m = { $m } мин
podcast-minutes-left = осталось { $m } мин
radio-error-unsupported = Формат не поддерживается
radio-error-not-audio = Этот URL не является аудиостанцией
radio-error-add-failed = Не удалось добавить станцию
radio-playback-cut = Воспроизведение станции прервано
radio-playback-unavailable = Станция недоступна
radio-album-name = Радио
station-kind = Станция
station-label = Станция: { $name }
station-started = Станция запущена
station-start-failed = Не удалось запустить станцию
station-extend-failed = Не удалось продлить станцию
picker-empty-name = Введите название плейлиста
picker-nothing-to-add = Нет песен для добавления
picker-not-editable = Этот плейлист нельзя изменять
picker-failed = Не удалось выполнить действие: { $detail }
picker-created = Плейлист создан: «{ $name }»
picker-added = Добавлено: { $count } → «{ $name }»
date-day-month = { $day } { $month }
date-day-month-year = { $day } { $month } { $year } г.
month-short-1 = янв.
month-short-2 = февр.
month-short-3 = мар.
month-short-4 = апр.
month-short-5 = мая
month-short-6 = июн.
month-short-7 = июл.
month-short-8 = авг.
month-short-9 = сент.
month-short-10 = окт.
month-short-11 = нояб.
month-short-12 = дек.

# --- Экраны, окно и запуск
boot-opening-session = Открываем ваш сеанс Apple Music
sidebar-about = О программе
library-refresh = Обновить
kind-album = Альбом
library-albums = Альбомы
detail-shuffle = Вперемешку
radio-added-favorite = Добавлено в избранное
radio-add = Добавить
radio-add-favorite = В избранное
picker-title = Добавить в плейлист
radio-add-url = Добавить URL
player-previous = Назад
kind-artist = Исполнитель
library-artists = Исполнители
player-volume-down = Тише
search-searching = Поиск…
sidebar-search = Поиск
radio-search-placeholder = Поиск станций
radio-empty = Найдите станцию или добавьте URL
podcast-empty-search = Найдите подкаст, чтобы подписаться
podcast-search-placeholder = Поиск подкастов
common-cancel = Отмена
podcast-unsubscribe = Отписаться
library-songs = Песни
common-loading = Загрузка…
common-close = Закрыть
sidebar-sign-out = Выйти
login-saved-body = Закройте atemusic и откройте снова, чтобы использовать новый сеанс.
queue-title = Далее
player-queue = Далее
login-copy-link = Скопировать ссылку
common-create = Создать
picker-description = Описание (необязательно)
common-details = Подробнее
queue-stop-station = Остановить станцию
search-detail-unavailable = Подробности недоступны
podcast-no-episodes = В этой передаче нет выпусков
login-token-empty = Токен пуст.
radio-added = Станция добавлена
common-got-it = Понятно
login-waiting = Ожидание входа в браузере…
action-song-unplayable = Эту песню нельзя воспроизвести
sidebar-home = Слушать
boot-starting = Запуск…
login-sign-in = Войти
login-with-browser = Войти через браузер
login-onboarding-text = Войдите в свою учётную запись Apple Music, чтобы искать и слушать музыку.
boot-sign-in-title = Войдите, чтобы начать
search-go-to-podcast = Перейти к подкасту
queue-empty = Очередь пуста
common-more = Ещё
action-more = Другие действия
common-later = Позже
common-less = Свернуть
player-nothing-playing = Ничего не играет
home-empty = Пока нечего показать
podcast-filter-unplayed = Не прослушано
picker-name = Название
podcast-db-failed = Не удалось открыть базу данных подкастов: изменения не будут сохранены в этом сеансе
radio-db-failed = Не удалось открыть базу данных радио: изменения не будут сохранены в этом сеансе
search-failed = Поиск не удался
radio-search-failed = Не удалось найти станции
podcast-subscription-failed = Не удалось изменить подписку
login-sign-out-failed = Не удалось выйти
radio-save-failed = Не удалось сохранить станцию
boot-failed-title = Не удалось запустить
picker-no-editable = У вас нет плейлистов, доступных для изменения
picker-new = Новый плейлист…
login-paste-token = Или вставьте значение cookie media-user-token:
player-pause = Пауза
kind-playlist = Плейлист
library-playlists = Плейлисты
kind-podcast = Подкаст
sidebar-podcasts = Подкасты
player-position = Позиция
pages-coming-soon = Скоро
radio-removed-favorite = Удалено из избранного
radio-remove-favorite = Удалить из избранного
queue-remove = Удалить из очереди
kind-radio = Радио
sidebar-radios = Радио
recent-added = Недавно добавленное
player-unavailable = Воспроизведение недоступно
player-play = Играть
podcast-play-latest = Слушать последний выпуск
login-saved-title = Сеанс сохранён
login-signed-in = Вход выполнен
login-copy-hint = Если браузер не открывается, скопируйте эту ссылку:
player-next = Вперёд
detail-empty = Нет содержимого
error-no-response = Нет ответа
library-read-only = Только чтение
player-volume-up = Громче
podcast-subscribe = Подписаться
podcast-unsubscribed = Подписка отменена
podcast-subscribed = Подписка оформлена
podcast-filter-all = Все
login-token = Токен
search-top-results = Лучшие результаты
login-expired-body = Ваш сеанс Apple Music истёк.
radio-url = URL
login-use-token = Использовать токен
common-show-less = Свернуть
common-show-all = Показать все
player-volume = Громкость
login-relogin-title = Войдите снова
podcast-subscribed-check = Подписка ✓
podcast-mark-unplayed = Отметить как непрослушанное
podcast-mark-played = Отметить как прослушанное
recent-empty-added = Недавно ничего не добавлено
recent-empty-played = Недавно ничего не прослушано
library-empty-albums = У вас нет альбомов
library-empty-playlists = У вас нет плейлистов
library-empty-songs = У вас нет песен
library-genres = Жанры
boot-sign-in-body = Для atemusic нужен ваш сеанс Apple Music.
sidebar-apple-music = Apple Music
sidebar-library = Медиатека
sidebar-apple-music-playlists = Плейлисты Apple Music
sidebar-playlists = Плейлисты
sidebar-new = Новое
sidebar-radio = Радио

# Сообщения об ошибках для пользователя (технические подробности на английском добавляются в скобках)
error-generic = Что-то пошло не так
error-connection = Не удалось подключиться к Apple Music
error-rate-limited = Слишком много запросов. Повторите попытку через минуту.
error-playlist-not-editable = Этот плейлист нельзя изменять
error-forbidden = Apple не разрешает эту операцию
error-flavor-unavailable = Эта песня недоступна для воспроизведения
error-license-denied = Apple отклонила лицензию на воспроизведение
error-cdm-missing = Файл libwidevinecdm.so не найден. Проверенные пути:
error-cdm-install-hint = Установите Google Chrome или один раз откройте Firefox с включённым DRM (или задайте ATEMUSIC_WIDEVINE_PATH).
error-cdm-failed = Не удалось загрузить Widevine CDM
error-audio-output = Не удалось открыть аудиовыход
error-playback-failed = Ошибка воспроизведения
error-playback-network = Воспроизведение прервано из-за проблемы с сетью
error-drm = Не удалось расшифровать песню (DRM)
boot-offline = Нет подключения и нет сохранённых данных
boot-cache-failed = Не удалось подготовить кэш
boot-runtime-failed = Не удалось создать среду выполнения
boot-session-failed = Не удалось прочитать сохранённый сеанс
boot-thread-failed = Не удалось запустить задачу запуска
login-start-failed = Не удалось начать вход
login-browser-failed = Не удалось открыть браузер
login-token-failed = Не удалось получить токен Apple Music
login-timeout = Время входа истекло, токен не получен
login-save-failed = Не удалось сохранить сеанс в связке ключей

# Страница входа (браузер)
login-page-title = atemusic: вход
login-page-connecting = Подключение к Apple Music…
login-page-button = Войти через Apple Music
login-page-failed = Не удалось войти.
login-page-paste-hint = Закройте эту вкладку, вернитесь в atemusic и выберите на экране входа вариант «Использовать токен»: скопируйте значение cookie media-user-token с music.apple.com и вставьте его там.
login-page-timeout = Время истекло
login-page-no-token = Apple Music не вернула токен.
login-page-done = Теперь эту вкладку можно закрыть.

# Выбор языка
language-menu = Язык
language-auto = Автоматически (учётная запись Apple)
language-dialog-heading = Язык
language-dialog-body = Выберите язык интерфейса.
language-cancel = Отмена
language-apply = Применить
language-restart-toast = Язык изменится после перезапуска atemusic
renderer-menu = Отрисовка
renderer-dialog-heading = Отрисовка
renderer-dialog-body = GPU используется по умолчанию. Cairo занимает меньше памяти, но может работать медленнее на больших экранах.
renderer-gpu = GPU (по умолчанию)
renderer-cairo = Cairo (меньше памяти)
renderer-cancel = Отмена
renderer-apply = Применить
renderer-restart-toast = Отрисовка изменится после перезапуска atemusic

install-done = atemusic добавлен в меню приложений.
install-not-appimage = --install работает только из AppImage. Если вы собрали atemusic сами, используйте packaging/install.sh.
install-failed = Не удалось установить пункт меню: { $detail }
uninstall-done = atemusic удалён из меню приложений.
sidebar-update = Обновить до версии { $version }
update-downloading = Загрузка обновления…
update-failed = Не удалось обновить: { $detail }
update-error-network = Ошибка сети
update-error-checksum = Загрузка повреждена (контрольная сумма не совпадает)
update-error-io = Не удалось записать файл
update-error-unexpected = Неожиданный ответ сервера
update-error-cancelled = Отменено
update-new-version-link = Доступна новая версия. Скачайте её на странице релизов.
update-open-release = Открыть страницу релиза

tray-show = Показать atemusic
tray-play = Воспроизвести
tray-pause = Пауза
tray-update = Обновить до версии { $version }
tray-quit = Закрыть
player-shuffle = Вперемешку
player-repeat-off = Повтор: выкл.
player-repeat-all = Повторять всё
player-repeat-one = Повторять трек
