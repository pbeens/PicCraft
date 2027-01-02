use super::*;
use crate::photo_edit::{Fix, Frame, Tuning};
use image::{Rgb, RgbImage};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn dir(name: &str) -> Dir {
    let dir = std::env::temp_dir().join(format!("piccraft_saved_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Dir(dir)
}

/// Red on the left, blue on the right, wider than tall.
fn picture(path: &Path) {
    RgbImage::from_fn(120, 80, |x, _| if x < 60 { Rgb([200, 40, 40]) } else { Rgb([40, 40, 200]) }).save(path).unwrap();
}

fn brighter(stops: f32) -> Edits {
    Edits { tune: Tuning { exposure: stops, ..Default::default() }, ..Default::default() }
}

fn job(photo: &Path, open: &Opening, edits: Edits, rotation: u8) -> SaveJob {
    let mut history = open.history.clone();
    history.states.truncate(history.at + 1);
    history.states.push(edits.clone());
    history.at += 1;
    SaveJob {
        photo: photo.into(), seen: crate::file_meta::Stamp::of(photo), original: open.original.clone(), turn: open.turn,
        history, edits, record: open.record.clone(), picasa: 0, rotation, camera_previews: Default::default(), version: false,
    }
}

fn pixel(path: &Path, x: u32, y: u32) -> [u8; 3] {
    image::open(path).unwrap().to_rgb8().get_pixel(x, y).0
}

#[test]
fn every_kind_of_edit_comes_back_exactly_and_is_written_down_briefly() {
    let mut e = brighter(0.35);
    let mut states = vec![Edits::default(), e.clone()];
    e.tune.contrast = -0.1; states.push(e.clone());
    e.fixes.push(Fix { kind: FixKind::Retouch, at: [0.1, 0.7], radius: 0.013 }); states.push(e.clone());
    for effect in Effect::ALL { e.effects[effect.index()] = Some(effect.start()); states.push(e.clone()); }
    e.effects[Effect::Grain.index()] = None;
    e.crop = Some([0.1, 0.2, 0.9, 0.8]); states.push(e.clone());
    e.frame = Some(Frame { style: FrameStyle::Showcase, width: 0.3, size: Some([4.0, 6.0]), camera_line: true, ..Default::default() }); states.push(e.clone());
    if let Some(f) = &mut e.frame { f.size = None; f.caption.lines[1] = "Jos\u{e9} \u{2603}".into(); } states.push(e.clone());
    e.lines = vec![[[0.1, 0.2], [0.3, 0.4]]]; e.straighten = 1.7; e.focus = Some([0.3, 0.6]); states.push(e.clone());
    (e.auto_color, e.auto_contrast, e.camera_start, e.raw_denoise) = (true, true, Some(false), 0.6); states.push(e.clone());
    e.frame = None; e.tune.exposure = 0.0; states.push(e.clone());
    states.push(Edits::default());

    let maps: Vec<_> = states.iter().map(|s| match to_value(s) { Value::Object(m) => m, _ => panic!() }).collect();
    let mut now = maps[0].clone();
    assert!(now.values().all(|v| !v.is_f64() || v.as_f64() == Some(0.0)));
    for (i, state) in states.iter().enumerate().skip(1) {
        change(&mut now, &difference(&maps[i - 1], &maps[i]));
        assert_eq!(&from_value(&Value::Object(now.clone())).unwrap(), state, "step {i}");
        assert!(!step_name(&states[i - 1], state).is_empty());
    }
    assert_eq!(serde_json::to_string(&difference(&maps[1], &maps[2])).unwrap(), r#"{"tune":{"contrast":-0.1}}"#);
    assert_eq!(step_name(&states[1], &states[2]), "Contrast -10");
    assert_eq!(step_name(states.first().unwrap(), &states[1]), "Exposure +0.35");
    assert_eq!(step_name(&states[states.len() - 2], states.last().unwrap()), "Reset All");
}

#[test]
fn only_the_newest_hundred_steps_are_kept() {
    let states: Vec<Edits> = (0..=130).map(|i| brighter(i as f32 / 100.0)).collect();
    let mut h = History { states: states.clone(), at: 130 };
    h.trim();
    assert_eq!((h.states.len(), h.at), (101, 100));
    assert_eq!((&h.states[0], &h.states[1], h.now()), (&states[0], &states[31], &states[130]));
    let mut h = History { states: states.clone(), at: 5 };
    h.trim();
    assert_eq!((h.states.len(), h.now()), (101, &states[5]));
    let mut h = History { states: states.clone(), at: 0 };
    h.trim();
    assert_eq!((h.states.len(), h.at, h.now()), (101, 0, &states[0]));
}

#[test]
fn a_jpeg_is_saved_from_its_original_every_time_and_can_go_back_to_it() {
    let d = dir("jpeg");
    let photo = d.0.join("a.jpg");
    picture(&photo);
    let original = fs::read(&photo).unwrap();
    let found = find(&photo, None, 0);
    let one = save(job(&photo, &found.open, brighter(1.0), 0)).unwrap();
    assert!(one.in_place && one.rotation == 0);
    assert_eq!(fs::read(kept_path(&photo)).unwrap(), original);
    assert!(pixel(&photo, 20, 40)[0] > 220);
    assert!(stand_in(&photo).is_none());

    // Opened again, from the original and with the edits.
    let found = find(&photo, Some(&one.value), 0);
    assert!(found.earlier.is_none() && !found.unreadable);
    assert_eq!((found.open.original.clone(), found.open.history.now()), (kept_path(&photo), &brighter(1.0)));
    let two = save(job(&photo, &found.open, brighter(-1.0), 0)).unwrap();
    assert!(pixel(&photo, 20, 40)[0] < 180);
    assert_eq!(fs::read(kept_path(&photo)).unwrap(), original);
    let found = find(&photo, Some(&two.value), 0);
    assert_eq!(found.open.history.states.len(), 3);
    // Exactly what one save from the original gives.
    let after = fs::read(&photo).unwrap();
    let other = d.0.join("b.jpg");
    fs::write(&other, &original).unwrap();
    save(job(&other, &find(&other, None, 0).open, brighter(-1.0), 0)).unwrap();
    assert_eq!(fs::read(&other).unwrap(), after);

    let back = save(job(&photo, &found.open, Edits::default(), 0)).unwrap();
    assert_eq!(fs::read(&photo).unwrap(), original);
    let found = find(&photo, Some(&back.value), 0);
    assert!(does_nothing(found.open.history.now()) && found.open.history.states.len() == 4);
    // Nothing but the originals is left in the folder.
    assert_eq!(fs::read_dir(d.0.join(FOLDER)).unwrap().count(), 2);
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        assert_ne!(fs::metadata(d.0.join(FOLDER)).unwrap().file_attributes() & 2, 0, "hidden");
    }
}

#[test]
fn a_turned_photo_is_saved_upright_and_turns_with_its_edits() {
    let d = dir("turned");
    let photo = d.0.join("a.png");
    picture(&photo);
    let original = fs::read(&photo).unwrap();
    // Shown a quarter turn clockwise: red is at the top. The crop keeps the top half.
    let top = Edits { crop: Some([0.0, 0.0, 1.0, 0.5]), ..Default::default() };
    let one = save(job(&photo, &find(&photo, None, 1).open, top.clone(), 1)).unwrap();
    assert_eq!((one.rotation, image::image_dimensions(&photo).unwrap()), (0, (80, 60)));
    assert_eq!(pixel(&photo, 40, 30), [200, 40, 40]);
    assert!(image::guess_format(&fs::read(&photo).unwrap()).unwrap() == image::ImageFormat::Png);

    // Turned again since, by PicCraft.
    let open = find(&photo, Some(&one.value), 1).open;
    assert_eq!((open.turn, open.history.now()), (2, &top.turned(1)));
    let two = save(job(&photo, &open, open.history.now().clone(), 1)).unwrap();
    assert_eq!((two.rotation, image::image_dimensions(&photo).unwrap()), (0, (60, 80)));
    // Going back leaves it turned as it was shown, with PicCraft's rotation.
    let open = find(&photo, Some(&two.value), 0).open;
    let back = save(job(&photo, &open, Edits::default(), 0)).unwrap();
    assert_eq!((back.rotation, fs::read(&photo).unwrap()), (2, original));
    assert_eq!(find(&photo, Some(&back.value), 2).open.turn, 2);

    // Picasa turns the file by its name, so the picture is saved turned back by as much.
    let mut with_picasa = job(&photo, &find(&photo, Some(&back.value), 2).open, top, 1);
    with_picasa.picasa = 1;
    let saved = save(with_picasa).unwrap();
    assert_eq!((saved.rotation, image::image_dimensions(&photo).unwrap()), (0, (40, 120)));
    assert_eq!(find(&photo, Some(&saved.value), 1).open.turn, 2);
}

#[test]
fn nothing_is_lost_when_another_program_changed_the_photo() {
    let d = dir("changed");
    let photo = d.0.join("a.jpg");
    picture(&photo);
    let original = fs::read(&photo).unwrap();
    let one = save(job(&photo, &find(&photo, None, 0).open, brighter(1.0), 0)).unwrap();
    let theirs = |n: u8| { RgbImage::from_pixel(50, 50 + u32::from(n), Rgb([9, 200, 9])).save(&photo).unwrap(); fs::read(&photo).unwrap() };
    let changed = theirs(0);

    // It starts fresh from what is there, and offers what was before.
    let found = find(&photo, Some(&one.value), 0);
    assert_eq!((&found.open.original, found.open.history.states.len()), (&photo, 1));
    let earlier = found.earlier.unwrap();
    assert_eq!(earlier.history.now(), &brighter(1.0));

    // Saving the fresh one keeps both earlier files.
    save(job(&photo, &found.open, brighter(0.5), 0)).unwrap();
    assert_eq!(fs::read(kept_path(&photo)).unwrap(), changed);
    let aside = d.0.join(FOLDER).join("a (earlier 1).jpg");
    assert_eq!(fs::read(&aside).unwrap(), original);

    // Taking the earlier one instead keeps theirs.
    let newer = theirs(1);
    let mut again = job(&photo, &Opening { original: aside.clone(), ..earlier }, brighter(0.2), 0);
    // While it was open, it was changed once more.
    let last = theirs(2);
    again.seen = Some(crate::file_meta::Stamp { size: 1, modified_nanos: 1 });
    let (photo_before, listing) = (fs::read(&photo).unwrap(), fs::read_dir(d.0.join(FOLDER)).unwrap().count());
    assert_eq!(save(SaveJob { history: again.history.clone(), edits: again.edits.clone(), original: again.original.clone(), record: Record::default(),
        photo: photo.clone(), camera_previews: Default::default(), ..again }).err(), Some(Problem::Changed));
    assert_eq!((fs::read(&photo).unwrap(), fs::read_dir(d.0.join(FOLDER)).unwrap().count()), (photo_before, listing));
    let _ = (newer, last);
}

#[test]
fn the_earlier_original_is_offered_and_taken_without_losing_the_newer_file() {
    let d = dir("earlier");
    let photo = d.0.join("a.jpg");
    picture(&photo);
    let original = fs::read(&photo).unwrap();
    let one = save(job(&photo, &find(&photo, None, 0).open, brighter(1.0), 0)).unwrap();
    RgbImage::from_pixel(50, 50, Rgb([9, 200, 9])).save(&photo).unwrap();
    let theirs = fs::read(&photo).unwrap();
    let earlier = find(&photo, Some(&one.value), 0).earlier.unwrap();
    save(job(&photo, &earlier, brighter(0.2), 0)).unwrap();
    assert_eq!(fs::read(kept_path(&photo)).unwrap(), original);
    assert_eq!(fs::read(d.0.join(FOLDER).join("a (earlier 1).jpg")).unwrap(), theirs);
    // Also when the notes in .piccraft.json are gone.
    let found = find(&photo, None, 0);
    assert_eq!(found.earlier.unwrap().original, kept_path(&photo));
    // And when only the file's time is different, it is the same photo.
    let two = save(job(&photo, &find(&photo, None, 0).earlier.unwrap(), brighter(0.3), 0)).unwrap();
    fs::File::options().write(true).open(&photo).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000)).unwrap();
    assert!(find(&photo, Some(&two.value), 0).earlier.is_none());
}

