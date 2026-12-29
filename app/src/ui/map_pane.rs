//! The map in the Inspector, showing where a photo was taken. The pictures of the map come from
//! OpenStreetMap, whose rules are at <https://operations.osmfoundation.org/policies/tiles/>: only
//! the squares on screen are asked for, each is kept on disk for as long as the server says, and
//! the credit is always shown.
//!
//! Asking for a square tells OpenStreetMap roughly where the photo was taken, so nothing is asked
//! for until the person turns the map on. The photo itself is never sent.

use crate::photo_details::GpsPosition;
use crate::theme::palette;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

const TILE: f64 = 256.0;
const MIN_ZOOM: u8 = 2;
const MAX_ZOOM: u8 = 19;
const START_ZOOM: u8 = 14;
/// Squares kept in memory once they are off the screen.
const MOST_IN_MEMORY: usize = 256;
/// How long a square is used when the server doesn't say. Its rules ask for 7 days or more.
const KEEP_FOR: Duration = Duration::from_secs(7 * 24 * 3600);
/// A square not looked at for this long after it went out of date is deleted.
const FORGET_AFTER: Duration = Duration::from_secs(60 * 24 * 3600);
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// Said before the map is turned on.
pub const NOTICE: &str = "The map comes from OpenStreetMap, which would see roughly where the photo was taken. Your photo is never sent.";
pub const NO_GPS: &str = "This photo has no GPS position, so there is no map to show.";
/// The pane's header for such a photo.
pub const NO_GPS_TITLE: &str = "MAP: NO GPS DATA";

/// A green tick or a red cross after the pane's title, so the colour isn't all there is to go by.
pub fn gps_mark(ui: &Ui, header: Pos2, title: &str, has: bool) {
    let wide = ui.fonts(|f| f.layout_no_wrap(title.into(), FontId::proportional(11.0), Color32::BLACK).size().x);
    let c = header + Vec2::new(19.0 + wide + 12.0, 11.5);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    if has {
        let line = Stroke::new(2.0_f32, Color32::from_rgb(0x2E, 0x8B, 0x3D));
        ui.painter().line_segment([at(-4.5, 0.0), at(-1.5, 3.5)], line);
        ui.painter().line_segment([at(-1.5, 3.5), at(4.5, -4.0)], line);
    } else {
        let line = Stroke::new(2.0_f32, Color32::from_rgb(0xC0, 0x39, 0x2B));
        ui.painter().line_segment([at(-3.5, -3.5), at(3.5, 3.5)], line);
        ui.painter().line_segment([at(-3.5, 3.5), at(3.5, -3.5)], line);
    }
}

/// Zoom level, then the column and row of a square.
type TileId = (u8, u32, u32);

enum Tile {
    Shown(egui::TextureHandle),
    /// Could not be fetched, and when.
    Failed(Instant),
}

/// The squares the screen needs now, most wanted last. Replaced on every frame, so a square that
/// was scrolled past before its turn is never asked for.
#[derive(Default)]
struct Wanted {
    list: Vec<TileId>,
    busy: HashSet<TileId>,
    closed: bool,
}

type Queue = Arc<(Mutex<Wanted>, Condvar)>;

pub struct MapPane {
    /// The middle of the map, as a part of the whole world's width and height.
    center: (f64, f64),
    zoom: u8,
    /// Scrolling that has not added up to a zoom level yet.
    scrolled: f32,
    /// The photo the map was last centred on.
    shown_for: Option<String>,
    /// Shown large over the window.
    pub large: bool,
    /// Where squares are kept. `None` never asks for any, as in tests and pictures of PicCraft.
    folder: Option<PathBuf>,
    tiles: HashMap<TileId, Tile>,
    queue: Queue,
    results: Option<Receiver<(TileId, Option<egui::ColorImage>)>>,
}

/// What the person asked of the pane.
#[derive(Default)]
pub struct MapOutcome {
    pub turn_on: bool,
    pub open_url: Option<String>,
}

impl Drop for MapPane {
    fn drop(&mut self) {
        if let Ok(mut wanted) = self.queue.0.lock() { wanted.closed = true; }
        self.queue.1.notify_all();
    }
}

