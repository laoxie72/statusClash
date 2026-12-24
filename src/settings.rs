use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub fn directory() -> io::Result<PathBuf> {
    let dir = PathBuf::from(
        env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("LOCALAPPDATA missing"))?,
    )
    .join("StatusClash");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

// The OS releases the exclusive handle even after a crash.
pub fn acquire(dir: &Path) -> io::Result<Option<fs::File>> {
    match fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(dir.join("instance.lock"))
    {
        Ok(file) => Ok(Some(file)),
        Err(e) if e.raw_os_error() == Some(32) => Ok(None),
        Err(e) => Err(e),
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub show: bool,
    pub desktop: bool,
    pub position: Option<(i32, i32)>,
    pub probe: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            show: true,
            desktop: false,
            position: None,
            probe: true,
        }
    }
}
impl Settings {
    pub fn load(dir: &Path) -> io::Result<Self> {
        match fs::read(dir.join("settings.json")) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let tmp = dir.join("settings.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, dir.join("settings.json"))
    }
}
#[test]
fn exclusive_handle_and_saved_preferences() {
    let dir = env::temp_dir().join(format!(
        "statusClash-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let guard = acquire(&dir).unwrap().unwrap();
    assert!(acquire(&dir).unwrap().is_none());
    drop(guard);
    assert!(acquire(&dir).unwrap().is_some());
    let mut prefs = Settings::load(&dir).unwrap();
    assert_eq!(prefs, Settings::default());
    prefs.desktop = true;
    prefs.position = Some((-750, 250));
    prefs.show = false;
    prefs.save(&dir).unwrap();
    assert_eq!(Settings::load(&dir).unwrap(), prefs);
    prefs.probe = false;
    prefs.save(&dir).unwrap();
    assert_eq!(Settings::load(&dir).unwrap(), prefs);
    fs::remove_file(dir.join("instance.lock")).unwrap();
    fs::remove_file(dir.join("settings.json")).unwrap();
    fs::remove_dir(dir).unwrap();
}
#[test]
fn upgrade_keeps_existing_preferences() {
    let prefs: Settings = serde_json::from_str(r#"{"show":true,"probe":false}"#).unwrap();
    assert!(prefs.show && !prefs.desktop && !prefs.probe);
}