#[test]
fn a_failed_save_changes_nothing() {
    let d = dir("failed");
    let photo = d.0.join("a.jpg");
    picture(&photo);
    let original = fs::read(&photo).unwrap();
    // The original can't be kept, because a folder has its name and can't be moved out of the way.
    fs::write(d.0.join(FOLDER), b"a file where the folder should be").unwrap();
    assert!(matches!(save(job(&photo, &find(&photo, None, 0).open, brighter(1.0), 0)), Err(Problem::Failed(_))));
    assert_eq!(fs::read(&photo).unwrap(), original);
    fs::remove_file(d.0.join(FOLDER)).unwrap();
    // A file that can't be decoded.
    let broken = d.0.join("b.jpg");
    fs::write(&broken, [&[0xFF, 0xD8, 0xFF][..], b"nothing more here"].concat()).unwrap();
    let was = fs::read(&broken).unwrap();
    assert!(save(job(&broken, &find(&broken, None, 0).open, brighter(1.0), 0)).is_err());
    assert_eq!(fs::read(&broken).unwrap(), was);
    assert!(!d.0.join(FOLDER).exists(), "an empty folder isn't left behind");
}

#[test]
fn edits_from_a_newer_piccraft_are_left_alone() {
    let d = dir("newer");
    let photo = d.0.join("a.jpg");
    picture(&photo);
    for value in [serde_json::json!({"version": 2, "steps": []}), serde_json::json!("?"), serde_json::json!({"version": 1})] {
        let found = find(&photo, Some(&value), 0);
        assert!(found.unreadable && found.open.original == photo);
    }
}

