# Barra lateral: campo de búsqueda y usuario (estilo Cider)

Fecha: 2026-11-22 · Estado: **aprobado por el usuario** («Sí, después», tras arreglar la Home)

## Intención
Que la barra lateral se parezca más a Cider: arriba, un campo donde escribir para buscar; abajo, la cuenta del usuario.

## Comportamiento
- **Campo de búsqueda** (`gtk::SearchEntry`) en lo alto de la barra lateral, en lugar de la fila «Buscar».
  - Al escribir, con debounce de unos 300 ms como en la búsqueda actual, o al pulsar Enter, se abre la página de
    búsqueda con ese término y se lanza la búsqueda. La página de búsqueda reutiliza su VM y su vista: no se duplica
    la lógica. Si tiene su propio campo, se oculta o se sincroniza con el de la barra.
  - Ctrl+F y la tecla «/» enfocan el campo.
  - Al borrarlo, la búsqueda vuelve a su estado vacío.
- **Usuario al pie de la barra**: avatar redondo (`adw::Avatar`) y nombre.
  - Se obtienen de un endpoint de Apple **verificado antes con el spike**: candidatos `/v1/me/social/profile`,
    `/v1/me/social-profile` y `/v1/me/account?meta=subscription`. Si ninguno responde, se usa
    `adw::Avatar` con iniciales genéricas y el texto «Apple Music», sin nombre.
  - Clic → menú con «Cerrar sesión», que reutiliza el logout existente, y «Acerca de».

## Fuera de alcance
Editar el perfil, el estado social y varias cuentas.

## Orden
1. Spike `profile probe` en `spike-cli` con los candidatos. El usuario lo ejecuta y se anota el resultado aquí.
2. El campo de búsqueda, que es independiente del spike.
3. El pie con el usuario, según el resultado del punto 1.

## Resultado del spike (2026-11-22, cuenta real)
- `GET https://amp-api.music.apple.com/v1/me/social/profile` → **200**, con `data[0].attributes.{name, handle, artwork.url, url}`.
  **Este es el que se usa.** En `api.music.apple.com` da 404. El alias `/v1/me/social-profile` responde igual.
- `GET amp-api …/v1/me/account` → 200, pero solo trae `avatarArtwork.url`. Sirve como respaldo del avatar.
- `/v1/me/profile` → 404 en los dos hosts.
