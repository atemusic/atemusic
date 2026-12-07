use widevine::{is_pssh_box, wrap_pssh};

#[test]
fn wraps_raw_widevine_data_in_pssh() {
    let wv = [
        0xed, 0xef, 0x8b, 0xa9, 0x79, 0xd6, 0x4a, 0xce, 0xa3, 0xc8, 0x27, 0xdc, 0xd5, 0x1d, 0x21,
        0xed,
    ];
    let b = wrap_pssh(wv, &[9, 9]);
    assert_eq!(&b[4..8], b"pssh");
    assert_eq!(b.len(), 34); // 8 cabecera + 4 versión/flags + 16 system ID + 4 tamaño + 2 datos
    assert_eq!(u32::from_be_bytes(b[0..4].try_into().unwrap()), 34);
    assert!(is_pssh_box(&b));
    assert!(!is_pssh_box(&[9, 9]));
}