/// Puts a photo's saved edits where PicCraft does.
fn note(photo: &Path, value: &Value) {
    let mut photos = Map::new();
    photos.insert(photo.file_name().unwrap().to_string_lossy().into_owned(), serde_json::json!({ "edits": value }));
    let sidecar = serde_json::json!({ "version": crate::tags::CURRENT_SIDECAR_VERSION, "photos": photos });
    crate::tags::atomic_write_text(&photo.with_file_name(crate::tags::SIDECAR_FILENAME), &sidecar.to_string()).unwrap();
}

fn drawn(photo: &Path, shown: u8) -> RgbImage {
    let look = own_look(photo, shown).expect("edits");
    let (image, size) = crate::export::version_picture(&look, 0, &Default::default()).unwrap();
    assert_eq!(size, (image.width(), image.height()));
    image.to_rgb8()
}

#[test]
fn a_raw_keeps_only_its_steps_and_is_drawn_from_them() {
    let d = dir("raw");
    let raw = d.0.join("a.DNG");
    fs::write(&raw, crate::export::tests::dng_with_camera_picture(300, 200, (300, 200))).unwrap();
    let (original, time) = (fs::read(&raw).unwrap(), fs::metadata(&raw).unwrap().modified().unwrap());
    let files = || fs::read_dir(&d.0).unwrap().count();
    assert!(keeps_only_steps(&raw) && own_look(&raw, 0).is_none());
    let one = save(job(&raw, &find(&raw, None, 0).open, brighter(1.0), 0)).unwrap();
    assert!(!one.in_place);
    assert_eq!(files(), 1, "no picture and no .PicCraft folder");
    note(&raw, &one.value);
    let plain = crate::disk_cache::decode_original_for_export(&raw, 0, &Default::default()).unwrap().image.to_rgb8();
    let shown = drawn(&raw, 0);
    assert_eq!(shown.dimensions(), plain.dimensions());
    assert!(shown.get_pixel(20, 20).0[1] > plain.get_pixel(20, 20).0[1] + 20, "{:?} {:?}", shown.get_pixel(20, 20), plain.get_pixel(20, 20));
    // It is written down what it started from, so RAW Settings can change without changing the photo.
    assert!(find(&raw, Some(&one.value), 0).open.history.states.iter().all(|s| s.camera_start == Some(false)));

    // Turned later, the edits turn with it, and the picture is turned back for the usual rotation.
    let open = find(&raw, Some(&one.value), 1).open;
    let turned = save(job(&raw, &open, Edits { crop: Some([0.0, 0.0, 1.0, 0.5]), ..Default::default() }, 1)).unwrap();
    assert_eq!(turned.rotation, 1);
    note(&raw, &turned.value);
    let upright = { let look = own_look(&raw, 0).unwrap(); assert_eq!(look.after, 3); drawn(&raw, 0) };
    let (w, h) = plain.dimensions();
    assert_eq!(upright.dimensions(), (w / 2, h), "half of what is the long side once it is turned");

    // Another program changing the file doesn't take the edits away.
    fs::File::options().write(true).open(&raw).unwrap().set_modified(time + std::time::Duration::from_secs(60)).unwrap();
    let found = find(&raw, Some(&turned.value), 1);
    assert!(found.earlier.is_none() && found.open.history.now().crop.is_some() && own_look(&raw, 1).is_some());

    // Reset: the RAW as it is, with its steps still there.
    let back = save(job(&raw, &found.open, Edits::default(), 1)).unwrap();
    note(&raw, &back.value);
    assert!(own_look(&raw, 1).is_none());
    assert_eq!(find(&raw, Some(&back.value), 1).open.history.states.len(), 4);
    assert_eq!((fs::read(&raw).unwrap(), files()), (original, 2));
}

