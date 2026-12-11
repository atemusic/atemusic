app-description = Reprodutor nativo do Apple Music
test-songs = { $count ->
    [one] { $count } música
   *[other] { $count } músicas
}

# --- Ações (menu de contexto e avisos)
action-play-next = Reproduzir a seguir
action-enqueue = Reproduzir por último
action-add-to-library = Adicionar à biblioteca
action-in-library = Na biblioteca
action-add-to-playlist = Adicionar a uma playlist…
action-go-to-album = Ir para o álbum
action-go-to-artist = Ir para o artista
action-create-station = Criar estação
action-play-station = Reproduzir estação
action-station-empty = A estação não tem músicas reproduzíveis
action-station-not-found = Estação não encontrada
action-album-not-found = Álbum não encontrado
action-artist-not-found = Artista não encontrado
action-no-playable = Não há músicas reproduzíveis
action-load-failed = Não foi possível carregar as músicas: { $detail }
action-queued-next = { $count ->
    [one] { $count } música será reproduzida a seguir
   *[other] { $count } músicas serão reproduzidas a seguir
}
action-queued-end = { $count ->
    [one] { $count } música adicionada a «A seguir»
   *[other] { $count } músicas adicionadas a «A seguir»
}

# --- Detalhe
detail-songs = { $count ->
    [one] { $count } música
   *[other] { $count } músicas
}
detail-albums = { $count ->
    [one] { $count } álbum
   *[other] { $count } álbuns
}
detail-added-to-library = Adicionado à biblioteca
detail-add-failed = Não foi possível adicionar à biblioteca: { $detail }
error-session-expired = A sessão expirou. Inicie sessão novamente.
error-offline = Sem ligação
library-offline-cached = Sem ligação: a mostrar os dados guardados
home-recently-played = Reproduzido recentemente
player-live = Em direto
browse-no-results = Sem resultados
search-refresh-failed = Não foi possível atualizar a pesquisa
podcast-feed-invalid = O feed do programa não é válido
podcast-search-failed = Não foi possível pesquisar no diretório de podcasts
podcast-refresh-failed = Não foi possível atualizar «{ $show }»
podcast-duration-hm = { $h } h { $m } min
podcast-duration-m = { $m } min
podcast-minutes-left = faltam { $m } min
radio-error-unsupported = Formato não suportado
radio-error-not-audio = O URL não é uma estação de áudio
radio-error-add-failed = Não foi possível adicionar a estação
radio-playback-cut = A estação foi interrompida
radio-playback-unavailable = A estação não está disponível
radio-album-name = Rádio
station-kind = Estação
station-label = Estação: { $name }
station-started = Estação iniciada
station-start-failed = Não foi possível iniciar a estação
station-extend-failed = Não foi possível alargar a estação
picker-empty-name = Escreva um nome para a playlist
picker-nothing-to-add = Não há músicas para adicionar
picker-not-editable = Esta playlist não pode ser editada
picker-failed = Não foi possível concluir a ação: { $detail }
picker-created = Playlist criada: «{ $name }»
picker-added = Adicionado: { $count } → «{ $name }»
date-day-month = { $day } { $month }
date-day-month-year = { $day } { $month } { $year }
month-short-1 = jan.
month-short-2 = fev.
month-short-3 = mar.
month-short-4 = abr.
month-short-5 = mai.
month-short-6 = jun.
month-short-7 = jul.
month-short-8 = ago.
month-short-9 = set.
month-short-10 = out.
month-short-11 = nov.
month-short-12 = dez.

