//! Sin variable de entorno ni token, los comandos que necesitan sesión salen con código 2.
use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_atemusic-spike"))
        .arg("--no-keyring")
        .args(args)
        .env_remove("ATEMUSIC_MEDIA_USER_TOKEN")
        .output()
        .unwrap();
    (out.status.code().unwrap(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn session_commands_exit_2_without_token() {
    let cases: &[&[&str]] = &[
        &["play", "1"],
        &["queue", "1"],
        &["search", "AC/DC"],
        &["library", "playlists"],
        &["library", "albums"],
        &["library", "songs"],
        &["add", "--album", "1"],
        &["playlist", "create", "x"],
        &["playlist", "add", "p.1", "2"],
    ];
    for args in cases {
        let (code, err) = run(args);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains("No hay sesión: ejecuta `atemusic-spike login`"), "{args:?}: {err}");
    }
}
