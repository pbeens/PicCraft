//! Converts a RAW that PicCraft can't read to DNG by running Adobe's DNG Converter, if the person
//! has installed it. The RAW itself is never changed, and no file is ever replaced.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Makes a DNG of the first file in the folder given second.
pub type Converter = Arc<dyn Fn(&Path, &Path) -> Result<(), String> + Send + Sync>;

/// One photo takes a few seconds. This is for a converter that hangs.
const LONGEST: Duration = Duration::from_secs(180);

#[derive(Debug)]
pub struct Made {
    pub path: PathBuf,
    /// The DNG was not there before.
    pub new: bool,
}

/// Adobe's DNG Converter, if it is installed. There is none for Linux.
pub fn find() -> Option<Converter> {
    let program = places().into_iter().find(|p| p.is_file())?;
    Some(Arc::new(move |raw: &Path, folder: &Path| run(&program, raw, folder)))
}

fn places() -> Vec<PathBuf> {
    if cfg!(target_os = "windows") {
        ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"].iter()
            .filter_map(std::env::var_os)
            .flat_map(|programs| {
                let adobe = PathBuf::from(programs).join("Adobe");
                [adobe.join("Adobe DNG Converter").join("Adobe DNG Converter.exe"), adobe.join("Adobe DNG Converter.exe")]
            }).collect()
    } else if cfg!(target_os = "macos") {
        vec!["/Applications/Adobe DNG Converter.app/Contents/MacOS/Adobe DNG Converter".into()]
    } else {
        Vec::new()
    }
}

fn run(program: &Path, raw: &Path, folder: &Path) -> Result<(), String> {
    use std::process::Stdio;
    let mut command = std::process::Command::new(program);
    // Lossless compression, and no preview of its own: PicCraft draws the sensor data.
    command.args(["-c", "-p0", "-d"]).arg(folder).arg(raw)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|e| format!("Adobe's DNG Converter could not be started: {e}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err("Adobe's DNG Converter could not convert it".into()),
            Ok(None) if started.elapsed() < LONGEST => std::thread::sleep(Duration::from_millis(40)),
            stuck => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match stuck { Err(e) => e.to_string(), _ => "Adobe's DNG Converter took too long".into() });
            }
        }
    }
}

/// A folder outside the library that is deleted afterwards.
struct Workplace(PathBuf);

impl Workplace {
    fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let folder = std::env::temp_dir().join(format!("piccraft_dng_{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Workplace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn readable(dng: &Path) -> bool {
    std::fs::read(dng).is_ok_and(|bytes| craft_raw::decode(&bytes).is_ok())
}

/// The DNG of this RAW: beside it, with the same name. One that is there already is used as it is.
/// Takes seconds, so not for the window's own thread.
pub fn convert(raw: &Path, converter: &Converter) -> Result<Made, String> {
    let target = raw.with_extension("dng");
    let name = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if std::fs::symlink_metadata(&target).is_ok() {
        return if readable(&target) { Ok(Made { path: target, new: false }) }
            else { Err(format!("There is already a file called {name}, which PicCraft can't read")) };
    }
    let work = Workplace::new().map_err(|e| format!("There is no room to convert it in: {e}"))?;
    converter(raw, &work.0)?;
    let made = std::fs::read_dir(&work.0).into_iter().flatten().flatten().map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dng")))
        .ok_or("Adobe's DNG Converter made no file")?;
    if !readable(&made) { return Err("PicCraft can't read the DNG that was made".into()); }
    crate::import::copy_new(&made, &target)?;
    Ok(Made { path: target, new: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("piccraft_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn making(bytes: Vec<u8>) -> Converter {
        Arc::new(move |raw: &Path, folder: &Path| {
            std::fs::write(folder.join(raw.with_extension("dng").file_name().unwrap()), &bytes).map_err(|e| e.to_string())
        })
    }

    #[test]
    fn a_dng_is_made_beside_the_raw_and_replaces_nothing() {
        let dir = folder("dng_convert");
        let raw = dir.join("a b.NEF");
        std::fs::write(&raw, b"the raw").unwrap();
        let good = crate::export::tests::dng_with_camera_picture(40, 30, (40, 30));
        let names = || { let mut n: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); n.sort(); n };

        // What can't be read never gets beside the photo.
        assert!(convert(&raw, &making(b"broken".to_vec())).unwrap_err().contains("can't read"));
        let refuses: Converter = Arc::new(|_, _| Err("no".into()));
        assert_eq!(convert(&raw, &refuses).unwrap_err(), "no");
        let silent: Converter = Arc::new(|_, _| Ok(()));
        assert!(convert(&raw, &silent).unwrap_err().contains("made no file"));
        assert_eq!(names(), ["a b.NEF"]);

        let made = convert(&raw, &making(good.clone())).unwrap();
        assert!(made.new && made.path == dir.join("a b.dng"));
        assert_eq!((std::fs::read(&made.path).unwrap(), names()), (good.clone(), vec!["a b.NEF".to_string(), "a b.dng".into()]));
        // It is there now, so the converter isn't needed.
        let again = convert(&raw, &refuses).unwrap();
        assert!(!again.new && again.path == made.path);
        std::fs::write(&made.path, b"something else").unwrap();
        assert!(convert(&raw, &making(good)).unwrap_err().contains("already a file called a b.dng"));
        assert_eq!((std::fs::read(&made.path).unwrap(), std::fs::read(&raw).unwrap()), (b"something else".to_vec(), b"the raw".to_vec()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Needs Adobe's DNG Converter, and PICCRAFT_NEF with the path of a High Efficiency NEF, which
    /// is copied first.
    #[test]
    #[ignore]
    fn adobes_converter_makes_a_dng_of_a_real_nef() {
        let dir = folder("dng_real");
        let raw = dir.join("é 写真.NEF");
        std::fs::copy(std::env::var_os("PICCRAFT_NEF").expect("PICCRAFT_NEF"), &raw).unwrap();
        assert_eq!(crate::disk_cache::sensor_data(&raw), crate::disk_cache::SensorData::HighEfficiency);
        let started = Instant::now();
        let made = convert(&raw, &find().expect("installed")).unwrap();
        println!("{:?}, {} bytes", started.elapsed(), std::fs::metadata(&made.path).unwrap().len());
        assert_eq!(crate::disk_cache::sensor_data(&made.path), crate::disk_cache::SensorData::Readable);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
