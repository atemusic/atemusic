//! `atemusic-spike home probe`: prueba qué endpoints ofrece Apple para una Home tipo web.
//! Imprime URL, estado, claves de primer nivel y `type` + título/nombre de cada elemento de `data`.
//! Nunca imprime tokens ni cabeceras.
use am_api::AppleMusicClient;
use serde_json::Value;

use super::Res;

/// Plantillas de ruta (relativas a la base amp-api `/v1`); `{sf}` = storefront.
pub const CANDIDATES: &[&str] = &[
    "/me/recommendations",
    "/me/recommendations?limit=10&l=es-ES",
    "/me/recent/played",
    "/me/recent/played?limit=10",
    "/me/recent/played/tracks?limit=10",
    "/me/history/heavy-rotation",
    "/me/history/heavy-rotation?limit=10",
    "/me/library/recently-added?limit=10",
    "/catalog/{sf}/genres",
    "/catalog/{sf}/charts?types=albums,playlists,songs&limit=10",
    "/editorial/{sf}/groupings",
    "/editorial/{sf}/groupings?platform=web&name=music&l=es-ES",
    "/editorial/{sf}/groupings?platform=web&name=listen-now",
    "/editorial/{sf}/groupings?platform=web&name=browse",
    "/editorial/{sf}/groupings?platform=web&name=radio",
    "/editorial/{sf}/groupings?platform=web&name=fitness",
    "/editorial/{sf}/groupings?platform=web&name=moods",
    "/editorial/{sf}/groupings?platform=web&name=moods-and-activities",
    "/catalog/{sf}/apple-curators?limit=10",
    "/catalog/{sf}/curators?limit=10",
    "/catalog/{sf}/stations?limit=10",
    "/me/music-summaries",
    "/me/library/artists?limit=10",
];

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s.to_string()
    }
}

/// Resumen de un elemento: `type` y `attributes.title`/`name`/`designTag`, recortados.
pub fn describe_item(item: &Value) -> String {
    let ty = item.get("type").and_then(Value::as_str).unwrap_or("?");
    let attrs = item.get("attributes");
    let title = ["title", "name", "designTag", "label"]
        .iter()
        .find_map(|k| attrs.and_then(|a| a.get(*k)).and_then(Value::as_str))
        .or_else(|| {
            attrs
                .and_then(|a| a.get("editorialNotes"))
                .and_then(|n| n.get("name"))
                .and_then(Value::as_str)
        })
        .unwrap_or("-");
    format!("{ty}: {}", trunc(title, 60))
}

/// Resumen multilínea de una respuesta JSON.
pub fn summarize(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return vec!["  (cuerpo no JSON)".into()];
    };
    let mut out = Vec::new();
    match v.as_object() {
        Some(o) => out.push(format!("  claves: {}", o.keys().cloned().collect::<Vec<_>>().join(", "))),
        None => out.push("  (JSON no es un objeto)".into()),
    }
    if let Some(data) = v.get("data").and_then(Value::as_array) {
        out.push(format!("  data: {} elementos", data.len()));
        for item in data.iter().take(15) {
            out.push(format!("    - {}", describe_item(item)));
            // Los grupos/recomendaciones anidan sus elementos en relationships.contents/recommendations.
            if let Some(rels) = item.get("relationships").and_then(Value::as_object) {
                for (k, r) in rels {
                    if let Some(sub) = r.get("data").and_then(Value::as_array) {
                        let first = sub.first().map(describe_item).unwrap_or_default();
                        out.push(format!("        · {k}: {} elementos (p. ej. {first})", sub.len()));
                    }
                }
            }
        }
    }
    if let Some(res) = v.get("results").and_then(Value::as_object) {
        out.push(format!("  results: {}", res.keys().cloned().collect::<Vec<_>>().join(", ")));
    }
    out
}

pub async fn probe(api: &AppleMusicClient) -> Res<()> {
    let sf = api.storefront().await?.id;
    println!("storefront: {sf}");
    for tpl in CANDIDATES {
        let url = format!("{}{}", api.amp_base(), tpl.replace("{sf}", &sf));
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

/// Recorta recursivamente las cadenas largas (URLs de carátulas, textos) para imprimir `attributes`.
fn shorten(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(trunc(s, 60)),
        Value::Array(a) => Value::Array(a.iter().map(shorten).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), shorten(v))).collect()),
        other => other.clone(),
    }
}

/// Por cada recomendación: `attributes` (recortado) y tipo + nombre de sus `contents`; al final, el
/// resultado del parser de `am-api`. Verifica dónde está el título de las recomendaciones.
pub fn render_recs(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return vec!["(cuerpo no JSON)".into()];
    };
    let mut out = Vec::new();
    let recs = v.get("data").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    out.push(format!("{} recomendaciones", recs.len()));
    for (i, rec) in recs.iter().enumerate() {
        let attrs = rec.get("attributes").map(shorten).unwrap_or(Value::Null);
        out.push(format!("[{i}] attributes: {attrs}"));
        out.push(format!("    título detectado: {:?}", am_api::home::recommendation_title(rec)));
        let contents = rec.pointer("/relationships/contents/data").and_then(Value::as_array);
        out.push(format!("    contents: {} elementos", contents.map_or(0, Vec::len)));
        for c in contents.into_iter().flatten() {
            out.push(format!("      - {}", describe_item(c)));
        }
    }
    let secs = am_api::home::parse_recommendations(&v);
    out.push(format!("Parser: {} secciones", secs.len()));
    for s in &secs {
        out.push(format!("  «{}»: {} elementos", s.title, s.items.len()));
    }
    out
}

/// `home recs`: pide `/me/recommendations` y vuelca la estructura sin tokens.
pub async fn recs(api: &AppleMusicClient) -> Res<()> {
    let url = format!("{}/me/recommendations", api.amp_base());
    println!("GET {url}");
    let (status, body) = api.get_raw_status(&url).await?;
    println!("HTTP {status}");
    if (200..300).contains(&status) {
        for l in render_recs(&body) {
            println!("{l}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_recs_shows_attributes_title_and_contents() {
        let body = r#"{"data":[
          {"type":"personal-recommendation","attributes":{"title":{"stringForDisplay":"Hecho para ti"},"u":"https://x/"},
           "relationships":{"contents":{"data":[{"id":"1","type":"albums","attributes":{"name":"Uno"}}]}}},
          {"type":"personal-recommendation","attributes":{}}]}"#;
        let out = render_recs(body).join("\n");
        assert!(out.contains("2 recomendaciones"));
        assert!(out.contains("stringForDisplay"));
        assert!(out.contains(r#"título detectado: Some("Hecho para ti")"#));
        assert!(out.contains("albums: Uno"));
        assert!(out.contains("título detectado: None"));
        assert!(out.contains("Parser: 1 secciones"));
    }

    #[test]
    fn summarize_lists_keys_and_items() {
        let body = r#"{"data":[{"type":"playlists","attributes":{"name":"Chill"}},{"type":"x"}],"next":"/n"}"#;
        let out = summarize(body).join("\n");
        assert!(out.contains("claves: data, next"));
        assert!(out.contains("playlists: Chill"));
        assert!(out.contains("x: -"));
    }

    #[test]
    fn summarize_non_json() {
        assert_eq!(summarize("<html>"), vec!["  (cuerpo no JSON)".to_string()]);
    }

    #[test]
    fn long_titles_are_trimmed() {
        let item: Value = serde_json::json!({"type":"a","attributes":{"title":"x".repeat(100)}});
        assert!(describe_item(&item).chars().count() < 80);
    }
}
