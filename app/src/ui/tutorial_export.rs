//! Renders the tutorials for the website: an MP4 and a poster picture of each, and the pages
//! that show them, all from the same drawing code and text as the app. No window is opened and
//! none of the user's photos or settings are read. Needs `ffmpeg`.
//!
//! Run from `app/`:  cargo test --release export_tutorials_for_the_website -- --ignored
//! To make only some videos, name them in PICCRAFT_TUTORIALS, such as `rate,pick`. The pages are
//! always written.

use super::*;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const FPS: f32 = 15.0;
const SCALE: f32 = 2.0;
/// Room under the picture for the step number and caption.
const CAPTION_H: f32 = 58.0;

struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

struct Atlas {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

impl Atlas {
    fn update(&mut self, delta: &egui::epaint::ImageDelta) {
        let egui::ImageData::Font(font) = &delta.image else {
            return;
        };
        let colours: Vec<Color32> = font.srgba_pixels(None).collect();
        let [w, h] = font.size;
        match delta.pos {
            None => {
                self.size = [w, h];
                self.pixels = colours;
            }
            Some([x, y]) => {
                for row in 0..h {
                    let to = (y + row) * self.size[0] + x;
                    self.pixels[to..to + w].copy_from_slice(&colours[row * w..(row + 1) * w]);
                }
            }
        }
    }

    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = (u * self.size[0] as f32 - 0.5).max(0.0);
        let y = (v * self.size[1] as f32 - 0.5).max(0.0);
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let get = |x: usize, y: usize| {
            let c = self.pixels[y.min(self.size[1] - 1) * self.size[0] + x.min(self.size[0] - 1)];
            [c.r() as f32, c.g() as f32, c.b() as f32, c.a() as f32]
        };
        let (a, b, c, d) = (get(x0, y0), get(x0 + 1, y0), get(x0, y0 + 1), get(x0 + 1, y0 + 1));
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            (top + (bottom - top) * fy) / 255.0
        })
    }
}

/// Draws egui's triangles the way its GPU shader does: colour times texture, premultiplied.
fn triangle(canvas: &mut Canvas, atlas: &Atlas, clip: Rect, v: [&egui::epaint::Vertex; 3]) {
    let p = v.map(|v| Pos2::new(v.pos.x * SCALE, v.pos.y * SCALE));
    let edge = |a: Pos2, b: Pos2, x: f32, y: f32| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
    let area = edge(p[0], p[1], p[2].x, p[2].y);
    if area.abs() < 1e-6 {
        return;
    }
    let min_x = p.iter().map(|p| p.x).fold(f32::MAX, f32::min).max(clip.min.x * SCALE).max(0.0);
    let max_x = p.iter().map(|p| p.x).fold(f32::MIN, f32::max).min(clip.max.x * SCALE);
    let min_y = p.iter().map(|p| p.y).fold(f32::MAX, f32::min).max(clip.min.y * SCALE).max(0.0);
    let max_y = p.iter().map(|p| p.y).fold(f32::MIN, f32::max).min(clip.max.y * SCALE);
    for py in min_y as usize..(max_y.ceil() as usize).min(canvas.height) {
        for px in min_x as usize..(max_x.ceil() as usize).min(canvas.width) {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let w0 = edge(p[1], p[2], x, y) / area;
            let w1 = edge(p[2], p[0], x, y) / area;
            let w2 = 1.0 - w0 - w1;
            // A hair of slack on one side only, so shared edges are neither gaps nor doubled.
            if w0 < -1e-5 || w1 < -1e-5 || w2 < 1e-5 {
                continue;
            }
            let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
            let t = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
            let texel = atlas.sample(u, t);
            let colour: [f32; 4] = std::array::from_fn(|i| {
                let c = w0 * v[0].color[i] as f32
                    + w1 * v[1].color[i] as f32
                    + w2 * v[2].color[i] as f32;
                c / 255.0 * texel[i]
            });
            let out = &mut canvas.pixels[py * canvas.width + px];
            for i in 0..4 {
                out[i] = colour[i] + out[i] * (1.0 - colour[3]);
            }
        }
    }
}

