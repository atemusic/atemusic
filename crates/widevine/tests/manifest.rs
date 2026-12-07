use std::path::Path;
use widevine::{choose_interface, read_manifest};

#[test]
fn parses_manifest_and_chooses_interface() {
    let dir = tempfile::tempdir().unwrap();
    let so_dir = dir.path().join("_platform_specific/linux_x64");
    std::fs::create_dir_all(&so_dir).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/manifest.json"),
        dir.path().join("manifest.json"),
    )
    .unwrap();
    let m = read_manifest(&so_dir.join("libwidevinecdm.so")).unwrap();
    assert_eq!(m.version, "4.10.2830.0");
    assert_eq!(m.interface_versions, vec![10, 11]);
    assert_eq!(m.host_versions, vec![10, 11]);
    assert_eq!(m.module_versions, vec![4]);
    assert_eq!(choose_interface(&m, &[10, 11]), Some(11));
    assert_eq!(choose_interface(&m, &[9]), None);
}

#[test]
fn missing_manifest_is_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(read_manifest(&dir.path().join("x.so")).is_err());
}
