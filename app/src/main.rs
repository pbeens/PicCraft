#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod disk_cache;
mod embedded_keywords;
mod image_loader;
mod model;
mod platform;
mod scanner;
mod tags;
mod theme;
mod ui;

use app::{PicCraftApp, ScreenshotConfig};
use std::path::PathBuf;

fn parse_screenshot_arg() -> Option<(PathBuf, bool)> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot" {
            if let Some(path) = args.next() {
                return Some((PathBuf::from(path), false));
            }
        } else if let Some(rest) = arg.strip_prefix("--screenshot=") {
            if !rest.is_empty() {
                return Some((PathBuf::from(rest), false));
            }
        } else if arg == "--screenshot-tags" {
            if let Some(path) = args.next() {
                return Some((PathBuf::from(path), true));
            }
        } else if let Some(rest) = arg.strip_prefix("--screenshot-tags=") {
            if !rest.is_empty() {
                return Some((PathBuf::from(rest), true));
            }
        }
    }
    None
}

fn main() -> eframe::Result<()> {
    let screenshot_opt = parse_screenshot_arg();
    let is_screenshot_mode = screenshot_opt.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("PicCraft — Photo Organizer & Viewer")
        .with_min_inner_size([840.0, 560.0]);

    if is_screenshot_mode {
        viewport = viewport
            .with_inner_size([1240.0, 800.0])
            .with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    } else {
        let saved_cfg = model::AppConfig::load();
        let (pos, size, maximized) = saved_cfg.sanitized_window_geometry();
        viewport = viewport.with_inner_size(size);
        if let Some(p) = pos {
            viewport = viewport.with_position(p);
        }
        if maximized {
            viewport = viewport.with_maximized(true);
        }
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let screenshot_cfg = screenshot_opt.map(|(output_path, open_tags_demo)| ScreenshotConfig {
        output_path,
        target_frames: 120,
        open_tags_demo,
    });

    eframe::run_native(
        "PicCraft",
        native_options,
        Box::new(move |cc| Ok(Box::new(PicCraftApp::new(cc, screenshot_cfg)))),
    )
}