#[test]
fn a_finished_picture_from_an_earlier_beta_is_only_shown_without_steps_and_never_touched() {
    let d = dir("finished");
    let raw = d.0.join("a.DNG");
    fs::write(&raw, crate::export::tests::dng_with_camera_picture(300, 200, (300, 200))).unwrap();
    fs::create_dir(d.0.join(FOLDER)).unwrap();
    let finished = finished_path(&raw);
    RgbImage::from_pixel(50, 40, Rgb([9, 200, 9])).save(&finished).unwrap();
    fs::File::options().write(true).open(&finished).unwrap().set_modified(fs::metadata(&raw).unwrap().modified().unwrap()).unwrap();
    let old = fs::read(&finished).unwrap();
    let size = || crate::disk_cache::decode_source_for_export(&raw, 0, &Default::default()).unwrap().image.to_rgb8().dimensions();
    assert_eq!((stand_in(&raw), size()), (Some(finished.clone()), (50, 40)), "its steps are gone");
    note(&raw, &serde_json::json!({ "version": 99 }));
    assert_eq!((stand_in(&raw), own_look(&raw, 0).is_none()), (Some(finished.clone()), true), "they can't be read");

    let mut value = save(job(&raw, &find(&raw, None, 0).open, brighter(1.0), 0)).unwrap().value;
    for edits in [brighter(0.5), Edits::default()] {
        note(&raw, &value);
        assert!(stand_in(&raw).is_none(), "the steps are what counts");
        value = save(job(&raw, &find(&raw, Some(&value), 0).open, edits, 0)).unwrap().value;
    }
    assert_eq!(fs::read(&finished).unwrap(), old);
    // It still goes along with its photo.
    let new = d.0.join("b.DNG");
    fs::rename(&raw, &new).unwrap();
    assert!(move_along(&raw, &new).is_empty());
    assert_eq!((fs::read(finished_path(&new)).unwrap(), files_of(&new)), (old, vec![finished_path(&new)]));
}

