//! `atemusic-spike profile probe`: prueba qué endpoint de Apple devuelve el perfil del usuario
//! (nombre y avatar) para el pie de la barra lateral. Nunca imprime tokens ni cabeceras.
use am_api::AppleMusicClient;
use serde_json::Value;

use super::Res;

/// Rutas candidatas (relativas a `/v1`).
pub const CANDIDATES: &[&str] = &[
    "/me/social/profile",
    "/me/social-profile",
    "/me/account?meta=subscription",
    "/me/account",
    "/me/profile",
    "/me/storefront",
    "/me/library/playlists?limit=1&include=owner",
];

const API_HOST: &str = "https://api.music.apple.com/v1";

/// Claves cuyo valor se muestra (nombre, identificador social, avatar).
const INTERESTING: &[&str] = &["name", "handle", "artwork", "avatar", "image", "url", "storefront", "status", "subscription"];
/// Claves que nunca se imprimen.
const SECRET: &[&str] = &["token", "authorization", "cookie", "secret", "password"];

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s.to_string()
    }
}

fn is_secret(key: &str) -> bool {
    let k = key.to_lowercase();
    SECRET.iter().any(|s| k.contains(s))
}

fn is_interesting(key: &str) -> bool {
    let k = key.to_lowercase();
    INTERESTING.iter().any(|s| k.contains(s))
}

fn collect(v: &Value, path: &str, depth: usize, out: &mut Vec<String>) {
    if depth > 6 || out.len() >= 40 {
        return;
    }
    match v {
        Value::Object(o) => {
            for (k, child) in o {
                if is_secret(k) {
                    continue;
                }
                let p = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                match child {
                    Value::String(s) if is_interesting(k) => out.push(format!("    {p} = {}", trunc(s, 60))),
                    Value::Bool(_) | Value::Number(_) if is_interesting(k) => out.push(format!("    {p} = {child}")),
                    _ => collect(child, &p, depth + 1, out),
                }
            }
        }
        Value::Array(a) => {
            for (i, child) in a.iter().take(3).enumerate() {
                collect(child, &format!("{path}[{i}]"), depth + 1, out);
            }
        }
        _ => {}
    }
}

/// Resumen multilínea de una respuesta: claves de primer nivel y campos con pinta de nombre o avatar.
pub fn summarize(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return vec!["  (cuerpo no JSON)".into()];
    };
    let mut out = Vec::new();
    match v.as_object() {
        Some(o) => out.push(format!("  claves: {}", o.keys().filter(|k| !is_secret(k)).cloned().collect::<Vec<_>>().join(", "))),
        None => out.push("  (JSON no es un objeto)".into()),
    }
    let mut found = Vec::new();
    collect(&v, "", 0, &mut found);
    if found.is_empty() {
        out.push("  (sin campos de nombre/avatar)".into());
    } else {
        out.push("  campos:".into());
        out.extend(found);
    }
    out
}

/// URLs a probar: cada candidato en `api.` y en `amp-api.` (la base de `amp_base`).
pub fn urls(amp_base: &str) -> Vec<String> {
    CANDIDATES.iter().flat_map(|c| [format!("{API_HOST}{c}"), format!("{amp_base}{c}")]).collect()
}

pub async fn probe(api: &AppleMusicClient) -> Res<()> {
    for url in urls(api.amp_base()) {
        println!("\nGET {url}");
        match api.get_raw_status(&url).await {
            Ok((status, body)) => {
                println!("  HTTP {status}");
                if (200..300).contains(&status) {
                    for l in summarize(&body) {
                        println!("{l}");
                    }
                }
            }
            Err(e) => println!("  error: {e}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_shows_name_handle_and_artwork_but_never_tokens() {
        let body = r#"{"data":[{"id":"1","type":"social-profiles","attributes":{"name":"Ana","handle":"ana.m",
          "artwork":{"url":"https://x/{w}x{h}.jpg","width":100},"userToken":"SECRETO"}}],"authorization":"Bearer SECRETO"}"#;
        let out = summarize(body).join("\n");
        assert!(out.contains("claves: data"));
        assert!(out.contains("data[0].attributes.name = Ana"));
        assert!(out.contains("handle = ana.m"));
        assert!(out.contains("artwork.url = https://x/"));
        assert!(!out.contains("SECRETO"));
        assert!(!out.to_lowercase().contains("token"));
    }

    #[test]
    fn summarize_handles_non_json_and_empty() {
        assert_eq!(summarize("<html>"), vec!["  (cuerpo no JSON)".to_string()]);
        assert!(summarize(r#"{"data":[]}"#).join("\n").contains("sin campos"));
    }

    #[test]
    fn urls_cover_both_hosts_for_every_candidate() {
        let u = urls("https://amp-api.music.apple.com/v1");
        assert_eq!(u.len(), CANDIDATES.len() * 2);
        assert!(u.contains(&"https://api.music.apple.com/v1/me/social/profile".to_string()));
        assert!(u.contains(&"https://amp-api.music.apple.com/v1/me/account?meta=subscription".to_string()));
    }
}
