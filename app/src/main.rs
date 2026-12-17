#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod albums;
mod app;
mod cache_location;
mod cache_maintenance;
mod diagnostics;
mod disk_cache;
mod embedded_keywords;
mod export;
mod file_ops;
mod icon;
mod image_loader;
mod model;
mod platform;
mod sample_gallery;
mod scanner;
mod search_query;
mod snagit;
mod search_engine;
mod tags;
mod theme;
mod ui;
mod updates;

use app::{PicCraftApp, ScreenshotConfig};
use std::path::PathBuf;

fn parse_cli_args() -> (Option<(PathBuf, bool)>, bool) {
    let mut screenshot = None;
    let mut diagnostics = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--diagnostics" {
            diagnostics = true;
        } else if arg == "--screenshot" {
            if let Some(path) = args.next() {
                screenshot = Some((PathBuf::from(path), false));
            }
        } else if let Some(rest) = arg.strip_prefix("--screenshot=") {
            if !rest.is_empty() {
                screenshot = Some((PathBuf::from(rest), false));
            }
        } else if arg == "--screenshot-tags" {
            if let Some(path) = args.next() {
                screenshot = Some((PathBuf::from(path), true));
            }
        } else if let Some(rest) = arg.strip_prefix("--screenshot-tags=") {
            if !rest.is_empty() {
                screenshot = Some((PathBuf::from(rest), true));
            }
        }
    }
    (screenshot, diagnostics)
}

/// The window size for screenshot runs: `PICCRAFT_SHOT_SIZE` as `1240x720`, else 1240 by 800.
fn screenshot_size() -> [f32; 2] {
    std::env::var("PICCRAFT_SHOT_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some([w.parse().ok()?, h.parse().ok()?])
        })
        .unwrap_or([1240.0, 800.0])
}

fn main() -> eframe::Result<()> {
    let (screenshot_opt, diagnostics_enabled) = parse_cli_args();
    let is_screenshot_mode = screenshot_opt.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("PicCraft — Photo Organizer & Viewer")
        .with_min_inner_size([840.0, 560.0]);
    if let Some(app_icon) = icon::load_window_icon() {
        viewport = viewport.with_icon(app_icon);
    }

    if is_screenshot_mode {
        viewport = viewport
            .with_inner_size(screenshot_size())
            .with_active(false);
        // A large demo picture goes to the top left of the main screen, where it has most room.
        if std::env::var_os("PICCRAFT_SHOT_SIZE").is_some() {
            viewport = viewport.with_position([0.0, 0.0]);
        }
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
        Box::new(move |cc| {
            Ok(Box::new(PicCraftApp::new(
                cc,
                screenshot_cfg,
                diagnostics_enabled,
            )))
        }),
    )
}
