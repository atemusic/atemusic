use crate::WidevineError;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdmManifest {
    pub version: String,
    pub interface_versions: Vec<u32>,
    pub host_versions: Vec<u32>,
    pub module_versions: Vec<u32>,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    version: String,
    #[serde(rename = "x-cdm-interface-versions", default)]
    iface: String,
    #[serde(rename = "x-cdm-host-versions", default)]
    host: String,
    #[serde(rename = "x-cdm-module-versions", default)]
    module: String,
}

fn nums(s: &str) -> Vec<u32> {
    s.split(',').filter_map(|x| x.trim().parse().ok()).collect()
}

/// Busca `manifest.json` en el directorio de la `.so` y hasta 3 niveles por encima.
pub fn read_manifest(cdm_path: &Path) -> Result<CdmManifest, WidevineError> {
    let mut dir = cdm_path.parent();
    for _ in 0..4 {
        let Some(d) = dir else { break };
        let f = d.join("manifest.json");
        if f.is_file() {
            let raw: Raw = serde_json::from_slice(&std::fs::read(&f)?)
                .map_err(|e| WidevineError::ManifestInvalid(e.to_string()))?;
            return Ok(CdmManifest {
                version: raw.version,
                interface_versions: nums(&raw.iface),
                host_versions: nums(&raw.host),
                module_versions: nums(&raw.module),
            });
        }
        dir = d.parent();
    }
    Err(WidevineError::ManifestNotFound(cdm_path.display().to_string()))
}

/// Mayor versión de interfaz común entre el CDM y las que implementamos.
pub fn choose_interface(manifest: &CdmManifest, supported: &[u32]) -> Option<u32> {
    manifest
        .interface_versions
        .iter()
        .copied()
        .filter(|v| supported.contains(v))
        .max()
}
