use app::renderer_store::*;

#[test]
fn guardar_y_cargar() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("sub").join("renderer");
    save(&f, Renderer::Cairo);
    assert_eq!(load(&f), Renderer::Cairo);
}

#[test]
fn gpu_borra_el_fichero() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("renderer");
    save(&f, Renderer::Cairo);
    save(&f, Renderer::Gpu);
    assert!(!f.exists());
    assert_eq!(load(&f), Renderer::Gpu);
}

#[test]
fn contenido_corrupto_es_gpu() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("renderer");
    assert_eq!(load(&f), Renderer::Gpu); // ausente
    for (bytes, want) in [
        (&b""[..], Renderer::Gpu),
        (b"xx", Renderer::Gpu),
        (b"\xff\xfe\x00\x80", Renderer::Gpu),
        (b"CAIRO\n", Renderer::Cairo),
        (b" cairo ", Renderer::Cairo),
    ] {
        std::fs::write(&f, bytes).unwrap();
        assert_eq!(load(&f), want, "{bytes:?}");
    }
}

#[test]
fn el_entorno_manda() {
    assert_eq!(gsk_renderer_override(Renderer::Cairo, None), Some("cairo"));
    assert_eq!(gsk_renderer_override(Renderer::Cairo, Some("")), Some("cairo"));
    assert_eq!(gsk_renderer_override(Renderer::Cairo, Some("gl")), None);
    assert_eq!(gsk_renderer_override(Renderer::Gpu, None), None);
    assert_eq!(gsk_renderer_override(Renderer::Gpu, Some("")), None);
}
