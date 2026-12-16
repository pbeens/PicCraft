//! Renders the tutorials for the website: an MP4 and a poster picture of each, and the page
//! that shows them, all from the same drawing code and text as the app. No window is opened and
//! none of the user's photos or settings are read. Needs `ffmpeg`.
//!
//! Run from `app/`:  cargo test --release export_tutorials_for_the_website -- --ignored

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

/// One frame of a tutorial, `t` seconds in, as RGBA bytes.
fn frame(ctx: &egui::Context, atlas: &mut Atlas, tutorial: Tutorial, t: f32) -> (Vec<u8>, &'static str) {
    let size = Vec2::new(STAGE.x, STAGE.y + CAPTION_H);
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let mut input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(SCALE);
    let mut said = "";
    let output = ctx.run(input, |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::background());
        let stage = Rect::from_min_size(Pos2::ZERO, STAGE);
        painter.rect_filled(screen, Rounding::ZERO, Color32::from_rgb(0xFA, 0xF9, 0xF6));
        let inner = painter.with_clip_rect(stage);
        let (caption, step) = draw_stage(&inner, stage, tutorial, t);
        said = caption;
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
    let bytes = canvas
        .pixels
        .iter()
        .flat_map(|p| p.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8))
        .collect();
    (bytes, said)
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
        Tutorial::RatePhotos => "rate",
        Tutorial::RejectPhotos => "reject",
        Tutorial::PickPhotos => "pick",
    }
}

fn write_video(tutorial: Tutorial, folder: &Path) -> Vec<&'static str> {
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
    let mut steps: Vec<&'static str> = Vec::new();
    let frames = ((tutorial.duration() + END_PAUSE) * FPS) as usize;
    for i in 0..frames {
        let t = (i as f32 / FPS).min(tutorial.duration());
        let (bytes, caption) = frame(&ctx, &mut atlas, tutorial, t);
        if !steps.contains(&caption) {
            steps.push(caption);
        }
        pipe.write_all(&bytes).expect("ffmpeg stopped reading");
    }
    drop(pipe);
    assert!(video.wait().expect("ffmpeg").success());

    let (bytes, _) = frame(&ctx, &mut atlas, tutorial, 3.0);
    let mut poster = ffmpeg(size, &["-frames:v", "1", "-q:v", "3"], &folder.join(format!("{}.jpg", slug(tutorial))));
    poster.stdin.take().expect("a pipe to ffmpeg").write_all(&bytes).expect("poster");
    assert!(poster.wait().expect("ffmpeg").success());
    steps
}

/// Text for the page: `>` would start a quotation and `<` a tag.
fn markdown(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[test]
#[ignore = "writes the website's tutorial videos and page; needs ffmpeg"]
fn export_tutorials_for_the_website() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../website");
    let folder = site.join("assets/tutorials");
    std::fs::create_dir_all(&folder).unwrap();

    let mut page = String::from(
        "---\npagetitle: \"PicCraft tutorials\"\ndescription: \"Short animations showing how to add your photo folders, and how to rate, reject and pick photos.\"\n---\n\n<!-- Written by app/src/ui/tutorial_export.rs from the text in the app. Edit it there. -->\n\n::: {.page-head}\n# Tutorials\n\n[Short animations that show how to get started. They are also in PicCraft, under **Help → Tutorials**.]{.lead-line}\n:::\n\n",
    );
    let mut group = "";
    for tutorial in Tutorial::ALL {
        let steps = write_video(tutorial, &folder);
        if tutorial.group() != group {
            group = tutorial.group();
            page += &format!("## {group}\n\n");
        }
        let name = slug(tutorial);
        let title = tutorial.title();
        let (lead, details) = tutorial.intro();
        page += &format!("### {title} {{#{name}}}\n\n{}\n\n", markdown(lead));
        page += &format!(
            "```{{=html}}\n<figure class=\"tutorial\">\n<video controls muted playsinline preload=\"none\" width=\"760\" height=\"508\" poster=\"../assets/tutorials/{name}.jpg\" aria-label=\"Animation: {title}\">\n<source src=\"../assets/tutorials/{name}.mp4\" type=\"video/mp4\">\n</video>\n</figure>\n```\n\n",
        );
        for (what, why) in details {
            let colon = if what.ends_with('?') { "" } else { ":" };
            page += &format!("- **{}{colon}** {}\n", markdown(what), markdown(why));
        }
        page += "\n::: {.callout-note collapse=\"true\" title=\"The steps in words\"}\n";
        for (i, step) in steps.iter().enumerate() {
            page += &format!("{}. {}\n", i + 1, markdown(step));
        }
        page += ":::\n\n";
    }
    page += "The animations are drawings of PicCraft, made to show the steps, so some details differ from the real windows. They were made on a Mac: on Windows, use `Ctrl` where they say `Cmd`, and the Recycle Bin where they say Trash.\n";
    std::fs::create_dir_all(site.join("tutorials")).unwrap();
    std::fs::write(site.join("tutorials/index.qmd"), page).unwrap();
}
