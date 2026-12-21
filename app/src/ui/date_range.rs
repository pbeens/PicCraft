//! The date range: the toolbar's **Dates** panel, the filtering, and the one-time scan banner.
//!
//! Each photo's date is the first of: an ISO date in its file name; the date read from inside the
//! photo (EXIF Date Taken, else the XMP created date), kept in the cache index by the background
//! metadata pass; an ISO date in its folder name; the file's modified date. After an update the
//! cache has no dates yet, so that pass reads them once, and the banner shows its progress.

use crate::image_loader::ImageCache;
use crate::model::PhotoItem;
use crate::theme::{self, palette};
use chrono::{Datelike, NaiveDate, TimeZone};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

/// How often dates are re-read from the cache while the one-time scan is running.
const REFRESH_EVERY: Duration = Duration::from_secs(2);

/// The first and last day wanted, either of which may be open.
pub type Range = (Option<NaiveDate>, Option<NaiveDate>);

fn last_day_of_month(year: i32, month: u32) -> Option<NaiveDate> {
    let (y, m) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    NaiveDate::from_ymd_opt(y, m, 1)?.pred_opt()
}

/// Reads `2024`, `2024-07` or `2024-07-14` as the first and last day it covers.
fn parse_period(text: &str) -> Option<(NaiveDate, NaiveDate)> {
    let parts: Vec<&str> = text.trim().split('-').collect();
    let year: i32 = parts.first().filter(|p| p.len() == 4)?.parse().ok()?;
    match parts.as_slice() {
        [_] => Some((
            NaiveDate::from_ymd_opt(year, 1, 1)?,
            NaiveDate::from_ymd_opt(year, 12, 31)?,
        )),
        [_, m] => {
            let month = m.parse().ok()?;
            Some((NaiveDate::from_ymd_opt(year, month, 1)?, last_day_of_month(year, month)?))
        }
        [_, m, d] => {
            let day = NaiveDate::from_ymd_opt(year, m.parse().ok()?, d.parse().ok()?)?;
            Some((day, day))
        }
        _ => None,
    }
}

/// The first ISO date in a file or folder name: `2024-07-12`, `20240712`, or `1975-06`.
fn date_in_name(name: &str) -> Option<NaiveDate> {
    let b = name.as_bytes();
    let digits = |from: usize, len: usize| -> Option<u32> {
        let s = b.get(from..from + len)?;
        s.iter()
            .all(u8::is_ascii_digit)
            .then(|| s.iter().fold(0, |n, c| n * 10 + u32::from(c - b'0')))
    };
    let not_digit = |i: usize| b.get(i).is_none_or(|c| !c.is_ascii_digit());
    let sane = |y: u32, m: u32, d: u32| {
        NaiveDate::from_ymd_opt(y as i32, m, d).filter(|_| (1900..=2100).contains(&y))
    };

    (0..b.len()).find_map(|i| {
        if i > 0 && b[i - 1].is_ascii_digit() {
            return None;
        }
        let year = digits(i, 4)?;
        if b.get(i + 4) == Some(&b'-') {
            let month = digits(i + 5, 2)?;
            if b.get(i + 7) == Some(&b'-') {
                if let Some(day) = digits(i + 8, 2).filter(|_| not_digit(i + 10)) {
                    return sane(year, month, day);
                }
            }
            return sane(year, month, 1).filter(|_| not_digit(i + 7));
        }
        let (month, day) = (digits(i + 4, 2)?, digits(i + 6, 2)?);
        sane(year, month, day).filter(|_| not_digit(i + 8))
    })
}

/// Reads the day from a cached date such as `2024-07-12` or `2024-07-12 18:45`.
fn day_of_taken(taken: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(taken.get(..10)?, "%Y-%m-%d").ok()
}

