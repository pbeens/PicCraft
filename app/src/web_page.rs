//! Export as a web page: a new folder holding `index.html`, small pictures for the page and larger
//! ones that open when clicked. It works from a disk, a memory stick or any web host. It asks
//! nothing of other websites, and the pictures carry no camera details, tags or location.

use crate::export::{encode, picture_for_page, write_new_file, ExportJob};
use std::path::{Path, PathBuf};

/// How large the pictures that open can be, as the longest side.
pub const SIZES: [u32; 4] = [1200, 1600, 2048, 2560];
/// Small pictures are shown up to about 300 high, and sharper screens need twice that.
const SMALL_EDGE: u32 = 640;

#[derive(Debug, Clone, PartialEq)]
pub struct PageOptions {
    pub title: String,
    pub edge: u32,
    pub captions: bool,
    pub names: bool,
    pub dark: bool,
}

pub struct PagePhoto {
    pub job: ExportJob,
    pub name: String,
    pub caption: String,
    pub alt: String,
}

#[derive(Debug)]
pub struct PageReport {
    pub index: PathBuf,
    pub count: usize,
    /// File name and reason.
    pub failed: Vec<(String, String)>,
}

impl PageReport {
    pub fn summary(&self) -> String {
        let folder = self.index.parent().unwrap_or(&self.index);
        let plural = if self.count == 1 { "" } else { "s" };
        let mut out = format!("Made a web page with {} photo{plural} in {}.", self.count, folder.display());
        if let Some((name, reason)) = self.failed.first() {
            out.push_str(&format!(" {} left out ({name}: {reason}).", self.failed.len()));
        }
        out
    }
}

/// Makes the page in a new folder inside `parent`, named after the title. `progress` gets the
/// number of photos finished.
pub fn make(photos: &[PagePhoto], options: &PageOptions, parent: &Path, mut progress: impl FnMut(usize)) -> Result<PageReport, String> {
    let folder = new_folder(parent, &options.title)?;
    let made = fill(&folder, photos, options, &mut progress);
    if made.is_err() {
        // It was made just now, so nothing of the person's is in it.
        let _ = std::fs::remove_dir_all(&folder);
    }
    made
}

fn fill(folder: &Path, photos: &[PagePhoto], options: &PageOptions, progress: &mut dyn FnMut(usize)) -> Result<PageReport, String> {
    let (large, small) = (folder.join("photos"), folder.join("small"));
    for dir in [&large, &small] {
        std::fs::create_dir(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }
    let digits = photos.len().to_string().len().max(2);
    let mut figures = String::new();
    let mut report = PageReport { index: folder.join("index.html"), count: 0, failed: Vec::new() };
    for (i, photo) in photos.iter().enumerate() {
        let stem = format!("{:0digits$}", report.count + 1);
        let saved = picture_for_page(&photo.job, options.edge).and_then(|(picture, icc)| {
            let thumb = if picture.width().max(picture.height()) > SMALL_EDGE {
                picture.resize(SMALL_EDGE, SMALL_EDGE, image::imageops::FilterType::Lanczos3)
            } else {
                picture.clone()
            };
            for (dir, img, quality) in [(&large, &picture, 88), (&small, &thumb, 82)] {
                let bytes = encode(img, false, quality, icc.clone(), None)?;
                write_new_file(dir, &stem, "jpg", &bytes).map_err(|e| format!("Could not save the file: {e}"))?;
            }
            Ok((thumb.width(), thumb.height()))
        });
        match saved {
            Ok(size) => {
                report.count += 1;
                figures.push_str(&figure(photo, &stem, size, report.count, options));
            }
            // A full disk stops everything rather than leaving a page with holes.
            Err(reason) if reason.starts_with("Could not save") => return Err(reason),
            Err(reason) => report.failed.push((photo.name.clone(), reason)),
        }
        progress(i + 1);
    }
    if report.count == 0 {
        let reason = report.failed.first().map_or("there were no photos".into(), |(name, why)| format!("{name}: {why}"));
        return Err(format!("The web page was not made ({reason})."));
    }
    let page = PAGE
        .replace("{theme}", if options.dark { "dark" } else { "light" })
        .replace("{count}", &format!("{} photo{}", report.count, if report.count == 1 { "" } else { "s" }))
        // Last, so that nothing typed by the person is taken for one of these marks.
        .replace("{figures}", &figures)
        .replacen("{title}", &escape(&options.title), 2);
    write_new_file(folder, "index", "html", page.as_bytes()).map_err(|e| format!("Could not save the page: {e}"))?;
    Ok(report)
}

fn figure(photo: &PagePhoto, stem: &str, (w, h): (u32, u32), number: usize, options: &PageOptions) -> String {
    let caption = photo.caption.trim();
    let alt = [photo.alt.trim(), caption].into_iter().find(|t| !t.is_empty()).map_or_else(|| format!("Photo {number}"), str::to_string);
    let mut words = Vec::new();
    if options.captions && !caption.is_empty() { words.push(format!("<span>{}</span>", escape(caption))); }
    if options.names { words.push(format!("<small>{}</small>", escape(&photo.name))); }
    let words = if words.is_empty() { String::new() } else { format!("<figcaption>{}</figcaption>", words.concat()) };
    let ratio = w as f32 / h.max(1) as f32;
    format!(
        "<figure style=\"--r:{ratio:.3}\"><a href=\"photos/{stem}.jpg\"><img src=\"small/{stem}.jpg\" width=\"{w}\" height=\"{h}\" loading=\"lazy\" alt=\"{}\"></a>{words}</figure>\n",
        escape(&alt)
    )
}

/// Text made safe to put in a page. Braces are written as codes so they can't be read as marks.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '{' => out.push_str("&#123;"),
            '}' => out.push_str("&#125;"),
            c => out.push(c),
        }
    }
    out
}

