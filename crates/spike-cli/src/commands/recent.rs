//! `recent added|played`: sondea los endpoints candidatos de «Recently Added/Played».
//! Con `ATEMUSIC_DEBUG_API=1` se traza estado y cuerpo (redactados) de cada petición.
use std::collections::BTreeMap;

use am_api::AppleMusicClient;
use serde_json::Value;

use super::Res;

const ADDED: &[&str] = &[
    "/me/library/recently-added?limit=25",
    "/me/library/recently-added?limit=25&include=catalog",
];
const PLAYED: &[&str] = &[
    "/me/recent/played?limit=10",
    "/me/recent/played/tracks?limit=10",
    "/me/recent/radio-stations?limit=10",
    "/me/history/heavy-rotation?limit=10",
];

pub async fn run(api: &AppleMusicClient, added: bool) -> Res<()> {
    let candidates = if added { ADDED } else { PLAYED };
    for path in candidates {
        match api.probe_get(path).await {
            Ok(v) => println!("OK   {path}  {}", summary(&v)),
            Err(e) => println!("FALLO {path}  {e}"),
        }
    }
    let parsed = if added { api.recently_added().await } else { api.recently_played().await };
    match parsed {
        Ok(items) => {
            println!("Parseado por am-api: {} elemento(s)", items.len());
            for i in items.iter().take(5) {
                println!("  {i:?}");
            }
        }
        Err(e) => println!("am-api: error: {e}"),
    }
    Ok(())
}

/// Nº de elementos de `data`, desglose por `type` y si hay `next`.
fn summary(v: &Value) -> String {
    let data = v.get("data").and_then(Value::as_array);
    let mut types: BTreeMap<&str, usize> = BTreeMap::new();
    for d in data.into_iter().flatten() {
        *types.entry(d.get("type").and_then(Value::as_str).unwrap_or("?")).or_default() += 1;
    }
    format!(
        "data={} tipos={:?} next={}",
        data.map_or(0, Vec::len),
        types,
        v.get("next").is_some()
    )
}
