//! Incrusta el día (UTC) del commit de origen como `ATEMUSIC_COMMIT_DAY`.
//! `ATEMUSIC_BUILD_TAG` lo pasa el entorno (CI), no este script.
use std::path::{Path, PathBuf};
use std::process::Command;

/// Ruta que git asigna a `name` dentro de `.git` (vale para clones y worktrees),
/// resuelta contra `dir` si es relativa.
fn git_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let out = Command::new("git").args(["rev-parse", "--git-path", name]).current_dir(dir).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    Some(if p.is_absolute() { p } else { dir.join(p) })
}

/// Ficheros cuyo cambio implica un commit nuevo: HEAD, el ref al que apunta y packed-refs.
fn emit_rerun(dir: &Path) {
    let mut watch = vec![git_path(dir, "HEAD"), git_path(dir, "packed-refs")];
    let sym = Command::new("git").args(["rev-parse", "--symbolic-full-name", "HEAD"]).current_dir(dir).output();
    if let Ok(o) = sym {
        let r = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if o.status.success() && r.starts_with("refs/") {
            watch.push(git_path(dir, &r));
        }
    }
    for p in watch.into_iter().flatten() {
        println!("cargo:rerun-if-changed={}", p.display());
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=ATEMUSIC_BUILD_TAG");

    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    emit_rerun(&dir);
    let out = Command::new("git")
        .args(["log", "-1", "--format=%cd", "--date=format-local:%Y%m%d"])
        .env("TZ", "UTC")
        .current_dir(&dir)
        .output();
    // Sin git (o fuera de un repo) no se emite nada: la build nunca avisará.
    if let Ok(o) = out {
        if o.status.success() {
            let day = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit()) {
                println!("cargo:rustc-env=ATEMUSIC_COMMIT_DAY={day}");
            }
        }
    }
}