/// Turns one frame of egui output into RGBA bytes, at `SCALE` times `size`.
fn rasterize(ctx: &egui::Context, atlas: &mut Atlas, output: egui::FullOutput, size: Vec2) -> Vec<u8> {
    for (_, delta) in &output.textures_delta.set {
        atlas.update(delta);
    }
    let mut canvas = Canvas {
        width: (size.x * SCALE) as usize,
        height: (size.y * SCALE) as usize,
        pixels: vec![[0.0, 0.0, 0.0, 1.0]; (size.x * SCALE) as usize * (size.y * SCALE) as usize],
    };
    for primitive in ctx.tessellate(output.shapes, SCALE) {
        if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
            for tri in mesh.indices.chunks_exact(3) {
                let v = [0, 1, 2].map(|i| &mesh.vertices[tri[i] as usize]);
                triangle(&mut canvas, atlas, primitive.clip_rect, v);
            }
        }
    }
    canvas
        .pixels
        .iter()
        .flat_map(|p| p.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8))
        .collect()
}

/// One frame of a tutorial, `t` seconds in, as RGBA bytes.
fn frame(ctx: &egui::Context, atlas: &mut Atlas, tutorial: Tutorial, t: f32) -> Vec<u8> {
    let size = Vec2::new(STAGE.x, STAGE.y + CAPTION_H);
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let mut input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(SCALE);
    let output = ctx.run(input, |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::background());
        let stage = Rect::from_min_size(Pos2::ZERO, STAGE);
        painter.rect_filled(screen, Rounding::ZERO, Color32::from_rgb(0xFA, 0xF9, 0xF6));
        let inner = painter.with_clip_rect(stage);
        let (caption, step) = draw_stage(&inner, stage, tutorial, t);
        painter.text(
            Pos2::new(10.0, STAGE.y + 16.0),
            Align2::LEFT_CENTER,
            format!("Step {} of {}", step.0, step.1),
            FontId::proportional(11.5),
            palette::TEXT_MUTED,
        );
        painter.text(
            Pos2::new(10.0, STAGE.y + 39.0),
            Align2::LEFT_CENTER,
            caption,
            FontId::proportional(15.0),
            palette::TEXT_PRIMARY,
        );
    });
    rasterize(ctx, atlas, output, size)
}

fn ffmpeg(size: (usize, usize), args: &[&str], output: &Path) -> std::process::Child {
    Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", size.0, size.1), "-r", &FPS.to_string(), "-i", "-"])
        .args(args)
        .arg(output)
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg is needed to export the tutorials")
}

fn slug(tutorial: Tutorial) -> &'static str {
    match tutorial {
        Tutorial::WatchFolders => "add-folders",
        Tutorial::OrganizePhotos => "tags-albums-folders",
        Tutorial::CaptionsAndAltText => "captions",
        Tutorial::CompareAndDates => "dates-compare",
        Tutorial::Slideshow => "slideshow",
        Tutorial::OpenPhoto => "open-a-photo",
        Tutorial::ChooseKeepers => "compare-keepers",
        Tutorial::AddRawFiles => "add-raw-files",
        Tutorial::ReviewRawPairs => "review-raw-pairs",
        Tutorial::CorrectColors => "correct-colors",
        Tutorial::ExportCopies => "export-copies",
        Tutorial::RatePhotos => "rate",
        Tutorial::RejectPhotos => "reject",
        Tutorial::PickPhotos => "pick",
    }
}

