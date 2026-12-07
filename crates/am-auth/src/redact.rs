/// Versión segura de un secreto para logs: como mucho los 6 primeros caracteres seguidos de `…`.
pub fn redact(secret: &str) -> String {
    let head: String = secret.chars().take(6).collect();
    format!("{head}…")
}