#[test]
fn a_tiff_keeps_its_steps_and_a_photo_that_cant_be_read_keeps_nothing() {
    let d = dir("tiff");
    let photo = d.0.join("a.tif");
    picture(&photo);
    let original = fs::read(&photo).unwrap();
    let one = save(job(&photo, &find(&photo, None, 0).open, Edits { crop: Some([0.0, 0.0, 0.5, 1.0]), ..Default::default() }, 0)).unwrap();
    note(&photo, &one.value);
    let shown = drawn(&photo, 0);
    assert_eq!((shown.dimensions(), shown.get_pixel(30, 40).0), ((60, 80), [200, 40, 40]));
    assert_eq!(fs::read(&photo).unwrap(), original);
    // A JPEG that is gone for a moment isn't taken for a file that is never written to.
    let missing = d.0.join("b.jpg");
    picture(&missing);
    let job = job(&missing, &find(&missing, None, 0).open, brighter(1.0), 0);
    fs::remove_file(&missing).unwrap();
    assert!(matches!(save(job), Err(Problem::Failed(_))));
    assert!(!keeps_only_steps(&missing) && !d.0.join(FOLDER).exists());
}

#[test]
fn originals_move_along_and_never_replace_one_that_is_there() {
    let d = dir("move");
    let other = d.0.join("other");
    fs::create_dir_all(other.join(FOLDER)).unwrap();
    let photo = d.0.join("a.jpg");
    picture(&photo);
    let original = fs::read(&photo).unwrap();
    let one = save(job(&photo, &find(&photo, None, 0).open, brighter(1.0), 0)).unwrap();
    fs::write(other.join(FOLDER).join("b.jpg"), b"left by another photo").unwrap();
    let new = other.join("b.jpg");
    fs::rename(&photo, &new).unwrap();
    assert!(move_along(&photo, &new).is_empty());
    assert_eq!(fs::read(kept_path(&new)).unwrap(), original);
    assert_eq!(fs::read(other.join(FOLDER).join("b (earlier 1).jpg")).unwrap(), b"left by another photo");
    assert!(!d.0.join(FOLDER).exists());
    let found = find(&new, Some(&one.value), 0);
    assert_eq!((found.open.original, files_of(&new).len()), (kept_path(&new), 1));
    // Only the letters' case changes.
    let upper = other.join("B.jpg");
    fs::rename(&new, &upper).unwrap();
    assert!(move_along(&new, &upper).is_empty() && kept_path(&upper).is_file());
}

#[test]
fn the_camera_settings_stay_in_a_saved_photo() {
    let d = dir("exif");
    let photo = d.0.join("a.jpg");
    let details = craft_metadata::Metadata { iso: Some(200), ..Default::default() };
    let img = image::DynamicImage::ImageRgb8(RgbImage::from_pixel(60, 40, Rgb([90, 90, 90])));
    fs::write(&photo, crate::export::encode(&img, false, 90, None, Some(craft_metadata::write_exif(&details))).unwrap()).unwrap();
    save(job(&photo, &find(&photo, None, 0).open, brighter(1.0), 0)).unwrap();
    assert_eq!(craft_metadata::extract(&fs::read(&photo).unwrap()).iso, Some(200));
}

#[test]
fn the_hidden_folder_is_never_scanned_or_watched() {
    assert!(crate::scanner::is_excluded_dir(FOLDER));
    let event = |p: PathBuf| notify::Event::new(notify::EventKind::Create(notify::event::CreateKind::File)).add_path(p);
    let d = dir("watch");
    assert!(!crate::scanner::is_relevant_watch_event(&event(d.0.join(FOLDER).join("a.jpg")), &[]));
    assert!(!crate::scanner::is_relevant_watch_event(&event(d.0.join(FOLDER)), &[]));
    assert!(crate::scanner::is_relevant_watch_event(&event(d.0.join("a.jpg")), &[]));
}

