use image::imageops::FilterType;
use std::sync::Arc;

/// Embedded PicCraft application icon PNG bytes (`app/assets/icons/piccraft-icon.png`).
pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icons/piccraft-icon.png");

/// Loads and downscales the embedded PicCraft icon into RGBA pixels at `edge × edge`.
fn decode_icon_rgba(edge: u32) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory_with_format(APP_ICON_PNG, image::ImageFormat::Png).ok()?;
    let resized = if img.width() == edge && img.height() == edge {
        img
    } else {
        img.resize_exact(edge, edge, FilterType::Lanczos3)
    };
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

/// Builds the OS window/taskbar/dock icon (`egui::IconData`) from the embedded PNG.
pub fn load_window_icon() -> Option<Arc<egui::IconData>> {
    let (width, height, rgba) = decode_icon_rgba(256)?;
    Some(Arc::new(egui::IconData {
        rgba,
        width,
        height,
    }))
}

/// Uploads the crisp in-app UI icon texture (toolbar badge & About dialog) to `egui`.
pub fn load_ui_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let (width, height, rgba) = decode_icon_rgba(128)?;
    let color_img = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
    Some(ctx.load_texture(
        "piccraft_app_icon",
        color_img,
        egui::TextureOptions::LINEAR,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_app_icon_decodes_to_valid_window_icon_rgba() {
        let icon = load_window_icon().expect("embedded piccraft-icon.png must decode cleanly");
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), (256 * 256 * 4) as usize);
        // Ensure pixels are non-empty (not all zeroes).
        assert!(icon.rgba.iter().any(|&b| b != 0));
    }

    #[test]
    fn windows_ico_asset_contains_valid_multi_size_header() {
        let ico_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("icons")
            .join("piccraft-icon.ico");
        let bytes = std::fs::read(&ico_path).expect("piccraft-icon.ico should exist beside PNG");
        assert!(bytes.len() > 22);
        // ICONDIR: reserved=0, type=1, count >= 4
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 0);
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 1);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]);
        assert!(count >= 4, "expected multi-resolution ICO, got {} entries", count);
    }
}