/// The caption of each step, in order.
fn captions(tutorial: Tutorial) -> Vec<&'static str> {
    let ctx = egui::Context::default();
    let mut steps: Vec<&'static str> = Vec::new();
    for i in 0..=(tutorial.duration() * FPS) as usize + 1 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            // Fonts are only ready from the second frame.
            if i > 0 {
                let stage = Rect::from_min_size(Pos2::ZERO, STAGE);
                let painter = ctx.layer_painter(egui::LayerId::background());
                let (caption, _) = draw_stage(&painter, stage, tutorial, (i - 1) as f32 / FPS);
                if !steps.contains(&caption) {
                    steps.push(caption);
                }
            }
        });
    }
    steps
}

fn write_video(tutorial: Tutorial, folder: &Path) {
    let ctx = egui::Context::default();
    let mut atlas = Atlas { size: [0, 0], pixels: Vec::new() };
    // Fonts are only ready from the second frame.
    frame(&ctx, &mut atlas, tutorial, 0.0);
    let size = ((STAGE.x * SCALE) as usize, ((STAGE.y + CAPTION_H) * SCALE) as usize);
    let mut video = ffmpeg(
        size,
        &["-c:v", "libx264", "-preset", "slow", "-crf", "24", "-pix_fmt", "yuv420p", "-movflags", "+faststart"],
        &folder.join(format!("{}.mp4", slug(tutorial))),
    );
    let mut pipe = video.stdin.take().expect("a pipe to ffmpeg");
    let frames = ((tutorial.duration() + END_PAUSE) * FPS) as usize;
    for i in 0..frames {
        let t = (i as f32 / FPS).min(tutorial.duration());
        let bytes = frame(&ctx, &mut atlas, tutorial, t);
        pipe.write_all(&bytes).expect("ffmpeg stopped reading");
    }
    drop(pipe);
    assert!(video.wait().expect("ffmpeg").success());

    let bytes = frame(&ctx, &mut atlas, tutorial, 3.0);
    let mut poster = ffmpeg(size, &["-frames:v", "1", "-q:v", "3"], &folder.join(format!("{}.jpg", slug(tutorial))));
    poster.stdin.take().expect("a pipe to ffmpeg").write_all(&bytes).expect("poster");
    assert!(poster.wait().expect("ffmpeg").success());
}

/// One line about each tutorial, for its card and its page's description.
fn summary(tutorial: Tutorial) -> &'static str {
    match tutorial {
        Tutorial::WatchFolders => "Choose your folders, watch PicCraft get them ready, and rescan.",
        Tutorial::OrganizePhotos => "Tag photos, put them in an album, and move them into a new folder.",
        Tutorial::CaptionsAndAltText => "Write a caption, add alt text for screen readers, and search captions.",
        Tutorial::CompareAndDates => "Show photos from a range of years, then compare two similar photos side by side.",
        Tutorial::Slideshow => "Play selected photos fullscreen, pause, step and change the speed.",
        Tutorial::OpenPhoto => "Open one photo from Finder or File Explorer, and add its folder if you like.",
        Tutorial::ChooseKeepers => "Zoom in on similar photos, then rate the best and reject the worst.",
        Tutorial::AddRawFiles => "Add a folder's RAW files, which takes time, then pair them with their JPEGs.",
        Tutorial::ReviewRawPairs => "Look at each RAW beside its JPEG, and delete the RAWs you don't need.",
        Tutorial::CorrectColors => "Fix a photo that looks too yellow, blue, green or pink by clicking something white or gray.",
        Tutorial::ExportCopies => "Make smaller copies at any size, without changing your originals.",
        Tutorial::RatePhotos => "Give photos stars, and move on to the next one automatically.",
        Tutorial::RejectPhotos => "Flag the ones you don't want, check them, then delete them together.",
        Tutorial::PickPhotos => "Make a short list, export it, and clear it when you're done.",
    }
}

