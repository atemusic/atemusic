use am_api::*;

#[test] fn license_roundtrip() {
    let req = LicenseRequest { challenge: vec![1,2,3], key_uri: "data:;base64,AAAA".into(), adam_id: "123".into() };
    let b = license_body(&req);
    assert_eq!(b["challenge"], "AQID"); assert_eq!(b["key-system"], "com.widevine.alpha");
    assert_eq!(parse_license(r#"{"license":"AQID","status":0}"#).unwrap(), vec![1,2,3]);
    assert!(matches!(parse_license(r#"{"status":-1002}"#), Err(ApiError::LicenseDenied(-1002))));
}
