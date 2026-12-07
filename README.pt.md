# atemusic

[English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md) · **Português**

![atemusic](docs/screenshot.png)

Um reprodutor **nativo** de Apple Music para Linux, escrito em Rust com GTK4 e libadwaita. Sem Electron e sem navegador incorporado.

## O que faz

- Reproduz a tua Biblioteca e todo o catálogo do Apple Music (AAC 256 kbps).
- Pesquisa de músicas, álbuns, artistas e playlists.
- Biblioteca, adicionados recentemente, início, criar playlists e adicionar músicas ou álbuns à Biblioteca.
- Fila «A seguir» visível e editável, com «Ir para o álbum» a partir de qualquer música.
- «Criar estação» a partir de uma música, de um artista ou de um álbum, como no Apple Music.
- Integração com o ambiente de trabalho através de MPRIS (controlos multimédia do GNOME e teclas multimédia).
- Podcasts (RSS).
- Rádios da Internet, com o diretório do [radio-browser.info](https://www.radio-browser.info/).
- Interface em espanhol, inglês, francês, alemão, russo e português; segue o idioma da tua conta Apple e pode ser alterada no menu do perfil.
- Cache local para um arranque e uma navegação rápidos.

Objetivo de consumo: cerca de 110 MiB de RAM durante a reprodução, dos quais cerca de 76 MiB são do CDM do Widevine.

## Requisitos

- **Uma subscrição paga do Apple Music.** O atemusic não serve para nada sem ela.
- Linux x86_64. Desenvolvido e testado em Ubuntu.
- GTK ≥ 4.14, libadwaita ≥ 1.5, PipeWire e D-Bus.
- **O CDM do Widevine (`libwidevinecdm.so`)**, que não está incluído. O atemusic usa o que já tens instalado com o Google Chrome (ou o que o Firefox descarrega ao ativar o DRM). Também podes indicar o caminho com `ATEMUSIC_WIDEVINE_PATH`.
- Para compilar: Rust estável e os ficheiros de cabeçalho de desenvolvimento do GTK4, libadwaita, PipeWire e D-Bus.

## Transferir

Transfere `atemusic-x86_64.AppImage` da [última versão](https://github.com/atemusic/atemusic/releases/latest) e executa-o:

```sh
chmod +x atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage --install     # adiciona a entrada ao menu
./atemusic-x86_64.AppImage --uninstall   # remove-a
```

Requisitos: Linux x86_64 com uma distribuição de 2024 ou posterior (Ubuntu 24.04, Debian 13, Fedora 40…), PipeWire, Google Chrome (para o CDM do Widevine) e, em algumas distribuições, `libfuse2`.

## Compilar a partir do código

Requer GTK ≥ 4.14 e libadwaita ≥ 1.5.

```sh
cargo build --release -p app
./packaging/install.sh            # instala em ~/.local (sem sudo)
./packaging/install.sh --check    # só verifica os requisitos
./packaging/install.sh --uninstall
```

O instalador copia o binário para `~/.local/bin` e o `.desktop` e o ícone para `~/.local/share`. O `packaging/make-dist.sh` gera um tarball com o mesmo conteúdo.

## Traduções

Os textos da interface estão em `crates/i18n/locales/<idioma>/atemusic.ftl` (formato [Fluent](https://projectfluent.org/)), um por idioma (`es`, `en`, `fr`, `de`, `ru`, `pt`), e estão incorporados no binário. O espanhol é a referência de significado e o inglês é o idioma de recurso.

As traduções para francês, alemão, russo e português foram feitas por uma IA, pelo que certamente há frases que podem ser melhoradas: agradecem-se correções de falantes nativos através de PR. Basta editar o `.ftl` do teu idioma; `cargo test -p i18n` verifica que não falta nenhum texto nem mudam as variáveis.

Este README está disponível noutros idiomas (vê as ligações no topo). As versões em francês, alemão, russo e português foram traduzidas por uma IA; o README em inglês é a referência.

## Estado

É um projeto pessoal em desenvolvimento ativo. As decisões de conceção e os planos de cada fase estão em [`docs/plans/`](docs/plans/).

## Aviso legal

- O atemusic é um projeto independente e **não é afiliado, apoiado nem patrocinado pela Apple Inc. nem pela Google LLC**. Apple Music é uma marca da Apple Inc.; Widevine é uma marca da Google LLC.
- **Apenas reproduz** conteúdo a que a tua subscrição já te dá acesso. Não descarrega, não guarda áudio decifrado e não redistribui conteúdo.
- Não inclui nem redistribui o CDM do Widevine nem qualquer chave. Usa o componente que já está instalado no teu sistema, tal como um navegador.
- Usa APIs não documentadas da Apple que podem mudar ou deixar de funcionar sem aviso. Usar clientes não oficiais pode ir contra os termos de serviço da Apple: tu decides se o usas e assumes a responsabilidade.
- Sem fins lucrativos.

## Licença

[MIT](LICENSE).
