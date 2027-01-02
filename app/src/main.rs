#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod albums;
mod app;
mod pairing;
mod paste;
mod raw_denoise;
mod raw_probe;
mod raw_settings;
mod cache_location;
mod collage;
mod copy_edits;
mod dng_convert;
mod color_profile;
mod cache_maintenance;
mod diagnostics;
mod disk_cache;
mod embedded_keywords;
mod export;
mod file_dialog;
mod file_meta;
mod file_ops;
mod freeze_log;
mod heic;
mod icon;
mod image_loader;
mod import;
#[cfg(target_os = "macos")]
mod large_memory;
mod library_inventory;
#[cfg(target_os = "macos")]
mod mac_open;
mod model;
#[cfg(windows)]
mod open_with;
mod photo_details;
mod noise_reduction;
mod photo_edit;
mod platform;
mod sample_gallery;
mod saved_edits;
mod saved_effects;
mod scanner;
mod search_query;
mod snagit;
mod search_engine;
mod single_instance;
mod tags;
mod theme;
mod tiff_head;
mod ui;
mod updates;
mod versions;
mod web_page;

#[cfg(target_os = "macos")]
#[global_allocator]
static MEMORY: large_memory::LargeMemory = large_memory::LargeMemory;

use app::{PicCraftApp, ScreenshotConfig};
use std::path::PathBuf;

/// The screenshot request, whether `--diagnostics` was given, and a photo to open.
fn parse_cli_args() -> (Option<(PathBuf, bool)>, bool, Option<PathBuf>) {
    let mut screenshot = None;
    let mut photo = None;
    let mut diagnostics = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(raw) = args.next() {
        // A photo's name need not be valid Unicode; options always are.
        let arg = raw.to_str().unwrap_or_default();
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
        } else if !arg.starts_with('-') {
            photo = Some(PathBuf::from(raw));
        }
    }
    (screenshot, diagnostics, photo)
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

/// Becomes the one running PicCraft, or hands `photo` to the one that is and ends this process.
fn claim(folder: &std::path::Path, photo: Option<&std::path::Path>) -> Option<single_instance::Instance> {
    match single_instance::start(folder, photo) {
        single_instance::Start::HandedOver => {
            eprintln!("PicCraft is already running, so it was shown instead.");
            std::process::exit(0);
        }
        single_instance::Start::NoAnswer => {
            eprintln!("PicCraft is already running but didn't answer. Close it and try again.");
            std::process::exit(1);
        }
        single_instance::Start::Run(instance) => instance,
    }
}

fn main() -> eframe::Result<()> {
    heic::register();
    let (screenshot_opt, diagnostics_enabled, photo_to_open) = parse_cli_args();
    let is_screenshot_mode = screenshot_opt.is_some();

    // Screenshot runs change no settings, so they may run beside an open PicCraft.
    let folder = single_instance::default_folder().filter(|_| !is_screenshot_mode);
    // Finder names its files only after a launch is under way. If this launch is just going to
    // pass them to the running copy, wait for them first.
    #[cfg(target_os = "macos")]
    if let Some(folder) = folder.clone().filter(|f| photo_to_open.is_none() && single_instance::is_running(f)) {
        mac_open::with_launch_files(move |files| {
            // `claim` ends the process unless the other copy has just quit.
            let photo = files.into_iter().next_back();
            claim(&folder, photo.as_deref());
            std::process::exit(0);
        });
    }

    let instance = folder.and_then(|f| claim(&f, photo_to_open.as_deref()));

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

    #[cfg(target_os = "macos")]
    if !is_screenshot_mode {
        mac_open::install();
    }

    if !is_screenshot_mode {
        if let Some(folder) = single_instance::default_folder() {
            freeze_log::start(&folder);
        }
    }

    eframe::run_native(
        "PicCraft",
        native_options,
        Box::new(move |cc| {
            let mut app = PicCraftApp::new(cc, screenshot_cfg, diagnostics_enabled);
            #[cfg(target_os = "macos")]
            {
                mac_open::wake_with(cc.egui_ctx.clone());
                mac_open::draw_in_srgb();
            }
            if let Some(instance) = instance {
                app.attach_instance(instance, cc.egui_ctx.clone());
            }
            if let Some(path) = photo_to_open {
                app.open_from_command_line(&path);
            }
            Ok(Box::new(app))
        }),
    )
}
