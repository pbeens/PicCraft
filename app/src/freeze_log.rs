//! Records every time the window stops responding for a second or more, and what PicCraft was
//! doing, in `freeze.log` beside the settings file. A separate thread keeps watch, so a freeze
//! that ends with the user closing PicCraft is still recorded. The log holds step names and
//! counts only, never file or folder names.

use std::cell::Cell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The shortest freeze worth recording.
const FREEZE: Duration = Duration::from_secs(1);
/// How long a freeze has lasted when the watching thread notes that it is still going on.
const STILL_FROZEN_AT: [u64; 5] = [5, 15, 30, 60, 180];
/// A log larger than this is set aside as `freeze-previous.log` when PicCraft starts.
const MAX_LOG_BYTES: u64 = 256 * 1024;

thread_local! {
    /// Steps are counted only on the thread that draws the window.
    static DRAWS_WINDOW: Cell<bool> = const { Cell::new(false) };
}

static CURRENT: Mutex<Option<Frame>> = Mutex::new(None);
static LOG: OnceLock<Log> = OnceLock::new();

struct Log {
    path: PathBuf,
    started: Instant,
}

/// The work done for one frame, split into named steps.
struct Frame {
    started: Instant,
    /// When time was last credited to a step.
    mark: Instant,
    /// The steps in progress, outermost first.
    running: Vec<&'static str>,
    /// Time spent in each step itself, not counting the steps inside it.
    totals: Vec<(&'static str, Duration)>,
    /// Time spent waiting for the user in a system file dialog, which is not a freeze.
    waiting: Duration,
    is_waiting: bool,
    notes_made: usize,
    photos: usize,
    scanning: bool,
}

const OTHER: &str = "other window work";

impl Frame {
    fn new(now: Instant, photos: usize, scanning: bool) -> Self {
        Self {
            started: now,
            mark: now,
            running: Vec::new(),
            totals: Vec::new(),
            waiting: Duration::ZERO,
            is_waiting: false,
            notes_made: 0,
            photos,
            scanning,
        }
    }

    /// Credits the time since the last call to the innermost step.
    fn credit(&mut self, now: Instant) {
        let spent = now.saturating_duration_since(self.mark);
        self.mark = now;
        if self.is_waiting {
            self.waiting += spent;
            return;
        }
        let name = self.running.last().copied().unwrap_or(OTHER);
        match self.totals.iter_mut().find(|(n, _)| *n == name) {
            Some((_, total)) => *total += spent,
            None => self.totals.push((name, spent)),
        }
    }

    /// How long the window has been busy, leaving out time spent waiting for the user.
    fn busy(&self, now: Instant) -> Duration {
        let mut waiting = self.waiting;
        if self.is_waiting {
            waiting += now.saturating_duration_since(self.mark);
        }
        now.saturating_duration_since(self.started).saturating_sub(waiting)
    }

    fn background(&self) -> String {
        format!(
            "{} photos listed{}",
            self.photos,
            if self.scanning { ", scanning folders" } else { "" }
        )
    }

    /// The slowest steps, longest first.
    fn slowest(&self) -> String {
        let mut steps = self.totals.clone();
        steps.sort_by_key(|(_, spent)| std::cmp::Reverse(*spent));
        steps
            .iter()
            .filter(|(_, spent)| spent.as_millis() >= 50)
            .take(6)
            .map(|(name, spent)| format!("\n    {:.1} s  {}", spent.as_secs_f64(), name))
            .collect()
    }

    /// The next "still frozen" note, if one is due.
    fn note_due(&mut self, now: Instant) -> Option<String> {
        let due = Duration::from_secs(*STILL_FROZEN_AT.get(self.notes_made)?);
        if self.is_waiting || self.busy(now) < due {
            return None;
        }
        self.notes_made += 1;
        let doing = if self.running.is_empty() {
            OTHER.to_string()
        } else {
            self.running.join(" > ")
        };
        Some(format!(
            "Still not responding after {} s ({}). Now: {}",
            due.as_secs(),
            self.background(),
            doing
        ))
    }
}

fn current() -> MutexGuard<'static, Option<Frame>> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts the log and the thread that keeps watch. Call once, from the running program.
pub fn start(folder: &Path) {
    let path = folder.join("freeze.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = std::fs::rename(&path, folder.join("freeze-previous.log"));
    }
    let _ = std::fs::create_dir_all(folder);
    if LOG.set(Log { path, started: Instant::now() }).is_err() {
        return;
    }
    write(&format!("PicCraft {} started", env!("CARGO_PKG_VERSION")));
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_millis(250));
        let note = current().as_mut().and_then(|f| f.note_due(Instant::now()));
        if let Some(note) = note {
            write(&note);
        }
    });
}

/// Writes one line to the log, for background work worth a record (such as a scan's result).
pub fn note(text: &str) {
    write(text);
}

