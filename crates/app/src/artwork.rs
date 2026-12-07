//! Reducción de imágenes descargadas: el cargador de la biblioteca (`Library::with_art_shrinker`)
//! las recorta a un tamaño máximo antes de guardarlas en la caché.
use relm4::gtk::{gdk, gio, glib};

/// Reduce una imagen descargada a como mucho `px`×`px` (JPEG), para carátulas sin plantilla de tamaño.
pub fn shrink_artwork(bytes: Vec<u8>, px: u32) -> Option<Vec<u8>> {
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
    let pix = gdk::gdk_pixbuf::Pixbuf::from_stream_at_scale(&stream, px as i32, px as i32, true, gio::Cancellable::NONE).ok()?;
    pix.save_to_bufferv("jpeg", &[("quality", "85")]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrink_artwork_bounds_the_image_to_px() {
        let big = gdk::gdk_pixbuf::Pixbuf::new(gdk::gdk_pixbuf::Colorspace::Rgb, false, 8, 1400, 1400).unwrap();
        let jpg = big.save_to_bufferv("jpeg", &[]).unwrap();
        let small = shrink_artwork(jpg, 150).unwrap();
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(small));
        let pix = gdk::gdk_pixbuf::Pixbuf::from_stream(&stream, gio::Cancellable::NONE).unwrap();
        assert!(pix.width() <= 150 && pix.height() <= 150, "{}x{}", pix.width(), pix.height());
    }
}