#[test]
fn picasas_original_is_found_and_restored_beside_the_photo() {
    let d = dir("picasa");
    let photo = d.0.join("a.jpg");
    picture(&photo);
    let untouched = fs::read(&photo).unwrap();
    let edited = |n: u8| { RgbImage::from_pixel(80, 120, Rgb([n, n, n])).save(&photo).unwrap(); fs::read(&photo).unwrap() };
    let grey = edited(90);
    assert_eq!(picasa_original(&photo, &photo), None);

    // Anyone can have a folder called Originals. Picasa's lists the photo.
    let old = d.0.join("Originals");
    fs::create_dir(&old).unwrap();
    fs::write(old.join("a.jpg"), &untouched).unwrap();
    assert_eq!(picasa_original(&photo, &photo), None);
    fs::write(old.join(".picasa.ini"), "[b.jpg]\r\nwidth=1\r\n").unwrap();
    assert_eq!(picasa_original(&photo, &photo), None);
    fs::write(old.join(".picasa.ini"), "[b.jpg]\r\n[A.JPG]\r\nwidth=120\r\n").unwrap();
    assert!(picasa_original(&photo, &photo).is_some_and(|p| p.parent() == Some(old.as_path())));
    fs::remove_dir_all(&old).unwrap();

    // The newer folder. A second save in Picasa adds a.1.jpg, which isn't the untouched one.
    let folder = d.0.join(".picasaoriginals");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.jpg"), &untouched).unwrap();
    fs::write(folder.join("a.1.jpg"), b"in between").unwrap();
    let theirs = picasa_original(&photo, &photo).unwrap();
    assert_eq!(theirs, folder.join("a.jpg"));
    assert_eq!(picasa_original(&theirs, &theirs), None);

    // Names that are taken, also by what an earlier photo left behind, are skipped.
    let name = |n: &str| d.0.join(n);
    fs::write(name("a_original.jpg"), b"someone's own").unwrap();
    fs::create_dir(name(FOLDER)).unwrap();
    fs::write(name(FOLDER).join("a_original 2.jpg"), b"left behind").unwrap();
    fs::write(folder.join("a_original 3.jpg"), b"Picasa's of another").unwrap();
    assert_eq!(restored(&photo, &theirs), None);
    let (copy, new) = restore(&photo, &theirs).unwrap();
    assert!(new && copy == name("a_original 4.jpg"));
    assert_eq!(fs::read(&copy).unwrap(), untouched);
    assert_eq!(seconds(&copy), seconds(&theirs));
    assert_eq!((fs::read(&photo).unwrap(), fs::read(&theirs).unwrap(), fs::read(name("a_original.jpg")).unwrap()), (grey, untouched.clone(), b"someone's own".to_vec()));
    assert_eq!(picasa_original(&copy, &copy), None);
    // A second time finds it, also once it is edited.
    assert_eq!(restore(&photo, &theirs).unwrap(), (copy.clone(), false));
    save(job(&copy, &find(&copy, None, 0).open, brighter(0.5), 0)).unwrap();
    assert_ne!(fs::read(&copy).unwrap(), untouched);
    assert_eq!(restored(&photo, &theirs), Some(copy));
}

/// A photo that Picasa saved twice: its original, the one in between, and Picasa's note.
fn from_picasa(folder: &Path, name: &str, note: &str) {
    fs::create_dir_all(folder).unwrap();
    let (stem, ext) = name.rsplit_once('.').unwrap();
    fs::write(folder.join(name), format!("original of {name}")).unwrap();
    fs::write(folder.join(format!("{stem}.1.{}", ext.to_lowercase())), format!("between {name}")).unwrap();
    let ini = folder.join(".picasa.ini");
    let before = fs::read_to_string(&ini).unwrap_or_default();
    let _ = fs::remove_file(&ini);
    fs::write(&ini, format!("{before}[{name}]\r\n{note}\r\n")).unwrap();
    crate::platform::hide_folder(&ini);
}

fn text(path: PathBuf) -> String { fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())) }

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// Renames the photo's own file, then does what a move in PicCraft does.
fn go(old: &Path, new: &Path) {
    fs::rename(old, new).unwrap();
    assert_eq!(move_along(old, new), vec![]);
}

#[test]
fn picasas_originals_and_notes_move_with_the_photo_and_back() {
    let d = dir("picasa_move");
    let other = d.0.join("other");
    fs::create_dir(&other).unwrap();
    let (a, b) = (d.0.join("a.JPG"), other.join("b.JPG"));
    fs::write(&a, "a").unwrap();
    let from = d.0.join(".picasaoriginals");
    from_picasa(&from, "a.JPG", "rotate=rotate(3)\r\nwidth=10");
    from_picasa(&from, "c.JPG", "width=20");
    let whole = text(from.join(".picasa.ini"));

    go(&a, &b);
    let to = other.join(".picasaoriginals");
    assert_eq!(names(&to), [".picasa.ini", "b.1.jpg", "b.JPG"]);
    assert_eq!((text(to.join("b.JPG")), text(to.join("b.1.jpg"))), ("original of a.JPG".into(), "between a.JPG".into()));
    assert_eq!(text(to.join(".picasa.ini")), "[b.JPG]\r\nrotate=rotate(3)\r\nwidth=10\r\n");
    assert_eq!(names(&from), [".picasa.ini", "c.1.jpg", "c.JPG"]);
    assert_eq!(text(from.join(".picasa.ini")), "[c.JPG]\r\nwidth=20\r\n");
    assert_eq!(crate::platform::is_hidden(&to.join(".picasa.ini")), cfg!(windows));
    assert_eq!(crate::platform::is_hidden(&from.join(".picasa.ini")), cfg!(windows));

    // Undone: the same files and notes, and nothing stays in the other folder.
    go(&b, &a);
    assert!(!to.exists());
    assert_eq!(names(&from), [".picasa.ini", "a.1.jpg", "a.JPG", "c.1.jpg", "c.JPG"]);
    let sections = |s: &str| { let mut v: Vec<String> = s.split('[').map(String::from).collect(); v.sort(); v };
    assert_eq!(sections(&text(from.join(".picasa.ini"))), sections(&whole));
}