/// Text for the page: `>` would start a quotation and `<` a tag.
fn markdown(text: &str) -> String {
    // Menus are written `Tools > Settings` in the app, and with an arrow on the website.
    text.replace(" > ", " \u{2192} ").replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The id of a group's heading on the front page.
fn anchor(group: &str) -> String {
    group.to_lowercase().replace(' ', "-")
}

/// The links to each group at the top of the front page, like the features page has.
fn jump_links() -> String {
    let mut groups: Vec<&str> = Tutorial::ALL.iter().map(|t| t.group()).collect();
    groups.dedup();
    groups.iter().map(|g| format!("[{g}](#{})", anchor(g))).collect::<Vec<_>>().join(" ")
}

#[test]
#[ignore = "writes the website's tutorial videos and page; needs ffmpeg"]
fn export_tutorials_for_the_website() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../website");
    let folder = site.join("assets/tutorials");
    std::fs::create_dir_all(&folder).unwrap();

    let pages = site.join("tutorials");
    std::fs::create_dir_all(&pages).unwrap();
    const BY: &str = "<!-- Written by app/src/ui/tutorial_export.rs from the text in the app. Edit it there. -->";

    let mut index = format!(
        "---\npagetitle: \"PicCraft tutorials\"\ndescription: \"Short animations showing how to add your photo folders, organize your photos, add captions and alt text, find and compare photos, add RAW files, correct colors, open and export photos, and play a slideshow.\"\n---\n\n{BY}\n\n::: {{.page-head}}\n# Tutorials\n\n[Short animations that show how to get started. Choose one. They are also in PicCraft, under **Help → Tutorials**.]{{.lead-line}}\n\n::: {{.jump}}\n{}\n:::\n:::\n",
        jump_links(),
    );
    // Four at a time: each one draws every frame here and keeps ffmpeg busy as well.
    let only = std::env::var("PICCRAFT_TUTORIALS").ok();
    let wanted: Vec<Tutorial> = Tutorial::ALL
        .into_iter()
        .filter(|t| only.as_ref().map_or(true, |list| list.split(',').any(|name| name == slug(*t))))
        .collect();
    for four in wanted.chunks(4) {
        std::thread::scope(|scope| {
            for &tutorial in four {
                let folder = &folder;
                scope.spawn(move || write_video(tutorial, folder));
            }
        });
    }
    let mut group = "";
    for (number, tutorial) in Tutorial::ALL.into_iter().enumerate() {
        let steps = captions(tutorial);
        let name = slug(tutorial);
        let title = tutorial.title();
        let (lead, details) = tutorial.intro();

        // The front page: a heading for each group, and a picture card for each tutorial.
        if tutorial.group() != group {
            if !group.is_empty() {
                index += ":::::\n";
            }
            group = tutorial.group();
            index += &format!("\n## {group} {{#{}}}\n\n::::: {{.cards}}\n", anchor(group));
        }
        index += &format!(
            "::: {{.card}}\n![](../assets/tutorials/{name}.jpg)\\\n\n### [{title}]({name}.qmd)\n\n{}\n:::\n\n",
            markdown(summary(tutorial)),
        );

        let mut page = format!(
            "---\npagetitle: \"{title}: PicCraft tutorial\"\ndescription: \"{}\"\n---\n\n{BY}\n\n::: {{.page-head}}\n[[All tutorials](index.qmd)]{{.back}}\n\n# {title}\n\n[{}]{{.lead-line}}\n:::\n\n",
            summary(tutorial),
            markdown(lead),
        );
        page += &format!(
            "```{{=html}}\n<figure class=\"tutorial\">\n<video controls muted playsinline preload=\"none\" width=\"760\" height=\"508\" poster=\"../assets/tutorials/{name}.jpg\" aria-label=\"Animation: {title}\">\n<source src=\"../assets/tutorials/{name}.mp4\" type=\"video/mp4\">\n</video>\n</figure>\n```\n\n## {}\n\n",
            markdown(tutorial.tips().0),
        );
        for (what, why) in details {
            let colon = if what.ends_with('?') { "" } else { ":" };
            page += &format!("- **{}{colon}** {}\n", markdown(what), markdown(why));
        }
        page += "\n::: {.callout-note collapse=\"true\" title=\"The steps in words\"}\n";
        for (i, step) in steps.iter().enumerate() {
            page += &format!("{}. {}\n", i + 1, markdown(step));
        }
        page += ":::\n\nThe animation is a drawing of PicCraft, made to show the steps, so some details differ from the real windows. Some names depend on your computer: `Ctrl` on Windows is `Cmd` on a Mac, and the Recycle Bin is the Trash.\n\n";
        if let Some(next) = Tutorial::ALL.get(number + 1) {
            page += &format!("Next: [{}]({}.qmd)\n", next.title(), slug(*next));
        }
        std::fs::write(pages.join(format!("{name}.qmd")), page).unwrap();
    }
    index += ":::::\n";
    std::fs::write(pages.join("index.qmd"), index).unwrap();
}