fn new_folder(parent: &Path, title: &str) -> Result<PathBuf, String> {
    let plain: String = title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).take(80).collect();
    let name = crate::file_ops::validate_folder_name(plain.trim().trim_end_matches('.')).unwrap_or_else(|_| "Photo page".into());
    for n in 0..1000 {
        let folder = parent.join(if n == 0 { name.clone() } else { format!("{name} ({n})") });
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not create {}: {e}", folder.display())),
        }
    }
    Err(format!("There are too many folders named {name}."))
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en" data-theme="{theme}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
:root { --back: #f7f6f3; --text: #24262b; --quiet: #65676d; --line: #dddad3; }
[data-theme="dark"] { --back: #191b1f; --text: #eceae5; --quiet: #a3a5aa; --line: #34373d; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--back); color: var(--text); font: 16px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }
header { padding: 2.2rem 1.25rem 1.1rem; max-width: 1500px; margin: 0 auto; }
h1 { margin: 0; font-size: clamp(1.5rem, 4vw, 2.3rem); line-height: 1.15; text-wrap: balance; overflow-wrap: anywhere; }
header p { margin: .35rem 0 0; color: var(--quiet); }
main { display: flex; flex-wrap: wrap; gap: 14px; padding: 0 1.25rem 3rem; max-width: 1500px; margin: 0 auto; }
main::after { content: ""; flex: 1000 1 0; }
figure { margin: 0; flex: var(--r) 1 calc(var(--r) * 230px); max-width: calc(var(--r) * 340px); min-width: 0; }
figure a { display: block; }
figure img { display: block; width: 100%; height: auto; border-radius: 3px; }
a:focus-visible, button:focus-visible { outline: 3px solid #3b8fd0; outline-offset: 2px; }
figcaption { padding: .4rem .1rem 0; font-size: .92rem; overflow-wrap: anywhere; }
figcaption span, figcaption small { display: block; }
figcaption small { color: var(--quiet); }
dialog { width: 100vw; height: 100dvh; max-width: none; max-height: none; margin: 0; padding: 0; border: 0; background: #101114; color: #f0efec; }
dialog[open] { display: grid; grid-template: 1fr auto / auto 1fr auto; align-items: center; }
dialog img { grid-area: 1 / 1 / 2 / 4; width: 100%; height: 100%; min-height: 0; object-fit: contain; }
dialog p { grid-area: 2 / 1 / 3 / 4; margin: 0; padding: .7rem 1rem; text-align: center; min-height: 2.8rem; }
dialog button { z-index: 1; border: 0; border-radius: 6px; background: rgba(0, 0, 0, .55); color: #fff; font: inherit; font-size: 1.5rem; line-height: 1; padding: .8rem 1rem; cursor: pointer; }
#before { grid-area: 1 / 1; margin-left: .6rem; }
#after { grid-area: 1 / 3; margin-right: .6rem; }
#close { grid-area: 1 / 3; align-self: start; justify-self: end; margin: .6rem .6rem 0 0; font-size: 1rem; }
@media print { main { display: block; } figure { break-inside: avoid; margin-bottom: 1rem; max-width: 100%; } }
</style>
</head>
<body>
<header><h1>{title}</h1><p>{count}</p></header>
<main>
{figures}</main>
<dialog aria-label="Photo">
<img alt="">
<button id="before" aria-label="Previous photo">&#8249;</button>
<button id="after" aria-label="Next photo">&#8250;</button>
<button id="close">Close</button>
<p></p>
</dialog>
<script>
(function () {
  var links = Array.from(document.querySelectorAll("figure a"));
  var box = document.querySelector("dialog");
  if (!box.showModal) return; // The links still open each photo.
  var picture = box.querySelector("img"), words = box.querySelector("p"), now = 0;
  function show(i) {
    now = (i + links.length) % links.length;
    var small = links[now].querySelector("img"), text = links[now].parentNode.querySelector("figcaption span");
    picture.src = links[now].href;
    picture.alt = small.alt;
    words.textContent = text ? text.textContent : "";
  }
  links.forEach(function (link, i) {
    link.addEventListener("click", function (e) {
      if (e.ctrlKey || e.metaKey || e.shiftKey) return;
      e.preventDefault();
      show(i);
      box.showModal();
    });
  });
  document.getElementById("before").onclick = function () { show(now - 1); };
  document.getElementById("after").onclick = function () { show(now + 1); };
  document.getElementById("close").onclick = function () { box.close(); };
  box.addEventListener("keydown", function (e) {
    if (e.key === "ArrowLeft") show(now - 1);
    if (e.key === "ArrowRight") show(now + 1);
  });
  box.addEventListener("close", function () { picture.removeAttribute("src"); links[now].focus(); });
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(path: &Path, caption: &str, alt: &str) -> PagePhoto {
        PagePhoto {
            job: ExportJob {
                path: path.to_path_buf(), rotation: 0, data: Default::default(), imported: vec!["secret tag".into()],
                remove_location: false, camera_previews: Default::default(), version: None, edits: None, original: None,
            },
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            caption: caption.into(),
            alt: alt.into(),
        }
    }

    #[test]
    fn a_page_holds_every_photo_and_nothing_private_and_never_replaces_a_folder() {
        let dir = std::env::temp_dir().join(format!("piccraft_page_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b, bad) = (dir.join("a & b.jpg"), dir.join("tall.png"), dir.join("bad.jpg"));
        image::RgbImage::from_pixel(1500, 1000, image::Rgb([200, 90, 40])).save(&a).unwrap();
        image::RgbImage::from_pixel(300, 500, image::Rgb([20, 90, 140])).save(&b).unwrap();
        std::fs::write(&bad, b"not a picture").unwrap();
        let photos = [photo(&a, "Fish <b>& chips</b> {figures}", ""), photo(&bad, "", ""), photo(&b, "", "A \"tall\" door")];
        let options = PageOptions { title: "Trip: day 1/2 {count}".into(), edge: 1200, captions: true, names: false, dark: true };
        let mut steps = Vec::new();
        let report = make(&photos, &options, &dir, |n| steps.push(n)).unwrap();
        assert_eq!((report.count, report.failed.len(), steps), (2, 1, vec![1, 2, 3]));
        let folder = report.index.parent().unwrap();
        assert_eq!(folder.file_name().unwrap(), "Trip  day 1 2 {count}");
        assert_eq!(image::image_dimensions(folder.join("photos/01.jpg")).unwrap(), (1200, 800));
        assert_eq!(image::image_dimensions(folder.join("small/01.jpg")).unwrap(), (640, 427));
        assert_eq!(image::image_dimensions(folder.join("photos/02.jpg")).unwrap(), (300, 500), "never enlarged");
        let page = std::fs::read_to_string(&report.index).unwrap();
        assert!(page.contains("<h1>Trip: day 1/2 &#123;count&#125;</h1><p>2 photos</p>") && page.contains("data-theme=\"dark\""));
        assert!(page.contains("Fish &lt;b&gt;&amp; chips&lt;/b&gt; &#123;figures&#125;") && page.contains("alt=\"A &quot;tall&quot; door\""));
        assert_eq!(page.matches("<figure ").count(), 2);
        for private in ["http", "secret tag", "tall.png", &dir.to_string_lossy()] { assert!(!page.contains(private), "{private}"); }

        // Again: another folder, and the first is left alone.
        let again = make(&photos[..1], &PageOptions { names: true, captions: false, ..options.clone() }, &dir, |_| {}).unwrap();
        assert_eq!(again.index.parent().unwrap().file_name().unwrap(), "Trip  day 1 2 {count} (1)");
        let second = std::fs::read_to_string(&again.index).unwrap();
        assert!(second.contains("<small>a &amp; b.jpg</small>") && !second.contains("<span>Fish"));
        assert_eq!(std::fs::read_to_string(&report.index).unwrap(), page);
        // Nothing could be read: no empty folder is left behind.
        let before = std::fs::read_dir(&dir).unwrap().count();
        assert!(make(&photos[1..2], &options, &dir, |_| {}).unwrap_err().contains("bad.jpg"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before);
        assert_eq!(new_folder(&dir, " ...").unwrap().file_name().unwrap(), "Photo page");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