#[test]
fn picasas_originals_take_the_photos_new_name() {
    let d = dir("picasa_rename");
    let photo = d.0.join("a.jpg");
    fs::write(&photo, "a").unwrap();
    let folder = d.0.join(".picasaoriginals");
    from_picasa(&folder, "a.jpg", "rotate=rotate(1)");
    from_picasa(&folder, "z.jpg", "width=5");
    let new = d.0.join("b.jpg");
    go(&photo, &new);
    assert_eq!(names(&folder), [".picasa.ini", "b.1.jpg", "b.jpg", "z.1.jpg", "z.jpg"]);
    assert_eq!(text(folder.join(".picasa.ini")), "[b.jpg]\r\nrotate=rotate(1)\r\n[z.jpg]\r\nwidth=5\r\n");
    // Only the letters' case.
    let upper = d.0.join("B.jpg");
    go(&new, &upper);
    assert_eq!(names(&folder), [".picasa.ini", "B.1.jpg", "B.jpg", "z.1.jpg", "z.jpg"]);
    assert!(text(folder.join(".picasa.ini")).starts_with("[B.jpg]\r\nrotate=rotate(1)\r\n[z.jpg]"));
    // To a name that looks like one of Picasa's numbered files.
    let odd = d.0.join("B.1.jpg");
    go(&upper, &odd);
    assert_eq!((text(folder.join("B.1.jpg")), text(folder.join("B.1.1.jpg"))), ("original of a.jpg".into(), "between a.jpg".into()));
    assert_eq!(names(&folder).len(), 5);
}

#[test]
fn picasas_originals_never_replace_another_ones() {
    let d = dir("picasa_clash");
    let other = d.0.join("other");
    fs::create_dir(&other).unwrap();
    let photo = d.0.join("a.jpg");
    fs::write(&photo, "a").unwrap();
    from_picasa(&d.0.join(".picasaoriginals"), "a.jpg", "rotate=rotate(1)");
    // Left behind by another b.jpg, and b.1.jpg is a photo with its own original.
    let to = other.join(".picasaoriginals");
    from_picasa(&to, "b.jpg", "rotate=rotate(2)");
    fs::write(other.join("b.1.jpg"), "a photo").unwrap();
    go(&photo, &other.join("b.jpg"));
    assert_eq!(names(&to), [".picasa.ini", "b (earlier 1).jpg", "b.1.jpg", "b.2.jpg", "b.jpg"]);
    let read = |name: &str| text(to.join(name));
    assert_eq!([read("b.jpg"), read("b.2.jpg"), read("b.1.jpg"), read("b (earlier 1).jpg")],
        ["original of a.jpg", "between a.jpg", "between b.jpg", "original of b.jpg"]);
    assert_eq!(read(".picasa.ini"), "[b (earlier 1).jpg]\r\nrotate=rotate(2)\r\n[b.jpg]\r\nrotate=rotate(1)\r\n");
    // Deleting takes the photo's own, and not those of b.1.jpg or the earlier one.
    assert_eq!(files_of(&other.join("b.jpg")), [to.join("b.jpg"), to.join("b.2.jpg")]);
    assert_eq!(files_of(&other.join("b.1.jpg")), [to.join("b.1.jpg")]);
}

#[test]
fn a_folder_that_is_only_called_originals_is_left_alone() {
    let d = dir("picasa_older");
    let other = d.0.join("other");
    let mine = other.join("Originals");
    fs::create_dir_all(&mine).unwrap();
    fs::write(mine.join("a.jpg"), "my own").unwrap();
    // Not Picasa's: nothing goes along, and nothing is deleted.
    fs::write(other.join("a.jpg"), "a").unwrap();
    assert!(files_of(&other.join("a.jpg")).is_empty());
    go(&other.join("a.jpg"), &other.join("c.jpg"));
    assert_eq!(names(&mine), ["a.jpg"]);

    // Picasa's older folder keeps its name where it can, and doesn't mix with someone's own.
    let photo = d.0.join("a.jpg");
    fs::write(&photo, "a").unwrap();
    from_picasa(&d.0.join("Originals"), "a.jpg", "rotate=rotate(1)");
    let third = d.0.join("third");
    fs::create_dir(&third).unwrap();
    go(&photo, &third.join("a.jpg"));
    assert_eq!(names(&third.join("Originals")), [".picasa.ini", "a.1.jpg", "a.jpg"]);
    assert!(!d.0.join("Originals").exists());
    go(&third.join("a.jpg"), &other.join("a.jpg"));
    assert_eq!((names(&mine), text(mine.join("a.jpg"))), (vec!["a.jpg".to_string()], "my own".into()));
    assert_eq!(names(&other.join(".picasaoriginals")), [".picasa.ini", "a.1.jpg", "a.jpg"]);
}

