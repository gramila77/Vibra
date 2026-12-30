//! Настройки и журнал лежат в профиле пользователя, а не рядом с exe.
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_SET_VALUE},
    RegKey,
};

pub type Res<T> = Result<T, String>;
pub fn atomic(path: &Path, data: &[u8]) -> Res<()> {
    let dir = path.parent().ok_or("Не указан каталог файла")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".vibra-{}-{}.tmp", std::process::id(), stamp()));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let saved = out.write_all(data).and_then(|_| out.sync_all());
    drop(out);
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let result = saved.and_then(|_| {
        if unsafe {
            MoveFileExW(
                wide(&tmp).as_ptr(),
                wide(path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    });
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result.map_err(|e| format!("Не удалось записать {}. {e}", path.display()))
}
fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
#[cfg(not(test))]
pub fn root() -> PathBuf {
    PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join("CS2VibranceController")
}
#[cfg(test)]
pub fn root() -> PathBuf {
    thread_local! { static FOLDER: PathBuf = env::temp_dir().join(format!("vibra-test-{}-{}",std::process::id(),stamp())); }
    FOLDER.with(Clone::clone)
}
pub fn location(s: &str) -> PathBuf {
    let expanded = s
        .split('%')
        .enumerate()
        .map(|(i, k)| {
            if i % 2 == 0 {
                k.to_owned()
            } else {
                env::var(k).unwrap_or_else(|_| format!("%{k}%"))
            }
        })
        .collect::<String>();
    root().join(expanded)
}
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENTRY: &str = "CS2VibranceController";
fn command() -> io::Result<String> {
    Ok(format!("\"{}\" --tray", env::current_exe()?.display()))
}
pub fn autostart() -> bool {
    let value = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|k| k.get_value::<String, _>(ENTRY));
    matches!((value,command()),(Ok(a),Ok(b)) if a.eq_ignore_ascii_case(&b))
}
pub fn startup(on: bool) -> io::Result<()> {
    let (key, _) =
        RegKey::predef(HKEY_CURRENT_USER).create_subkey_with_flags(RUN, KEY_SET_VALUE)?;
    if on {
        key.set_value(ENTRY, &command()?)
    } else {
        key.delete_value(ENTRY)
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub auto: bool,
    pub cs2: u8,
    pub desktop: u8,
    #[serde(alias = "aoc_id")]
    pub monitor_id: String,
    #[serde(alias = "aoc_port")]
    pub port: u32,
    pub return_pending: bool,
    pub preview_return: Option<u8>,
    pub menu_fps: u32,
    pub preset: usize,
    pub cfg_folder: String,
    pub steam: String,
    pub autoexec: String,
    pub logs: String,
    pub backups: String,
    pub performance: bool,
    pub game_flags: u32,
}
impl Default for Config {
    fn default() -> Self {
        Self{auto:true,cs2:100,desktop:60,monitor_id:String::new(),port:0,return_pending:false,preview_return:None,
        menu_fps:60,preset:0,cfg_folder:String::new(),steam:r"%ProgramFiles(x86)%\Steam".into(),
        autoexec:r"%ProgramFiles(x86)%\Steam\steamapps\common\Counter-Strike Global Offensive\game\csgo\cfg\autoexec.cfg".into(),
        logs:"logs".into(),backups:"backups".into(),performance:false,game_flags:crate::game_mode::DEFAULT_FLAGS}
    }
}
impl Config {
    pub fn load() -> Res<Self> {
        let file = root().join("config.json");
        if !file.try_exists().map_err(|e| e.to_string())? {
            let c = Self::default();
            c.save()?;
            return Ok(c);
        }
        let data = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let c: Self = serde_json::from_str(data.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("Проверьте {}. {e}", file.display()))?;
        if c.cs2 > 100
            || c.desktop > 100
            || c.preview_return.unwrap_or(0) > 100
            || c.preset > 1
            || !matches!(c.menu_fps, 60 | 90 | 120 | 200)
        {
            return Err("Проверьте проценты, preset и menu_fps в config.json.".into());
        }
        Ok(c)
    }
    pub fn save(&self) -> Res<()> {
        atomic(
            &root().join("config.json"),
            &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
        )
    }
    pub fn log(&self, s: &str) {
        let dir = location(&self.logs);
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("app.log");
        if fs::metadata(&path).is_ok_and(|f| f.len() > 1024 * 1024) {
            let _ = fs::rename(&path, dir.join("app.old.log"));
        }
        if let Ok(mut f) = fs::OpenOptions::new().append(true).create(true).open(path) {
            let _ = writeln!(f, "{}  {s}", stamp() / 1_000_000_000);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate() {
        let c: Config =
            serde_json::from_str(r#"{"aoc_id":"PnP","aoc_port":4,"locked_last":63,"desktop":72}"#)
                .unwrap();
        assert_eq!(
            (c.monitor_id.as_str(), c.port, c.desktop, c.cs2, c.menu_fps),
            ("PnP", 4, 72, 100, 60)
        );
    }
    #[test]
    fn atomic_replaces() {
        let f = env::temp_dir().join(format!("vibra-{}.json", stamp()));
        atomic(&f, b"old").unwrap();
        atomic(&f, b"new").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"new");
        fs::remove_file(f).unwrap();
    }
}
