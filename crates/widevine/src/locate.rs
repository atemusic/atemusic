use std::fmt;
use std::path::{Path, PathBuf};

const SO: &str = "libwidevinecdm.so";

#[derive(Debug)]
pub struct LocateError {
    pub searched: Vec<PathBuf>,
}

impl fmt::Display for LocateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "libwidevinecdm.so not found. Searched paths:")?;
        for p in &self.searched {
            writeln!(f, "  {}", p.display())?;
        }
        write!(
            f,
            "Install Google Chrome, or open Firefox once with DRM enabled (or set ATEMUSIC_WIDEVINE_PATH)."
        )
    }
}
impl std::error::Error for LocateError {}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn version_key(p: &Path) -> Vec<u64> {
    p.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .split('.')
        .map(|s| s.parse().unwrap_or(0))
        .collect()
}

/// Rutas candidatas, en orden de preferencia. Los globs se expanden leyendo directorios.
pub fn candidate_paths(root: &Path, home: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.join("opt/google/chrome/WidevineCdm/_platform_specific/linux_x64").join(SO)];

    let mut vers = subdirs(&home.join(".config/google-chrome/WidevineCdm"));
    vers.sort_by_key(|p| std::cmp::Reverse(version_key(p)));
    for v in vers {
        out.push(v.join("_platform_specific/linux_x64").join(SO));
    }

    for base in [
        home.join("snap/firefox/common/.mozilla/firefox"),
        home.join(".mozilla/firefox"),
    ] {
        for profile in subdirs(&base) {
            let mut vers = subdirs(&profile.join("gmp-widevinecdm"));
            vers.sort_by_key(|p| std::cmp::Reverse(version_key(p)));
            for v in vers {
                out.push(v.join(SO));
            }
        }
    }
    out
}

pub fn locate_cdm(
    root: &Path,
    home: &Path,
    env_override: Option<PathBuf>,
) -> Result<PathBuf, LocateError> {
    if let Some(p) = &env_override {
        if p.is_file() {
            return Ok(p.clone());
        }
    }
    let mut searched: Vec<PathBuf> = env_override.into_iter().collect();
    let cands = candidate_paths(root, home);
    for c in &cands {
        if c.is_file() {
            return Ok(c.clone());
        }
    }
    // Para el mensaje de error, listar también los patrones sin expandir.
    searched.extend(cands);
    searched.push(home.join(".config/google-chrome/WidevineCdm/*/_platform_specific/linux_x64").join(SO));
    searched.push(home.join("snap/firefox/common/.mozilla/firefox/*/gmp-widevinecdm/*").join(SO));
    searched.push(home.join(".mozilla/firefox/*/gmp-widevinecdm/*").join(SO));
    Err(LocateError { searched })
}