impl MapPane {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self {
            center: (0.5, 0.5),
            zoom: START_ZOOM,
            scrolled: 0.0,
            shown_for: None,
            large: false,
            folder,
            tiles: HashMap::new(),
            queue: Queue::default(),
            results: None,
        }
    }

    /// The small map in the Inspector. `at` is `None` while the photo is being read.
    pub fn show_small(&mut self, ui: &mut Ui, height: f32, photo: &str, at: Option<GpsPosition>, on: bool) -> MapOutcome {
        let mut out = MapOutcome::default();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let rect = rect.shrink2(Vec2::new(8.0, 4.0));
        let Some(at) = at else {
            self.large = false;
            grey_map(ui, rect);
            return out;
        };
        if !on {
            grey_map(ui, rect);
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)));
            inside.vertical_centered(|ui| {
                ui.label(RichText::new(NOTICE).size(11.5).color(palette::TEXT_PRIMARY));
                ui.add_space(4.0);
                if ui.button("Show the Map").on_hover_text("Turn it off again in Tools > Show GPS Locations On.").clicked() {
                    out.turn_on = true;
                }
            });
            return out;
        }
        self.follow(photo, at);
        self.draw(ui, rect, at, &mut out);
        out
    }

    /// The large map, over everything else until it is closed.
    pub fn show_large(&mut self, ctx: &egui::Context, name: &str, at: GpsPosition) -> MapOutcome {
        let mut out = MapOutcome::default();
        let screen = ctx.screen_rect();
        let mut open = true;
        // A click beside the map closes it too.
        egui::Area::new(egui::Id::new("large_map_behind")).fixed_pos(screen.min).show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(110));
            if resp.clicked() { open = false; }
        });
        egui::Window::new("large_map")
            .title_bar(false)
            .frame(crate::theme::window_frame(&ctx.style()))
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let size = (screen.size() * 0.86 - Vec2::new(0.0, 60.0)).max(Vec2::new(240.0, 160.0));
                ui.set_width(size.x);
                if crate::theme::window_title_bar(ui, &format!("Map: {name}")) { open = false; }
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                self.draw(ui, rect, at, &mut out);
            });
        self.large = open;
        out
    }

    /// Centres the map when another photo is shown, keeping the zoom level.
    fn follow(&mut self, photo: &str, at: GpsPosition) {
        if self.shown_for.as_deref() != Some(photo) {
            self.shown_for = Some(photo.to_string());
            self.center = world(at);
        }
    }

    /// How wide the whole world is, in points.
    fn world_size(&self) -> f64 {
        TILE * f64::from(1u32 << self.zoom)
    }

    /// Zooms in or out by one level, keeping the place under `keep` (from the middle) where it is.
    fn zoom_by(&mut self, step: i8, keep: Vec2) {
        let zoom = self.zoom.saturating_add_signed(step).clamp(MIN_ZOOM, MAX_ZOOM);
        let before = self.world_size();
        self.zoom = zoom;
        let after = self.world_size();
        self.center.0 += f64::from(keep.x) * (1.0 / before - 1.0 / after);
        self.center.1 += f64::from(keep.y) * (1.0 / before - 1.0 / after);
    }

    fn draw(&mut self, ui: &mut Ui, rect: Rect, at: GpsPosition, out: &mut MapOutcome) {
        let id = ui.id().with("map");
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        if resp.dragged() {
            let size = self.world_size();
            self.center.0 -= f64::from(resp.drag_delta().x) / size;
            self.center.1 -= f64::from(resp.drag_delta().y) / size;
        }
        if let Some(pointer) = resp.hover_pos() {
            let keep = pointer - rect.center();
            if resp.double_clicked() { self.zoom_by(1, keep); }
            self.scrolled += ui.input(|i| i.raw_scroll_delta.y);
            // One notch of a mouse wheel is one level, and a trackpad adds up to it.
            while self.scrolled.abs() >= 40.0 {
                self.zoom_by(self.scrolled.signum() as i8, keep);
                self.scrolled = if self.scrolled.abs() >= 80.0 { self.scrolled - 80.0 * self.scrolled.signum() } else { 0.0 };
            }
        } else {
            self.scrolled = 0.0;
        }
        self.center = (self.center.0.rem_euclid(1.0), self.center.1.clamp(0.0, 1.0));

        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(0xDD, 0xDF, 0xDC));
        self.take_results(ui.ctx());
        let size = self.world_size();
        let across = 1i64 << self.zoom;
        let left = self.center.0 * size - f64::from(rect.width()) / 2.0;
        let top = self.center.1 * size - f64::from(rect.height()) / 2.0;
        let mut on_screen = HashSet::new();
        let mut missing = Vec::new();
        for ty in tiles_between(top, rect.height()) {
            if !(0..across).contains(&ty) { continue; }
            for tx in tiles_between(left, rect.width()) {
                let tile = (self.zoom, tx.rem_euclid(across) as u32, ty as u32);
                let place = Rect::from_min_size(
                    rect.min + Vec2::new((tx as f64 * TILE - left) as f32, (ty as f64 * TILE - top) as f32),
                    Vec2::splat(TILE as f32),
                );
                on_screen.insert(tile);
                match self.tiles.get(&tile) {
                    Some(Tile::Shown(texture)) => {
                        painter.image(texture.id(), place, whole(), Color32::WHITE);
                        continue;
                    }
                    Some(Tile::Failed(when)) if when.elapsed() < RETRY_AFTER => {}
                    _ => missing.push((place.center().distance(rect.center()), tile)),
                }
                // A larger square seen before stands in, a little blurred.
                if let Some((texture, uv)) = self.larger(tile) { painter.image(texture, place, uv, Color32::WHITE); }
            }
        }
        // Asked for from the middle outwards. The end of the list goes first.
        missing.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.ask_for(missing.into_iter().map(|(_, tile)| tile).collect(), ui.ctx());
        if self.tiles.len() > MOST_IN_MEMORY + on_screen.len() {
            self.tiles.retain(|tile, _| on_screen.contains(tile));
        }

        // The photo's place. The nearest copy of the world is used when the map goes round.
        let (x, y) = world(at);
        let dx = (x - self.center.0 + 0.5).rem_euclid(1.0) - 0.5;
        pin(&painter, rect.center() + Vec2::new((dx * size) as f32, ((y - self.center.1) * size) as f32));

        self.controls(ui, rect, at, out);
        painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, palette::BORDER_LIGHT));
    }

    fn controls(&mut self, ui: &mut Ui, rect: Rect, at: GpsPosition, out: &mut MapOutcome) {
        let mut corner = ui.new_child(egui::UiBuilder::new()
            .max_rect(rect.shrink(6.0))
            .layout(egui::Layout::right_to_left(egui::Align::Min)));
        corner.spacing_mut().item_spacing.x = 3.0;
        let small = |text: &str| egui::Button::new(RichText::new(text).size(12.0)).min_size(Vec2::new(22.0, 20.0));
        if corner.add(small("+")).on_hover_text("Closer").clicked() { self.zoom_by(1, Vec2::ZERO); }
        if corner.add(small("-")).on_hover_text("Farther").clicked() { self.zoom_by(-1, Vec2::ZERO); }
        if world(at) != self.center && corner.add(small("Center")).on_hover_text("Back to the photo").clicked() {
            self.center = world(at);
        }
        if !self.large && corner.add(small("Enlarge")).on_hover_text("Show the map large for now. Esc closes it.").clicked() {
            self.large = true;
        }

        let credit = ui.painter().layout_no_wrap("\u{a9} OpenStreetMap contributors".into(), FontId::proportional(10.0), Color32::from_rgb(0x22, 0x44, 0x77));
        let place = Rect::from_min_max(rect.max - credit.size() - Vec2::new(8.0, 4.0), rect.max);
        ui.painter().rect_filled(place, Rounding::ZERO, Color32::from_white_alpha(215));
        ui.painter().galley(place.min + Vec2::new(4.0, 2.0), credit, Color32::BLACK);
        let link = ui.interact(place, ui.id().with("map_credit"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("The map's makers and license");
        if link.clicked() { out.open_url = Some("https://www.openstreetmap.org/copyright".into()); }
    }

    /// The part of an already loaded, farther-out square that covers `tile`.
    fn larger(&self, tile: TileId) -> Option<(egui::TextureId, Rect)> {
        (1..=5.min(tile.0)).find_map(|up| {
            let Some(Tile::Shown(texture)) = self.tiles.get(&(tile.0 - up, tile.1 >> up, tile.2 >> up)) else { return None };
            let part = 1.0 / (1u32 << up) as f32;
            let mask = (1u32 << up) - 1;
            let min = Pos2::new((tile.1 & mask) as f32 * part, (tile.2 & mask) as f32 * part);
            Some((texture.id(), Rect::from_min_size(min, Vec2::splat(part))))
        })
    }

    fn take_results(&mut self, ctx: &egui::Context) {
        while let Some(Ok((tile, picture))) = self.results.as_ref().map(|r| r.try_recv()) {
            let tile_now = match picture {
                Some(picture) => Tile::Shown(ctx.load_texture(format!("map{tile:?}"), picture, egui::TextureOptions::LINEAR)),
                None => {
                    ctx.request_repaint_after(RETRY_AFTER);
                    Tile::Failed(Instant::now())
                }
            };
            self.tiles.insert(tile, tile_now);
        }
    }

    fn ask_for(&mut self, tiles: Vec<TileId>, ctx: &egui::Context) {
        let Some(folder) = &self.folder else { return };
        if self.results.is_none() && !tiles.is_empty() {
            let (tx, rx) = channel();
            self.results = Some(rx);
            // Two at a time, as the server's rules expect of one person looking at a map.
            for first in [true, false] {
                let (queue, tx, folder, ctx) = (self.queue.clone(), tx.clone(), folder.clone(), ctx.clone());
                std::thread::spawn(move || {
                    if first { forget_old_tiles(&folder); }
                    fetch_wanted(&queue, &tx, &folder, &ctx);
                });
            }
        }
        if let Ok(mut wanted) = self.queue.0.lock() {
            wanted.list = tiles;
            if !wanted.list.is_empty() { self.queue.1.notify_all(); }
        }
    }
}

fn whole() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// A place as a part of the whole map's width and height, in the projection web maps use.
fn world(at: GpsPosition) -> (f64, f64) {
    let lat = at.latitude.clamp(-85.05, 85.05).to_radians();
    (((at.longitude + 180.0) / 360.0).rem_euclid(1.0), (1.0 - lat.tan().asinh() / std::f64::consts::PI) / 2.0)
}

fn tiles_between(from: f64, length: f32) -> std::ops::RangeInclusive<i64> {
    (from / TILE).floor() as i64..=((from + f64::from(length)) / TILE).floor() as i64
}

fn grey_map(ui: &Ui, rect: Rect) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(0xE6, 0xE5, 0xE2));
    let line = Stroke::new(3.0_f32, Color32::from_rgb(0xEE, 0xED, 0xEB));
    for i in 0..12 {
        let x = rect.left() + i as f32 * 60.0 - 60.0;
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x + 40.0, rect.bottom())], line);
        let y = rect.top() + i as f32 * 42.0 - 20.0;
        painter.line_segment([Pos2::new(rect.left(), y + 14.0), Pos2::new(rect.right(), y - 10.0)], line);
    }
}

