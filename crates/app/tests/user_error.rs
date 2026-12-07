use am_api::ApiError;
use app::runtime::BootstrapError;
use app::user_error::{api, bootstrap, cdm_missing, playback, with_detail};
use i18n::{tr_in, Lang};
use player::engine::ErrorKind;
use std::path::PathBuf;

#[test]
fn expired_session_has_its_own_message() {
    assert_eq!(api(&ApiError::UserTokenInvalid), tr_in(Lang::Es, "error-session-expired", &[]));
    assert_eq!(bootstrap(&BootstrapError::Auth), tr_in(Lang::Es, "error-session-expired", &[]));
    assert_eq!(playback(ErrorKind::Auth, "x"), tr_in(Lang::Es, "error-session-expired", &[]));
}

#[test]
fn named_variants_do_not_leak_english_detail() {
    for e in [ApiError::RateLimited, ApiError::NotEditable, ApiError::NotSupported] {
        assert!(!api(&e).contains('('), "{e}");
    }
}

#[test]
fn generic_variant_appends_english_detail_in_parentheses() {
    let s = api(&ApiError::Parse("missing data[0]".into()));
    assert_eq!(s, format!("{} (invalid response: missing data[0])", tr_in(Lang::Es, "error-generic", &[])));
    let s = with_detail("error-generic", &"boom");
    assert!(s.ends_with("(boom)"), "{s}");
}

#[test]
fn cdm_missing_lists_received_paths() {
    let s = cdm_missing(&[PathBuf::from("/x/uno"), PathBuf::from("/y/dos")]);
    assert!(s.contains("/x/uno") && s.contains("/y/dos") && s.contains("ATEMUSIC_WIDEVINE_PATH"), "{s}");
}

#[test]
fn bootstrap_detail_is_kept() {
    assert!(bootstrap(&BootstrapError::Offline("timed out".into())).ends_with("(timed out)"));
}
