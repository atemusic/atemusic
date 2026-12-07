//! Pruebas contra el CDM real instalado (todas `#[ignore]`).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use widevine::*;

/// El CDM real no admite dos instancias simultáneas en el mismo proceso.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Datos PSSH de Widevine (protobuf `WidevinePsshData`) sintéticos: key_id de
/// prueba (campo 2), provider "widevine_test" (campo 3) y content_id (campo 4).
/// El CDM no valida el key_id contra ningún servidor al generar el reto.
fn test_pssh_data() -> Vec<u8> {
    let mut v = vec![0x12, 0x10];
    v.extend_from_slice(&[0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0, 0xf0, 0x01]);
    v.push(0x1a);
    v.push(13);
    v.extend_from_slice(b"widevine_test");
    v.push(0x22);
    v.push(8);
    v.extend_from_slice(b"atemusic");
    v
}

#[test]
#[ignore]
fn live_creates_session_with_public_test_pssh() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let env = std::env::var_os("ATEMUSIC_WIDEVINE_PATH").map(PathBuf::from);
    let path = locate_cdm(Path::new("/"), &home, env).expect("CDM instalado");
    let m = read_manifest(&path).unwrap();
    let iface = choose_interface(&m, &[10]).expect("interfaz 10 soportada");
    let lib = Arc::new(CdmLibrary::load(&path).unwrap());
    println!("CDM {} interfaz {iface}", lib.version());
    let dir = tempfile::tempdir().unwrap();
    let cdm = Cdm::new(lib, iface, dir.path()).expect("Cdm::new");
    let pssh = wrap_pssh(types::WIDEVINE_SYSTEM_ID, &test_pssh_data());
    let res = cdm.create_session(&pssh);
    let (sid, challenge) = match res {
        Ok(x) => x,
        Err(e) => panic!("create_session falló: {e:?}"),
    };
    println!("sesión {sid}, reto de {} bytes", challenge.len());
    assert!(challenge.len() > 100);
}

fn open_cdm(dir: &Path) -> Cdm {
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let env = std::env::var_os("ATEMUSIC_WIDEVINE_PATH").map(PathBuf::from);
    let path = locate_cdm(Path::new("/"), &home, env).expect("CDM instalado");
    let m = read_manifest(&path).unwrap();
    let iface = choose_interface(&m, &[10]).expect("interfaz 10 soportada");
    let lib = Arc::new(CdmLibrary::load(&path).unwrap());
    Cdm::new(lib, iface, dir).expect("Cdm::new")
}

#[test]
#[ignore]
fn live_two_sessions_and_close() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let cdm = open_cdm(dir.path());
    let events = cdm.events().expect("primera llamada a events");
    assert!(cdm.events().is_err(), "la segunda llamada debe fallar");
    let pssh = wrap_pssh(types::WIDEVINE_SYSTEM_ID, &test_pssh_data());
    let (s1, c1) = cdm.create_session(&pssh).expect("sesión 1");
    let (s2, c2) = cdm.create_session(&pssh).expect("sesión 2");
    assert_ne!(s1, s2);
    assert!(c1.len() > 100 && c2.len() > 100);
    cdm.close_session(&s1).expect("cerrar 1");
    cdm.close_session(&s2).expect("cerrar 2");
    let mut closed = 0;
    while let Ok(ev) = events.recv_timeout(std::time::Duration::from_secs(2)) {
        if matches!(ev, CdmEvent::SessionClosed { .. }) {
            closed += 1;
        }
    }
    assert_eq!(closed, 2);
}
