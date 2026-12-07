use app::runtime::load_cdm_with;
use app::vm::onboarding::Onboarding;
use std::path::PathBuf;
use widevine::LocateError;

#[test]
fn onboarding_without_session_shows_login() {
    let o = Onboarding::start(None);
    assert!(matches!(o, Onboarding::NeedsLogin));
    assert!(o.shows_login());
}

#[test]
fn onboarding_token_moves_to_ready() {
    let mut o = Onboarding::start(None);
    o.begin();
    assert!(matches!(o, Onboarding::LoggingIn));
    o.on_token("tok".into());
    assert!(!o.shows_login());
    match o {
        Onboarding::Ready(s) => assert_eq!(s.media_user_token, "tok"),
        _ => panic!("debía estar Ready"),
    }
}

#[test]
fn onboarding_error_allows_retry() {
    let mut o = Onboarding::start(None);
    o.begin();
    o.on_error("fallo".into());
    assert!(o.shows_login());
    o.begin();
    assert!(matches!(o, Onboarding::LoggingIn));
}

#[test]
fn play_without_cdm_reports_paths() {
    let locate = || -> Result<PathBuf, LocateError> {
        Err(LocateError { searched: vec![PathBuf::from("/x/uno/libwidevinecdm.so"), PathBuf::from("/y/dos")] })
    };
    let msg = match load_cdm_with(locate) {
        Err(m) => m,
        Ok(_) => panic!("no debía cargar"),
    };
    assert!(msg.contains("/x/uno/libwidevinecdm.so") && msg.contains("/y/dos"), "{msg}");
}
