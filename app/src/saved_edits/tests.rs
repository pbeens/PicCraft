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
        history, edits, record: open.record.clone(), picasa: 0, rotation, camera_previews: Default::default(), jpeg: false, version: false,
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
    assert!(one.in_place && one.rotation == 0 && one.copy.is_none());
    assert_eq!(fs::read(kept_path(&photo)).unwrap(), original);
    assert!(pixel(&photo, 20, 40)[0] > 220);
    assert!(stand_in(&photo).is_none());

    // Opened again, from the original and with the edits.
    let found = find(&photo, Some(&one.value), 0);
    assert!(found.earlier.is_none() && !found.unreadable && !found.needs_saving);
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

#[test]
fn a_raw_is_never_written_to_and_shows_its_finished_picture() {
    let d = dir("raw");
    let raw = d.0.join("a.DNG");
    let bytes = crate::export::tests::dng_with_camera_picture(300, 200, (300, 200));
    fs::write(&raw, bytes).unwrap();
    let (original, time) = (fs::read(&raw).unwrap(), fs::metadata(&raw).unwrap().modified().unwrap());
    let open = find(&raw, None, 0).open;
    let mut first = job(&raw, &open, brighter(1.0), 0);
    first.jpeg = true;
    let one = save(first).unwrap();
    assert!(!one.in_place && one.problem.is_none());
    let (copy, new) = one.copy.clone().unwrap();
    assert_eq!((copy.file_name().unwrap().to_str().unwrap(), new), ("a_edited.jpg", true));
    assert_eq!((fs::read(&raw).unwrap(), fs::metadata(&raw).unwrap().modified().unwrap()), (original.clone(), time));
    let finished = stand_in(&raw).unwrap();

    // What the library and an export now read.
    let shown = crate::disk_cache::decode_source_for_export(&raw, 0, &Default::default()).unwrap().image.to_rgb8();
    let plain = crate::disk_cache::decode_original_for_export(&raw, 0, &Default::default()).unwrap().image.to_rgb8();
    assert_eq!(shown.dimensions(), plain.dimensions());
    assert!(shown.get_pixel(20, 20).0[1] > plain.get_pixel(20, 20).0[1] + 20, "{:?} {:?}", shown.get_pixel(20, 20), plain.get_pixel(20, 20));

    // The next save updates the edited JPEG, unless someone else has changed it.
    let open = find(&raw, Some(&one.value), 0).open;
    let mut second = job(&raw, &open, brighter(-1.0), 0);
    second.jpeg = true;
    let two = save(second).unwrap();
    assert_eq!(two.copy.clone().unwrap(), (copy.clone(), false));
    fs::write(&copy, b"mine now").unwrap();
    let mut third = job(&raw, &two.open, brighter(0.5), 0);
    third.jpeg = true;
    let three = save(third).unwrap();
    assert_eq!(three.copy.unwrap().0.file_name().unwrap(), "a_edited (1).jpg");
    assert_eq!(fs::read(&copy).unwrap(), b"mine now");

    // Turned later, the edits turn too, and the file's own turn stays PicCraft's.
    let open = find(&raw, Some(&three.value), 1).open;
    let turned = save(job(&raw, &open, Edits { crop: Some([0.0, 0.0, 1.0, 0.5]), ..Default::default() }, 1)).unwrap();
    assert_eq!(turned.rotation, 1);
    let (w, h) = image::image_dimensions(&finished).unwrap();
    assert!(w < h, "{w} x {h}: turned back, so that the usual rotation brings it upright");

    // Changed by another program: its new contents are shown, and the edits are still there.
    fs::File::options().write(true).open(&raw).unwrap().set_modified(time + std::time::Duration::from_secs(60)).unwrap();
    assert!(stand_in(&raw).is_none());
    let found = find(&raw, Some(&turned.value), 1);
    assert!(found.needs_saving && found.open.history.now().crop.is_some());

    let back = save(job(&raw, &found.open, Edits::default(), 1)).unwrap();
    assert!(!finished.exists() && fs::read(&raw).unwrap() == original);
    assert!(!find(&raw, Some(&back.value), 1).needs_saving);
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