/// The website's picture of the export menu: the app's own menu code, opened by a pretend
/// pointer. The `Lightroom` entry is a made-up example. Writes to the release's screenshots.
#[test]
#[ignore = "writes the export menu picture for the website"]
fn export_menu_picture_for_the_website() {
    // The release folder is `0.N.0-beta.N` (see releases/README.md).
    let version = env!("CARGO_PKG_VERSION");
    let beta = version.split('.').nth(1).unwrap_or("0");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../releases/{version}-beta.{beta}/screenshots"));
    std::fs::create_dir_all(&folder).unwrap();
    let folders = crate::export::ExportFolders { current: String::new(), extra: vec!["Lightroom".into()], beside: true, remove_location: false };

    let ctx = egui::Context::default();
    crate::theme::apply_piccraft_style(&ctx);
    let mut atlas = Atlas { size: [0, 0], pixels: Vec::new() };
    let size = Vec2::new(760.0, 420.0);
    let start = Pos2::new(40.0, 40.0);

    let mut clock = 0.0;
    let mut step = |events: Vec<egui::Event>| -> Vec<(String, Rect)> {
        clock += 0.2;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(clock),
            events,
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(SCALE);
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(palette::LIBRARY_CANVAS_BG))
                .show(ctx, |ui| {
                    let area = ui.interact(ui.max_rect(), ui.id().with("photos"), Sense::click());
                    area.context_menu(|ui| {
                        ui.set_min_width(190.0);
                        ui.menu_button("Rate / Flag 3 Photos", |_| {});
                        crate::ui::library_view::export_size_menu(ui, "Export 3 Photos".into(), &folders);
                        ui.menu_button("Add to Album", |_| {});
                    });
                });
        });
        let words: Vec<(String, Rect)> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                _ => None,
            })
            .collect();
        let pixels = rasterize(&ctx, &mut atlas, output, size);
        image::save_buffer(
            folder.join("export-menu-raw.png"),
            &pixels,
            (size.x * SCALE) as u32,
            (size.y * SCALE) as u32,
            image::ColorType::Rgba8,
        )
        .unwrap();
        words
    };
    let at = |words: &[(String, Rect)], label: &str| {
        words
            .iter()
            .find(|w| w.0.starts_with(label))
            .unwrap_or_else(|| panic!("{label} is not showing: {words:?}"))
            .1
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: Default::default(),
    };

    step(vec![]);
    step(vec![egui::Event::PointerMoved(start)]);
    step(vec![button(start, true)]);
    step(vec![button(start, false)]);
    let menu = step(vec![]);
    let export = at(&menu, "Export 3 Photos").center();
    step(vec![egui::Event::PointerMoved(export)]);
    step(vec![]);
    let sizes = step(vec![]);
    let choose = at(&sizes, "Export folder").center();
    // Along the row first, then down, as a hand would, so the submenu stays open.
    step(vec![egui::Event::PointerMoved(Pos2::new(choose.x, export.y))]);
    step(vec![egui::Event::PointerMoved(choose)]);
    step(vec![]);
    let open = step(vec![]);
    for label in ["exports", "Lightroom", "Custom size", "100%", "1200"] {
        println!("{label}: {:?}", at(&open, label));
    }
}
