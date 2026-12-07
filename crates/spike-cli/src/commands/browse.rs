//! `search`, `library`, `add` y `playlist`.
use am_api::{AppleMusicClient, LibraryAdd};

use super::Res;

pub async fn search(api: &AppleMusicClient, term: &str) -> Res<()> {
    let sf = api.storefront().await?.id;
    let r = api.search(&sf, term, 25).await?;
    println!("Canciones:");
    for s in r.songs.iter().take(5) {
        println!("  {}  {} — {} ({})", s.id, s.name, s.artist_name, s.album_name);
    }
    println!("Álbumes:");
    for a in r.albums.iter().take(5) {
        println!("  {}  {} — {}", a.id, a.name, a.artist_name);
    }
    println!("Artistas:");
    for a in r.artists.iter().take(5) {
        println!("  {}  {}", a.id, a.name);
    }
    println!("Playlists:");
    for p in r.playlists.iter().take(5) {
        println!("  {}  {}", p.id, p.name);
    }
    Ok(())
}

pub async fn library_playlists(api: &AppleMusicClient) -> Res<()> {
    for p in api.library_playlists().await? {
        println!("{}  {}{}", p.id, p.name, if p.can_edit { "" } else { " (solo lectura)" });
    }
    Ok(())
}

pub async fn library_albums(api: &AppleMusicClient) -> Res<()> {
    for a in api.library_albums().await? {
        println!("{}  {} — {}", a.id, a.name, a.artist_name);
    }
    Ok(())
}

pub async fn library_songs(api: &AppleMusicClient) -> Res<()> {
    for s in api.library_songs().await? {
        println!("{}  {} — {}", s.id, s.name, s.artist_name);
    }
    Ok(())
}

pub async fn add(api: &AppleMusicClient, add: LibraryAdd) -> Res<()> {
    let n = add.songs.len() + add.albums.len() + add.playlists.len();
    api.add_to_library(&add).await?;
    println!("{n} elemento(s) añadidos a la biblioteca.");
    Ok(())
}

pub async fn playlist_create(api: &AppleMusicClient, name: &str, songs: &[String]) -> Res<()> {
    let p = api.create_playlist(name, None, songs).await?;
    println!("Playlist creada: {}  {}", p.id, p.name);
    Ok(())
}

pub async fn playlist_add(api: &AppleMusicClient, id: &str, songs: &[String]) -> Res<()> {
    api.add_tracks_to_playlist(id, songs).await?;
    println!("{} canción(es) añadidas a {id}.", songs.len());
    Ok(())
}

pub async fn playlist_delete(api: &AppleMusicClient, id: &str) -> Res<()> {
    use std::io::Write;
    eprint!("¿Borrar la playlist {id}? NO se puede deshacer. Escribe \"si\" para confirmar: ");
    std::io::stderr().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    if !matches!(line.trim(), "si" | "sí") {
        println!("Cancelado.");
        return Ok(());
    }
    api.delete_library_playlist(id).await?;
    println!("Petición aceptada por Apple: {id} borrada.");
    Ok(())
}