# --- Vistas, janela e arranque
boot-opening-session = A abrir a sua sessão do Apple Music
sidebar-about = Acerca de
library-refresh = Atualizar
kind-album = Álbum
library-albums = Álbuns
detail-shuffle = Aleatório
radio-added-favorite = Adicionada aos favoritos
radio-add = Adicionar
radio-add-favorite = Adicionar aos favoritos
picker-title = Adicionar a uma playlist
radio-add-url = Adicionar URL
player-previous = Anterior
kind-artist = Artista
library-artists = Artistas
player-volume-down = Baixar volume
search-searching = A pesquisar…
sidebar-search = Pesquisar
radio-search-placeholder = Pesquisar estações
radio-empty = Pesquise uma estação ou adicione um URL
podcast-empty-search = Pesquise um podcast para subscrever
podcast-search-placeholder = Pesquisar podcasts
common-cancel = Cancelar
podcast-unsubscribe = Cancelar subscrição
library-songs = Músicas
common-loading = A carregar…
common-close = Fechar
sidebar-sign-out = Terminar sessão
login-saved-body = Feche e volte a abrir o atemusic para usar a nova sessão.
queue-title = A seguir
player-queue = A seguir
login-copy-link = Copiar ligação
common-create = Criar
picker-description = Descrição (opcional)
common-details = Detalhes
queue-stop-station = Parar estação
search-detail-unavailable = Os detalhes não estão disponíveis
podcast-no-episodes = Este programa não tem episódios
login-token-empty = O token está vazio.
radio-added = Estação adicionada
common-got-it = Entendido
login-waiting = A aguardar o início de sessão no navegador…
action-song-unplayable = Esta música não pode ser reproduzida
sidebar-home = Início
boot-starting = A iniciar…
login-sign-in = Iniciar sessão
login-with-browser = Iniciar sessão no navegador
login-onboarding-text = Inicie sessão com a sua conta Apple Music para pesquisar e reproduzir música.
boot-sign-in-title = Inicie sessão para começar
search-go-to-podcast = Ir para o podcast
queue-empty = A fila está vazia
common-more = Mais
action-more = Mais ações
common-later = Mais tarde
common-less = Menos
player-nothing-playing = Nada em reprodução
home-empty = Ainda nada para mostrar
podcast-filter-unplayed = Não ouvidos
picker-name = Nome
podcast-db-failed = Não foi possível abrir a base de dados de podcasts: as alterações não serão guardadas nesta sessão
radio-db-failed = Não foi possível abrir a base de dados de rádios: as alterações não serão guardadas nesta sessão
search-failed = A pesquisa falhou
radio-search-failed = Não foi possível pesquisar estações
podcast-subscription-failed = Não foi possível alterar a subscrição
login-sign-out-failed = Não foi possível terminar a sessão
radio-save-failed = Não foi possível guardar a estação
boot-failed-title = Não foi possível iniciar
picker-no-editable = Não tem playlists editáveis
picker-new = Nova playlist…
login-paste-token = Ou cole o valor do cookie media-user-token:
player-pause = Pausa
kind-playlist = Playlist
library-playlists = Playlists
kind-podcast = Podcast
sidebar-podcasts = Podcasts
player-position = Posição
pages-coming-soon = Brevemente
radio-removed-favorite = Removida dos favoritos
radio-remove-favorite = Remover dos favoritos
queue-remove = Remover da fila
kind-radio = Rádio
sidebar-radios = Rádios
recent-added = Adicionado recentemente
player-unavailable = Reprodução indisponível
player-play = Reproduzir
podcast-play-latest = Reproduzir o último episódio
login-saved-title = Sessão guardada
login-signed-in = Sessão iniciada
login-copy-hint = Se o navegador não abrir, copie esta ligação:
player-next = Seguinte
detail-empty = Sem conteúdo
error-no-response = Sem resposta
library-read-only = Só de leitura
player-volume-up = Aumentar volume
podcast-subscribe = Subscrever
podcast-unsubscribed = Subscrição cancelada
podcast-subscribed = Subscrito
podcast-filter-all = Todos
login-token = Token
search-top-results = Melhores resultados
login-expired-body = A sua sessão do Apple Music expirou.
radio-url = URL
login-use-token = Usar token
common-show-less = Ver menos
common-show-all = Ver tudo
player-volume = Volume
login-relogin-title = Volte a iniciar sessão
podcast-subscribed-check = Subscrito ✓
podcast-mark-unplayed = Marcar como não ouvido
podcast-mark-played = Marcar como ouvido
recent-empty-added = Nada adicionado recentemente
recent-empty-played = Nada ouvido recentemente
library-empty-albums = Não tem álbuns
library-empty-playlists = Não tem playlists
library-empty-songs = Não tem músicas
library-genres = Géneros
boot-sign-in-body = O atemusic precisa da sua sessão do Apple Music.
sidebar-apple-music = Apple Music
sidebar-library = Biblioteca
sidebar-apple-music-playlists = Playlists do Apple Music
sidebar-playlists = Playlists
sidebar-new = Novo
sidebar-radio = Rádio

