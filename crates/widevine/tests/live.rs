use std::path::{Path, PathBuf};
use widevine::*;

#[test]
#[ignore]
fn live_load_cdm() {
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let env = std::env::var_os("ATEMUSIC_WIDEVINE_PATH").map(PathBuf::from);
    let path = match locate_cdm(Path::new("/"), &home, env) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return; // sin CDM instalado no es un fallo
        }
    };
    println!("CDM: {}", path.display());
    let m = read_manifest(&path).unwrap();
    println!("manifest: {m:?}");
    let lib = CdmLibrary::load(&path).unwrap();
    println!("GetCdmVersion: {}", lib.version());
    println!("interfaz elegida: {:?}", choose_interface(&m, &[10, 11]));
}
