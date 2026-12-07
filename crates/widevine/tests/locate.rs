use widevine::locate_cdm;

fn touch(p: &std::path::Path) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b"").unwrap();
}

#[test]
fn prefers_env_then_system_chrome() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let so = root.path().join("opt/google/chrome/WidevineCdm/_platform_specific/linux_x64/libwidevinecdm.so");
    touch(&so);
    assert_eq!(locate_cdm(root.path(), home.path(), None).unwrap(), so);
    let env = home.path().join("custom.so");
    touch(&env);
    assert_eq!(locate_cdm(root.path(), home.path(), Some(env.clone())).unwrap(), env);
}

#[test]
fn finds_snap_firefox() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let so = home.path().join("snap/firefox/common/.mozilla/firefox/abc.default/gmp-widevinecdm/4.10.2830.0/libwidevinecdm.so");
    touch(&so);
    assert_eq!(locate_cdm(root.path(), home.path(), None).unwrap(), so);
}

#[test]
fn chrome_config_picks_highest_version() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let base = home.path().join(".config/google-chrome/WidevineCdm");
    touch(&base.join("4.9.0.0/_platform_specific/linux_x64/libwidevinecdm.so"));
    let hi = base.join("4.10.2830.0/_platform_specific/linux_x64/libwidevinecdm.so");
    touch(&hi);
    assert_eq!(locate_cdm(root.path(), home.path(), None).unwrap(), hi);
}

#[test]
fn none_lists_searched_paths() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let e = locate_cdm(root.path(), home.path(), None).unwrap_err();
    let s = e.to_string();
    assert!(s.contains("opt/google/chrome/WidevineCdm"));
    assert!(s.contains("gmp-widevinecdm"));
    assert!(s.contains("Install Google Chrome"));
}