/// A map pin whose point is at `at`.
fn pin(painter: &egui::Painter, at: Pos2) {
    let red = Color32::from_rgb(0xC8, 0x2A, 0x2A);
    let head = at - Vec2::new(0.0, 19.0);
    painter.circle_filled(at, 3.0, Color32::from_black_alpha(70));
    painter.add(egui::Shape::convex_polygon(vec![head + Vec2::new(-7.0, 4.0), head + Vec2::new(7.0, 4.0), at], red, Stroke::NONE));
    painter.circle(head, 8.5, red, Stroke::new(1.0_f32, Color32::WHITE));
    painter.circle_filled(head, 3.0, Color32::WHITE);
}

fn tile_path(folder: &Path, (zoom, x, y): TileId) -> PathBuf {
    folder.join(zoom.to_string()).join(x.to_string()).join(format!("{y}.png"))
}

fn fetch_wanted(queue: &Queue, tx: &Sender<(TileId, Option<egui::ColorImage>)>, folder: &Path, ctx: &egui::Context) {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(&format!("PicCraft/{} (+https://piccraft.dev)", env!("CARGO_PKG_VERSION")))
        .build();
    loop {
        let tile = {
            let Ok(mut wanted) = queue.0.lock() else { return };
            loop {
                if wanted.closed { return; }
                let next = wanted.list.iter().rposition(|t| !wanted.busy.contains(t));
                if let Some(i) = next {
                    let tile = wanted.list.remove(i);
                    wanted.busy.insert(tile);
                    break tile;
                }
                let Ok(woken) = queue.1.wait(wanted) else { return };
                wanted = woken;
            }
        };
        let picture = tile_bytes(&agent, folder, tile).and_then(|bytes| {
            let picture = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.to_rgba8();
            let size = [picture.width() as usize, picture.height() as usize];
            Some(egui::ColorImage::from_rgba_unmultiplied(size, &picture))
        });
        if tx.send((tile, picture)).is_err() { return; }
        // Only now, or the next frame could ask for it again before the result is taken.
        if let Ok(mut wanted) = queue.0.lock() {
            wanted.list.retain(|t| *t != tile);
            wanted.busy.remove(&tile);
        }
        ctx.request_repaint();
    }
}