fn date_of(photo: &PhotoItem, taken: Option<&str>) -> Option<NaiveDate> {
    date_in_name(&photo.filename)
        .or_else(|| taken.and_then(day_of_taken))
        .or_else(|| date_in_name(&photo.folder_name))
        .or_else(|| {
            chrono::Local
                .timestamp_opt(photo.modified_secs, 0)
                .single()
                .map(|t| t.date_naive())
        })
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub struct DateRangeState {
    pub open: bool,
    /// Where the panel opens: under the toolbar's Dates button.
    pub anchor: egui::Pos2,
    from: String,
    to: String,
    /// The end the next click on a year or month sets: the one last clicked, then the other.
    picking_to: bool,
    /// The year whose months are listed.
    expanded: Option<i32>,
    /// Each photo's date, indexed like the photo list, and the list generation it was made for.
    dates: Vec<Option<NaiveDate>>,
    dates_generation: Option<u64>,
    /// Bumped whenever `dates` change, so filters built from them know to rebuild.
    version: u64,
    last_refresh: Option<Instant>,
    /// Dates in the cache may have changed since `dates` was made.
    stale: bool,
    /// The one-time scan: photos still to read and photos it started with, as last reported.
    scan: Option<(usize, usize)>,
    /// Photos whose thumbnails are still being made; their dates arrive with the thumbnail.
    thumbs_left: usize,
    scan_paused: bool,
    /// The scan ran during this session, so its "all done" notice is due.
    scan_seen: bool,
    banner_closed: bool,
}

impl Default for DateRangeState {
    fn default() -> Self {
        Self {
            open: false,
            anchor: egui::Pos2::ZERO,
            from: String::new(),
            to: String::new(),
            picking_to: false,
            expanded: None,
            dates: Vec::new(),
            dates_generation: None,
            version: 0,
            last_refresh: None,
            stale: false,
            scan: None,
            thumbs_left: 0,
            scan_paused: false,
            scan_seen: false,
            banner_closed: false,
        }
    }
}

impl DateRangeState {
    pub fn range(&self) -> Option<Range> {
        let from = parse_period(&self.from).map(|p| p.0);
        let to = parse_period(&self.to).map(|p| p.1);
        (from.is_some() || to.is_some()).then_some((from, to))
    }

    /// What a filter built from the range depends on: the range and the dates behind it.
    pub fn key(&self) -> Option<(Range, u64)> {
        self.range().map(|r| (r, self.version))
    }

    pub fn clear(&mut self) {
        self.from.clear();
        self.to.clear();
        self.picking_to = false;
    }

    /// Such as `2019 to 2021-06`, for the toolbar button and the FILTERED label.
    pub fn summary(&self) -> Option<String> {
        self.range()?;
        let ok = |s: &str| parse_period(s).map(|_| s.trim().to_string());
        Some(match (ok(&self.from), ok(&self.to)) {
            (Some(a), Some(b)) if a == b => a,
            (Some(a), Some(b)) => format!("{a} to {b}"),
            (Some(a), None) => format!("from {a}"),
            (None, Some(b)) => format!("up to {b}"),
            (None, None) => return None,
        })
    }

    /// Re-reads every photo's date when the photo list changed, or, while the scan runs, every
    /// couple of seconds. `force` skips the wait (the scan has just finished).
    fn refresh_dates(&mut self, photos: &[PhotoItem], generation: u64, cache: &ImageCache, force: bool) {
        let same_list = self.dates_generation == Some(generation) && self.dates.len() == photos.len();
        let due = self.stale
            && (force || self.last_refresh.is_none_or(|t| t.elapsed() >= REFRESH_EVERY));
        if same_list && !due {
            return;
        }
        let taken = cache.taken_dates(photos);
        let dates: Vec<Option<NaiveDate>> = photos
            .iter()
            .zip(&taken)
            .map(|(p, t)| date_of(p, t.as_deref()))
            .collect();
        if dates != self.dates {
            self.version += 1;
            self.dates = dates;
        }
        self.dates_generation = Some(generation);
        self.last_refresh = Some(Instant::now());
        self.stale = false;
    }

    /// Called every frame: follows the one-time scan and keeps the dates fresh while it runs.
    /// Returns true if the filter should be rebuilt.
    pub fn update(
        &mut self,
        cache: &ImageCache,
        photos: &[PhotoItem],
        generation: u64,
        thumbs_left: usize,
    ) {
        let scan = cache.date_scan();
        if scan.is_some() {
            self.scan_seen = true;
            self.banner_closed = false;
        }
        let finished = self.scan.is_some() && scan.is_none();
        if scan != self.scan || thumbs_left != self.thumbs_left {
            self.stale = true;
        }
        self.scan = scan;
        self.thumbs_left = thumbs_left;
        if (self.range().is_some() || self.open) && (self.stale || finished) {
            self.refresh_dates(photos, generation, cache, finished);
        }
    }

    /// Which photos fall in the range, indexed like `photos`.
    pub fn mask(&mut self, photos: &[PhotoItem], generation: u64, cache: &ImageCache) -> Option<Vec<bool>> {
        let (from, to) = self.range()?;
        self.refresh_dates(photos, generation, cache, false);
        Some(
            self.dates
                .iter()
                .map(|d| d.is_some_and(|d| from.is_none_or(|f| d >= f) && to.is_none_or(|t| d <= t)))
                .collect(),
        )
    }

    fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// True while some photos may still be dated by file name or modified date only.
    fn reading(&self) -> bool {
        self.scan.is_some() || self.thumbs_left > 0
    }

    /// A click on a year or month sets the end last clicked (From or To), then moves on to the
    /// other. Shift-click stretches the range to take it in. A From after To (or a To before
    /// From) moves the other end too, so the range is never backwards.
    fn pick(&mut self, period: String, stretch: bool) {
        let Some((start, end)) = parse_period(&period) else {
            return;
        };
        if stretch && self.range().is_some() {
            if parse_period(&self.from).is_none_or(|(f, _)| start < f) {
                self.from = period.clone();
            }
            if parse_period(&self.to).is_none_or(|(_, t)| end > t) {
                self.to = period;
            }
            return;
        }
        if self.picking_to {
            if parse_period(&self.from).is_some_and(|(f, _)| end < f) {
                self.from = period.clone();
            }
            self.to = period;
        } else {
            if parse_period(&self.to).is_some_and(|(_, t)| start > t) {
                self.to = period.clone();
            }
            self.from = period;
        }
        self.picking_to = !self.picking_to;
    }

    pub fn show_panel(
        &mut self,
        ctx: &egui::Context,
        photos: &[PhotoItem],
        generation: u64,
        cache: &ImageCache,
    ) {
        if !self.open {
            return;
        }
        let below = self.anchor;
        self.refresh_dates(photos, generation, cache, false);
        let mut years: BTreeMap<i32, [usize; 12]> = BTreeMap::new();
        for d in self.dates.iter().flatten() {
            years.entry(d.year()).or_insert([0; 12])[d.month0() as usize] += 1;
        }
        let biggest = years.values().map(|m| m.iter().sum::<usize>()).max().unwrap_or(1);

        egui::Window::new("Date range")
            .title_bar(false)
            .frame(theme::window_frame(&ctx.style()))
            .resizable(false)
            .collapsible(false)
            .fixed_pos(below)
            .show(ctx, |ui| {
                if theme::window_title_bar(ui, "Show photos from") {
                    self.open = false;
                }
                theme::window_body(ui, |ui| {
                    ui.set_width(320.0);
                    ui.horizontal(|ui| {
                        let accent = egui::Stroke::new(2.0_f32, palette::ALIST_SELECTED);
                        let quiet = egui::Stroke::new(2.0_f32, egui::Color32::TRANSPARENT);
                        let field = |ui: &mut egui::Ui, text: &mut String, active: bool| {
                            egui::Frame::none()
                                .stroke(if active { accent } else { quiet })
                                .rounding(egui::Rounding::same(4.0))
                                .inner_margin(egui::Margin::same(1.0))
                                .show(ui, |ui| {
                                    ui.add(egui::TextEdit::singleline(text).desired_width(96.0))
                                })
                                .inner
                        };
                        ui.label("From");
                        if field(ui, &mut self.from, !self.picking_to).gained_focus() {
                            self.picking_to = false;
                        }
                        ui.add_space(8.0);
                        ui.label("To");
                        if field(ui, &mut self.to, self.picking_to).gained_focus() {
                            self.picking_to = true;
                        }
                    });
                    let bad = [&self.from, &self.to]
                        .iter()
                        .any(|s| !s.trim().is_empty() && parse_period(s).is_none());
                    let backwards = matches!(self.range(), Some((Some(f), Some(t))) if f > t);
                    let (note, colour) = if backwards {
                        ("From is after To.", egui::Color32::from_rgb(0xA6, 0x3A, 0x33))
                    } else {
                        (
                            "Type a year, month or day: 2024, 2024-07 or 2024-07-14",
                            if bad { egui::Color32::from_rgb(0xA6, 0x3A, 0x33) } else { palette::TEXT_MUTED },
                        )
                    };
                    ui.label(egui::RichText::new(note).size(11.0).color(colour));
                    ui.separator();

                    let height = (ctx.screen_rect().height() - below.y - 190.0).clamp(120.0, 330.0);
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let range = self.range();
                            let inside = |a: NaiveDate, b: NaiveDate| {
                                range.is_some_and(|(f, t)| {
                                    f.is_none_or(|f| b >= f) && t.is_none_or(|t| a <= t)
                                })
                            };
                            let mut picked = None;
                            for (&year, months) in years.iter().rev() {
                                let total: usize = months.iter().sum();
                                let open = self.expanded == Some(year);
                                ui.horizontal(|ui| {
                                    let arrow = if open { "\u{23F7}" } else { "\u{23F5}" };
                                    if ui
                                        .add(egui::Button::new(arrow).frame(false))
                                        .on_hover_text("Show the months")
                                        .clicked()
                                    {
                                        self.expanded = (!open).then_some(year);
                                    }
                                    let selected = parse_period(&year.to_string())
                                        .is_some_and(|(a, b)| inside(a, b));
                                    if ui
                                        .add_sized(
                                            [52.0, 18.0],
                                            egui::SelectableLabel::new(selected, year.to_string()),
                                        )
                                        .clicked()
                                    {
                                        picked = Some(year.to_string());
                                    }
                                    let (bar, _) = ui.allocate_exact_size(
                                        egui::vec2(170.0, 10.0),
                                        egui::Sense::hover(),
                                    );
                                    let width = (170.0 * total as f32 / biggest as f32).max(3.0);
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(bar.min, egui::vec2(width, 10.0)),
                                        egui::Rounding::same(2.0),
                                        palette::ALIST_SELECTED,
                                    );
                                    ui.label(egui::RichText::new(thousands(total)).size(11.5));
                                });
                                if !open {
                                    continue;
                                }
                                for (i, &count) in months.iter().enumerate().filter(|(_, c)| **c > 0) {
                                    ui.horizontal(|ui| {
                                        ui.add_space(36.0);
                                        let period = format!("{year}-{:02}", i + 1);
                                        let selected = parse_period(&period)
                                            .is_some_and(|(a, b)| inside(a, b));
                                        if ui
                                            .add_sized(
                                                [90.0, 18.0],
                                                egui::SelectableLabel::new(selected, MONTHS[i]),
                                            )
                                            .clicked()
                                        {
                                            picked = Some(period);
                                        }
                                        ui.label(egui::RichText::new(thousands(count)).size(11.5));
                                    });
                                }
                            }
                            if let Some(period) = picked {
                                let stretch = ui.input(|i| i.modifiers.shift);
                                self.pick(period, stretch);
                            }
                        });

                    ui.separator();
                    ui.label(
                        egui::RichText::new("Click a year or month to set the highlighted box, then the other one. Shift-click takes in everything between.")
                            .size(11.0)
                            .color(palette::TEXT_MUTED),
                    );
                    if self.reading() {
                        let note = match self.scan {
                            Some((left, total)) => format!(
                                "Dates are still being read: {} of {}.",
                                thousands(total - left.min(total)),
                                thousands(total)
                            ),
                            None => "Dates are still being read as thumbnails are made.".to_string(),
                        };
                        ui.label(
                            egui::RichText::new(note)
                            .size(11.0)
                            .color(egui::Color32::from_rgb(0x8A, 0x5A, 0x0A)),
                        );
                    }
                    if ui
                        .add_enabled(self.range().is_some(), egui::Button::new("Clear dates"))
                        .clicked()
                    {
                        self.clear();
                    }
                });
            });
    }

    /// The one-time scan banner. Returns `Some(pause)` when the user clicks Pause or Resume.
    pub fn show_banner(&mut self, ctx: &egui::Context, paused: bool) -> Option<bool> {
        self.scan_paused = paused;
        if self.banner_closed || !self.scan_seen {
            return None;
        }
        let mut toggle = None;
        let fg = egui::Color32::from_rgb(0x66, 0x43, 0x08);
        egui::TopBottomPanel::top("date_scan_banner")
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(0xFF, 0xF7, 0xE6))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xD4, 0x9A, 0x2A)))
                    .inner_margin(egui::Margin::symmetric(12.0, 7.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (title, reason) = if self.scanning() {
                        (
                            if paused {
                                "One-time scan paused: reading the details stored in each photo"
                            } else {
                                "One-time scan: reading the details stored in each photo"
                            },
                            "PicCraft is reading each photo's date, camera, lens, location and caption. It only reads the start of each file, it only happens once, and you can keep using PicCraft.",
                        )
                    } else {
                        (
                            "All photo details have been read",
                            "You won't see this again. Camera details and locations are in the Inspector, and captions from your photos are now in PicCraft.",
                        )
                    };
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(title).strong().size(12.5).color(fg));
                        ui.label(egui::RichText::new(reason).size(11.5).color(fg));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let Some((left, total)) = self.scan else {
                            if ui.button("OK").clicked() {
                                self.banner_closed = true;
                                self.scan_seen = false;
                            }
                            return;
                        };
                        let done = total - left.min(total);
                        let label = if paused { "Resume" } else { "Pause" };
                        if ui.button(label).clicked() {
                            toggle = Some(!paused);
                        }
                        ui.label(
                            egui::RichText::new(format!("{} of {}", thousands(done), thousands(total)))
                                .size(11.5)
                                .color(fg),
                        );
                        ui.add(
                            egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                                .desired_width(140.0)
                                .desired_height(9.0)
                                .fill(egui::Color32::from_rgb(0x25, 0x64, 0x8B)),
                        );
                    });
                });
            });
        toggle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(y, m, d)
    }

    #[test]
    fn finds_iso_dates_in_names_and_nothing_else() {
        assert_eq!(date_in_name("2024-07-12 beach.jpg"), day(2024, 7, 12));
        assert_eq!(date_in_name("IMG_20240712_181500.jpg"), day(2024, 7, 12));
        assert_eq!(date_in_name("1975-06 Cottage"), day(1975, 6, 1));
        assert_eq!(date_in_name("IMG_2041.jpg"), None);
        assert_eq!(date_in_name("2024-13-01.jpg"), None);
        assert_eq!(date_in_name("202407120001.jpg"), None);
    }

    #[test]
    fn a_photo_is_dated_by_name_then_inside_date_then_folder_then_modified() {
        let photo = |filename: &str, folder: &str| PhotoItem {
            key: filename.to_string(),
            source: crate::model::PhotoSource::Disk(filename.into()),
            filename: filename.to_string(),
            folder_key: folder.to_string(),
            folder_name: folder.to_string(),
            file_size: 1,
            modified_secs: 1_700_000_000, // 2023-11-14
            format_label: "JPG".to_string(),
            dimensions: None,
        };
        let taken = Some("2019-07-04 18:45");
        assert_eq!(date_of(&photo("2024-01-02 a.jpg", "2020-03"), taken), day(2024, 1, 2));
        assert_eq!(date_of(&photo("a.jpg", "2020-03"), taken), day(2019, 7, 4));
        assert_eq!(date_of(&photo("a.jpg", "2020-03"), None), day(2020, 3, 1));
        assert_eq!(date_of(&photo("a.jpg", "Misc"), None), day(2023, 11, 14));
        assert_eq!(day_of_taken("2019-07-04"), day(2019, 7, 4));
        assert_eq!(day_of_taken("garbage"), None);
    }

    #[test]
    fn a_year_or_month_covers_all_of_it() {
        assert_eq!(parse_period("2019"), day(2019, 1, 1).zip(day(2019, 12, 31)));
        assert_eq!(parse_period("2024-02"), day(2024, 2, 1).zip(day(2024, 2, 29)));
        assert_eq!(parse_period("19"), None);
    }

    #[test]
    fn shift_click_stretches_the_range() {
        let mut s = DateRangeState::default();
        s.pick("2022".into(), false);
        s.pick("2024".into(), false);
        s.pick("2020".into(), true);
        assert_eq!(s.summary().as_deref(), Some("2020 to 2024"));
    }

    #[test]
    fn clicks_set_from_then_to_and_never_overwrite_each_other() {
        let mut s = DateRangeState::default();
        s.pick("2019".into(), false);
        assert_eq!(s.summary().as_deref(), Some("from 2019"));
        s.pick("2021".into(), false);
        assert_eq!(s.summary().as_deref(), Some("2019 to 2021"));
        // Next click goes back to From.
        s.pick("2020-05".into(), false);
        assert_eq!(s.summary().as_deref(), Some("2020-05 to 2021"));
        // A To before From drags From along instead of going backwards.
        s.pick("2018".into(), false);
        assert_eq!(s.summary().as_deref(), Some("2018"));
        // Clicking a box makes it the one set next.
        s.picking_to = false;
        s.pick("2022".into(), false);
        assert_eq!(s.summary().as_deref(), Some("2022"));
    }
}