# Erros para o utilizador (o detalhe técnico em inglês é acrescentado entre parênteses)
error-generic = Algo correu mal
error-connection = Não foi possível ligar ao Apple Music
error-rate-limited = Demasiados pedidos. Tente novamente dentro de instantes.
error-playlist-not-editable = Esta playlist não pode ser editada
error-forbidden = A Apple não permite esta operação
error-flavor-unavailable = Esta música não está disponível para reprodução
error-license-denied = A Apple recusou a licença de reprodução
error-cdm-missing = libwidevinecdm.so não encontrado. Caminhos pesquisados:
error-cdm-install-hint = Instale o Google Chrome ou abra o Firefox uma vez com o DRM ativado (ou defina ATEMUSIC_WIDEVINE_PATH).
error-cdm-failed = Não foi possível carregar o CDM Widevine
error-audio-output = Não foi possível abrir a saída de áudio
error-playback-failed = A reprodução falhou
error-playback-network = A reprodução foi interrompida por um problema de rede
error-drm = Não foi possível desencriptar a música (DRM)
boot-offline = Sem ligação e sem dados guardados
boot-cache-failed = Não foi possível preparar a cache
boot-runtime-failed = Não foi possível criar o ambiente de execução
boot-session-failed = Não foi possível ler a sessão guardada
boot-thread-failed = Não foi possível iniciar a tarefa de arranque
login-start-failed = Não foi possível iniciar o início de sessão
login-browser-failed = Não foi possível abrir o navegador
login-token-failed = Não foi possível obter o token do Apple Music
login-timeout = O início de sessão expirou sem receber o token
login-save-failed = Não foi possível guardar a sessão no porta-chaves

# Página de início de sessão (navegador)
login-page-title = atemusic: iniciar sessão
login-page-connecting = A ligar ao Apple Music…
login-page-button = Iniciar sessão com o Apple Music
login-page-failed = Não foi possível iniciar sessão.
login-page-paste-hint = Feche este separador, volte ao atemusic e use a opção «Usar token» do ecrã de início de sessão: copie o valor do cookie media-user-token de music.apple.com e cole-o lá.
login-page-timeout = Tempo esgotado
login-page-no-token = O Apple Music não devolveu nenhum token.
login-page-done = Já pode fechar este separador.

# Seletor de idioma
language-menu = Idioma
language-auto = Automático (conta Apple)
language-dialog-heading = Idioma
language-dialog-body = Escolha o idioma da interface.
language-cancel = Cancelar
language-apply = Aplicar
language-restart-toast = O idioma mudará quando reiniciar o atemusic
renderer-menu = Renderização
renderer-dialog-heading = Renderização
renderer-dialog-body = GPU é o padrão. O Cairo usa menos memória, mas pode ser mais lento em ecrãs grandes.
renderer-gpu = GPU (padrão)
renderer-cairo = Cairo (menos memória)
renderer-cancel = Cancelar
renderer-apply = Aplicar
renderer-restart-toast = A renderização mudará quando reiniciar o atemusic

install-done = O atemusic foi adicionado ao menu de aplicações.
install-not-appimage = --install só funciona a partir da AppImage. Se compilou o atemusic, use packaging/install.sh.
install-failed = Não foi possível instalar a entrada do menu: { $detail }
uninstall-done = O atemusic foi removido do menu de aplicações.
sidebar-update = Atualizar para a versão { $version }
update-downloading = A transferir a atualização…
update-failed = Não foi possível atualizar: { $detail }
update-error-network = Erro de rede
update-error-checksum = A transferência está corrompida (a soma de verificação não coincide)
update-error-io = Não foi possível escrever o ficheiro
update-error-unexpected = Resposta inesperada do servidor
update-error-cancelled = Cancelado
update-new-version-link = Está disponível uma nova versão. Transfira-a a partir da página de lançamentos.
update-open-release = Abrir a página da versão

tray-show = Mostrar o atemusic
tray-play = Reproduzir
tray-pause = Pausar
tray-update = Atualizar para a versão { $version }
tray-quit = Fechar
player-shuffle = Aleatório
player-repeat-off = Repetir: desligado
player-repeat-all = Repetir tudo
player-repeat-one = Repetir faixa