#[test]
fn a_move_that_fails_puts_picasas_files_back() {
    let d = dir("picasa_fails");
    let other = d.0.join("other");
    fs::create_dir(&other).unwrap();
    let photo = d.0.join("a.jpg");
    fs::write(&photo, "a").unwrap();
    let from = d.0.join(".picasaoriginals");
    from_picasa(&from, "a.jpg", "rotate=rotate(1)");
    let note = text(from.join(".picasa.ini"));
    // The notes can't be written where a folder has their name.
    fs::create_dir_all(other.join(".picasaoriginals/.picasa.ini")).unwrap();
    fs::rename(&photo, other.join("a.jpg")).unwrap();
    let problems = move_along(&photo, &other.join("a.jpg"));
    assert!(problems.len() == 1 && problems[0].1.contains("original that Picasa kept"), "{problems:?}");
    assert_eq!((names(&from), text(from.join(".picasa.ini"))), (vec![".picasa.ini".to_string(), "a.1.jpg".into(), "a.jpg".into()], note.clone()));
    assert_eq!(names(&other.join(".picasaoriginals")), [".picasa.ini"]);

    // The note was written already when the photo's file turns out not to fit.
    let third = d.0.join("third");
    let to = third.join(".picasaoriginals");
    from_picasa(&to, "c.jpg", "width=5");
    fs::create_dir(to.join("a.jpg")).unwrap();
    let there = text(to.join(".picasa.ini"));
    fs::rename(other.join("a.jpg"), &photo).unwrap();
    fs::rename(&photo, third.join("a.jpg")).unwrap();
    assert_eq!(move_along(&photo, &third.join("a.jpg")).len(), 1);
    assert_eq!((names(&from), text(from.join(".picasa.ini"))), (vec![".picasa.ini".to_string(), "a.1.jpg".into(), "a.jpg".into()], note));
    assert_eq!((names(&to), text(to.join(".picasa.ini"))), (vec![".picasa.ini".to_string(), "a.jpg".into(), "c.1.jpg".into(), "c.jpg".into()], there));
}

#[test]
fn an_older_folder_with_files_left_stays_picasas() {
    let d = dir("picasa_left");
    let other = d.0.join("other");
    fs::create_dir(&other).unwrap();
    let photo = d.0.join("a.jpg");
    fs::write(&photo, "a").unwrap();
    let folder = d.0.join("Originals");
    // Listed twice, as Picasa sometimes does, and beside a file that has no note.
    from_picasa(&folder, "a.jpg", "width=5\r\n[a.jpg]\r\nwidth=5");
    fs::write(folder.join("unlisted.jpg"), "u").unwrap();
    go(&photo, &other.join("a.jpg"));
    assert_eq!(names(&folder), [".picasa.ini", "unlisted.jpg"]);
    assert_eq!(text(other.join("Originals/.picasa.ini")), "[a.jpg]\r\nwidth=5\r\n[a.jpg]\r\nwidth=5\r\n");
    go(&other.join("a.jpg"), &photo);
    assert_eq!(names(&folder), [".picasa.ini", "a.1.jpg", "a.jpg", "unlisted.jpg"]);
}

/// Compares the finished pictures that Betas 12 and 13 left with what is now drawn from the steps.
/// It only reads, and writes small copies of both to PICCRAFT_OUT if that is set.
#[test]
#[ignore = "set PICCRAFT_COMPARE to edited photos, separated by |"]
fn old_finished_pictures_look_like_what_is_drawn_now() {
    crate::heic::register();
    let photos = std::env::var("PICCRAFT_COMPARE").unwrap();
    let previews = crate::raw_settings::CameraPreviews::from_config(&crate::model::AppConfig::load());
    std::thread::scope(|scope| for photo in photos.split('|').map(PathBuf::from) {
        let previews = &previews;
        scope.spawn(move || {
            let name = photo.file_name().unwrap().to_string_lossy().into_owned();
            let mut old = image::open(finished_path(&photo)).unwrap();
            // It has the photo's own colors, and what is drawn has the screen's.
            let icc = crate::color_profile::of_file(&finished_path(&photo));
            if let Some(colors) = icc.and_then(|icc| crate::color_profile::ToSrgb::of(&icc)) { colors.convert(&mut old); }
            let old = old.to_rgb8();
            let look = own_look(&photo, 0).expect("its steps");
            let new = crate::export::version_picture(&look, 0, previews).unwrap().0;
            // The old one went through a JPEG, so this one does too.
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95).encode_image(&new.to_rgb8()).unwrap();
            let new = image::load_from_memory(bytes.get_ref()).unwrap().to_rgb8();
            assert_eq!(old.dimensions(), new.dimensions(), "{name}");
            let (mut sum, mut most, mut off) = (0u64, 0u8, 0u64);
            for (a, b) in old.as_raw().iter().zip(new.as_raw()) {
                let d = a.abs_diff(*b);
                sum += u64::from(d);
                most = most.max(d);
                off += u64::from(d > 8);
            }
            let n = old.as_raw().len() as f64;
            println!("{name}: {:?}, mean difference {:.3}, largest {most}, {:.4}% over 8", old.dimensions(), sum as f64 / n, off as f64 * 100.0 / n);
            if let Ok(out) = std::env::var("PICCRAFT_OUT") {
                for (which, picture) in [("old", old), ("new", new)] {
                    image::DynamicImage::ImageRgb8(picture).thumbnail(900, 900).save(Path::new(&out).join(format!("{name}-{which}.png"))).unwrap();
                }
            }
        });
    });
}
