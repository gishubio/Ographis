//! The pictures of Ographis itself: the icon of the window and the picture at the top of the
//! About window. Both are drawn in assets/brand and made into PNG by tools/make_icons.py,
//! which also makes the icon of the programs on Windows.

use eframe::egui;

/// The icon, 256 pixels square.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/brand/ographis-256.png");

/// The picture of the About window, at twice the size it is shown.
pub const ABOUT_PNG: &[u8] = include_bytes!("../assets/brand/about.png");

/// The icon of the window, in the title bar and the taskbar.
pub fn window_icon() -> egui::IconData {
    match image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png) {
        Ok(img) => {
            let img = img.to_rgba8();
            egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
        }
        Err(_) => egui::IconData::default(),
    }
}

/// The picture of the About window, as a texture, made the first time it is asked for.
pub fn about_picture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::new("about-picture");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory_with_format(ABOUT_PNG, image::ImageFormat::Png).ok()?.to_rgba8();
    let color = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let texture = ctx.load_texture("about-picture", color, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_and_the_picture_of_about_are_pictures() {
        let icon = window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        let about = image::load_from_memory_with_format(ABOUT_PNG, image::ImageFormat::Png).unwrap();
        assert_eq!((about.width(), about.height()), (760, 300));
        // The icon of the programs on Windows holds every size, from 16 to 256 pixels.
        let ico = include_bytes!("../assets/brand/ographis.ico");
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 6);
    }
}