/// A square from the disk while it is up to date, otherwise from OpenStreetMap. A file's time is
/// when it goes out of date. An old one is still used when there is no connection.
fn tile_bytes(agent: &ureq::Agent, folder: &Path, tile: TileId) -> Option<Vec<u8>> {
    let path = tile_path(folder, tile);
    let mark = path.with_extension("etag");
    let kept = std::fs::read(&path).ok();
    let up_to_date = || std::fs::metadata(&path).ok()?.modified().ok().map(|until| until > SystemTime::now());
    if kept.is_some() && up_to_date() == Some(true) { return kept; }

    let (zoom, x, y) = tile;
    let mut request = agent.get(&format!("https://tile.openstreetmap.org/{zoom}/{x}/{y}.png"));
    if kept.is_some() {
        if let Ok(tag) = std::fs::read_to_string(&mark) { request = request.set("If-None-Match", &tag); }
    }
    let Ok(reply) = request.call() else { return kept };
    let until = SystemTime::now() + keep_for(reply.header("cache-control"));
    if reply.status() == 304 {
        set_time(&path, until);
        return kept;
    }
    let tag = reply.header("etag").map(str::to_owned);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(reply.into_reader(), 2_000_000), &mut bytes).ok()?;
    // Only a real picture is kept.
    if image::guess_format(&bytes).ok() != Some(image::ImageFormat::Png) { return kept; }
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_ok() && std::fs::write(&path, &bytes).is_ok() {
            set_time(&path, until);
            match tag {
                Some(tag) => { let _ = std::fs::write(&mark, tag); }
                None => { let _ = std::fs::remove_file(&mark); }
            }
        }
    }
    Some(bytes)
}