fn write(text: &str) {
    let Some(log) = LOG.get() else {
        return;
    };
    let line = format!(
        "{}  (+{:.0} s)  {}\n",
        jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S"),
        log.started.elapsed().as_secs_f64(),
        text
    );
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&log.path) {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Marks the start of a frame's work. The frame ends when the result is dropped.
pub fn begin_frame(photos: usize, scanning: bool) -> FrameGuard {
    if LOG.get().is_some() {
        DRAWS_WINDOW.set(true);
        *current() = Some(Frame::new(Instant::now(), photos, scanning));
    }
    FrameGuard
}

pub struct FrameGuard;

impl Drop for FrameGuard {
    fn drop(&mut self) {
        if !DRAWS_WINDOW.get() {
            return;
        }
        let Some(mut frame) = current().take() else {
            return;
        };
        let now = Instant::now();
        frame.credit(now);
        let busy = frame.busy(now);
        if busy >= FREEZE {
            write(&format!(
                "Not responding for {:.1} s ({}){}",
                busy.as_secs_f64(),
                frame.background(),
                frame.slowest()
            ));
        }
    }
}

/// Records a slow step that happens after the frame's work, when the window is painted.
pub fn painted(spent: Duration) {
    if spent >= FREEZE {
        write(&format!("Not responding for {:.1} s while painting the window", spent.as_secs_f64()));
    }
}

/// Names the work being done until the result is dropped. Does nothing on other threads.
#[must_use]
pub fn step(name: &'static str) -> StepGuard {
    let active = DRAWS_WINDOW.get();
    if active {
        if let Some(frame) = current().as_mut() {
            frame.credit(Instant::now());
            frame.running.push(name);
        }
    }
    StepGuard { active }
}

pub struct StepGuard {
    active: bool,
}

impl Drop for StepGuard {
    fn drop(&mut self) {
        if self.active {
            if let Some(frame) = current().as_mut() {
                frame.credit(Instant::now());
                frame.running.pop();
            }
        }
    }
}

/// Runs a system dialog, which blocks the window on purpose, without counting it as a freeze.
pub fn while_waiting<R>(dialog: impl FnOnce() -> R) -> R {
    let set = |waiting| {
        if DRAWS_WINDOW.get() {
            if let Some(frame) = current().as_mut() {
                frame.credit(Instant::now());
                frame.is_waiting = waiting;
            }
        }
    };
    set(true);
    let result = dialog();
    set(false);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn time_goes_to_the_innermost_step() {
        let t = Instant::now();
        let mut f = Frame::new(t, 10, true);
        f.running.push("outer");
        f.credit(t);
        f.credit(t + secs(1));
        f.running.push("inner");
        f.credit(t + secs(4));
        f.running.pop();
        f.credit(t + secs(5));
        let outer = f.totals.iter().find(|(n, _)| *n == "outer").unwrap().1;
        let inner = f.totals.iter().find(|(n, _)| *n == "inner").unwrap().1;
        assert_eq!((outer, inner), (secs(2), secs(3)));
        let slowest = f.slowest();
        assert!(slowest.find("inner").unwrap() < slowest.find("outer").unwrap());
        assert_eq!(f.background(), "10 photos listed, scanning folders");
    }

    #[test]
    fn a_slow_frame_is_written_to_the_log_and_a_quick_one_is_not() {
        let dir = std::env::temp_dir().join(format!("piccraft_freeze_log_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        start(&dir);
        drop(begin_frame(1, false));
        {
            let _frame = begin_frame(42, false);
            let _step = step("a slow step");
            std::thread::spawn(|| drop(step("another thread"))).join().unwrap();
            std::thread::sleep(Duration::from_millis(1100));
        }
        DRAWS_WINDOW.set(false);
        let text = std::fs::read_to_string(dir.join("freeze.log")).unwrap();
        assert_eq!(text.matches("Not responding for").count(), 1, "{text}");
        assert!(text.contains("42 photos listed") && text.contains(" s  a slow step"), "{text}");
        assert!(!text.contains("another thread"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_freeze_is_noted_before_it_ends_and_each_note_is_made_once() {
        let t = Instant::now();
        let mut f = Frame::new(t, 0, false);
        f.running.extend(["a", "b"]);
        assert!(f.note_due(t + secs(4)).is_none());
        assert!(f.note_due(t + secs(6)).unwrap().ends_with("Now: a > b"));
        assert!(f.note_due(t + secs(7)).is_none());
        assert!(f.note_due(t + secs(16)).unwrap().contains("after 15 s"));
    }

    #[test]
    fn waiting_for_a_file_dialog_is_not_a_freeze() {
        let t = Instant::now();
        let mut f = Frame::new(t, 0, false);
        f.is_waiting = true;
        assert!(f.note_due(t + secs(60)).is_none());
        f.credit(t + secs(60));
        f.is_waiting = false;
        assert_eq!(f.busy(t + secs(61)), secs(1));
    }
}