fn set_time(path: &Path, time: SystemTime) {
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) { let _ = file.set_modified(time); }
}

fn keep_for(cache_control: Option<&str>) -> Duration {
    cache_control
        .and_then(|text| text.split(',').find_map(|part| part.trim().strip_prefix("max-age=")?.parse().ok()))
        .map_or(KEEP_FOR, |seconds: u64| Duration::from_secs(seconds.min(365 * 24 * 3600)))
}

/// Deletes squares that went out of date long ago, so the folder doesn't grow for ever.
fn forget_old_tiles(folder: &Path) {
    let list = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    for column in list(folder).iter().flat_map(|zoom| list(zoom)) {
        for tile in list(&column).iter().filter(|p| p.extension().is_some_and(|e| e == "png")) {
            let old = std::fs::metadata(tile).and_then(|m| m.modified()).ok()
                .and_then(|until| SystemTime::now().duration_since(until).ok())
                .is_some_and(|past| past > FORGET_AFTER);
            if old {
                let _ = std::fs::remove_file(tile);
                let _ = std::fs::remove_file(tile.with_extension("etag"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TORONTO: GpsPosition = GpsPosition { latitude: 43.6532, longitude: -79.3832 };

    #[test]
    fn a_position_lands_on_the_right_square() {
        let tile = |at, zoom: u8| {
            let (x, y) = world(at);
            let n = f64::from(1u32 << zoom);
            ((x * n) as u32, (y * n) as u32)
        };
        // From OpenStreetMap's own formula.
        assert_eq!(tile(TORONTO, 14), (4579, 5979));
        assert_eq!(tile(GpsPosition { latitude: -33.8568, longitude: 151.2153 }, 10), (942, 614));
        assert_eq!(world(GpsPosition { latitude: 0.0, longitude: 0.0 }), (0.5, 0.5));
        // The poles are off these maps.
        assert!((0.0..=1.0).contains(&world(GpsPosition { latitude: -90.0, longitude: 180.0 }).1));
    }

    #[test]
    fn zooming_keeps_the_place_under_the_pointer() {
        let mut map = MapPane::new(None);
        map.follow("a", TORONTO);
        let keep = Vec2::new(60.0, -35.0);
        let under = |m: &MapPane| (m.center.0 + 60.0 / m.world_size(), m.center.1 - 35.0 / m.world_size());
        let before = under(&map);
        for step in [1, 1, -1, -1, -1] {
            map.zoom_by(step, keep);
            let now = under(&map);
            assert!((now.0 - before.0).abs() < 1e-9 && (now.1 - before.1).abs() < 1e-9);
        }
        for _ in 0..40 { map.zoom_by(1, Vec2::ZERO); }
        assert_eq!(map.zoom, MAX_ZOOM);
        // The same photo leaves a moved map alone, and another one centres it.
        map.center = (0.1, 0.1);
        map.follow("a", TORONTO);
        assert_eq!(map.center, (0.1, 0.1));
        map.follow("b", TORONTO);
        assert_eq!(map.center, world(TORONTO));
    }

    #[test]
    fn squares_are_kept_as_long_as_the_server_says_and_old_ones_go() {
        assert_eq!(keep_for(Some("public, max-age=600")), Duration::from_secs(600));
        assert_eq!(keep_for(None), KEEP_FOR);
        assert_eq!(keep_for(Some("no-store")), KEEP_FOR);
        let folder = std::env::temp_dir().join(format!("piccraft_map_{}", std::process::id()));
        let (new, old) = (tile_path(&folder, (3, 1, 2)), tile_path(&folder, (3, 1, 3)));
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        for path in [&new, &old] { std::fs::write(path, b"x").unwrap(); }
        set_time(&old, SystemTime::now() - FORGET_AFTER - KEEP_FOR);
        // An up-to-date square never goes to the network.
        set_time(&new, SystemTime::now() + KEEP_FOR);
        assert_eq!(tile_bytes(&ureq::agent(), &folder, (3, 1, 2)).unwrap(), b"x");
        forget_old_tiles(&folder);
        assert!(new.exists() && !old.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Fetches the few squares around a public landmark, to see that the server answers and that a
    /// second look comes from the disk: `PICCRAFT_MAP_FOLDER=... cargo test map_server -- --ignored`
    #[test]
    #[ignore]
    fn the_map_server_answers_and_squares_are_reused() {
        let folder = PathBuf::from(std::env::var("PICCRAFT_MAP_FOLDER").unwrap());
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent("photo-map-check/1.0").build();
        let (x, y) = world(TORONTO);
        for (zoom, wide, high) in [(14u8, 3i64, 2i64)] {
            let n = f64::from(1u32 << zoom);
            for tx in -wide..=wide {
                for ty in -high..=high {
                    let tile = (zoom, ((x * n) as i64 + tx) as u32, ((y * n) as i64 + ty) as u32);
                    let bytes = tile_bytes(&agent, &folder, tile).expect("no answer");
                    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 256);
                    let until = std::fs::metadata(tile_path(&folder, tile)).unwrap().modified().unwrap();
                    assert!(until > SystemTime::now());
                }
            }
        }
        // With no way to reach the server, the kept square is still there.
        let nowhere = ureq::AgentBuilder::new().proxy(ureq::Proxy::new("127.0.0.1:9").unwrap()).build();
        let tile = (14, (x * 16384.0) as u32, (y * 16384.0) as u32);
        set_time(&tile_path(&folder, tile), SystemTime::now() - KEEP_FOR);
        assert!(tile_bytes(&nowhere, &folder, tile).is_some());
        set_time(&tile_path(&folder, tile), SystemTime::now() + KEEP_FOR);
    }
}
