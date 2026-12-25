//! Настройки CS2. Планирование не меняет файлы. Сохраняем исходные байты,
//! чтобы не перекодировать комментарии и не перезаписывать чужие изменения.
use crate::{atomic, display::playing};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const VIDEO: &str = "cs2_video.txt";
const MACHINE: &str = "cs2_machine_convars.vcfg";
const MENU: &str = "fps_max_ui$2";
const RESOLUTION: &[&str] = &[
    "defaultres",
    "defaultresheight",
    "aspectratiomode",
    "fullscreen",
    "nowindowborder",
];
const COMMON: &[(&str, &str)] = &[
    ("mat_vsync", "0"),
    ("shaderquality", "0"),
    ("r_texturefilteringquality", "0"),
    ("msaa_samples", "2"),
    ("r_csgo_cmaa_enable", "0"),
    ("videocfg_shadow_quality", "0"),
    ("videocfg_dynamic_shadows", "1"),
    ("videocfg_texture_detail", "0"),
    ("videocfg_particle_detail", "0"),
    ("videocfg_ao_detail", "0"),
    ("videocfg_fsr_detail", "0"),
    ("videocfg_parallax_detail", "0"),
    ("gpu_mem_level", "3"),
    ("gpu_level", "3"),
];

#[derive(Clone, Debug)]
pub struct Plan {
    pub summary: String,
    pub changed: bool,
    folder: PathBuf,
    changes: Vec<Change>,
}

#[derive(Clone, Debug)]
struct Change {
    file: String,
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Plan {
    fn new(folder: &Path) -> Self {
        Self {
            summary: String::new(),
            changed: false,
            folder: folder.into(),
            changes: vec![],
        }
    }

    fn push(&mut self, file: &str, before: Vec<u8>, after: Vec<u8>) {
        if before != after {
            self.changed = true;
            self.changes.push(Change {
                file: file.into(),
                before,
                after,
            });
        }
    }

    fn patch(
        &mut self,
        name: &str,
        mut fields: BTreeMap<String, String>,
        resolution: bool,
    ) -> Result<(), String> {
        let before = read(&self.folder.join(name))?;
        let mut after = Vec::with_capacity(before.len());
        let mut seen = HashSet::new();
        let mut details = Vec::new();
        let menu_only = fields.len() == 1 && fields.contains_key(MENU);
        let mut menu = None;
        // За один проход сохраняем CRLF, BOM и незнакомые значения.
        for line in before.split_inclusive(|&b| b == b'\n') {
            let body = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
            let Some((raw, rest)) = quoted(body) else {
                after.extend_from_slice(line);
                continue;
            };
            let key = std::str::from_utf8(raw).unwrap_or("");
            let lookup = if key == "fps_max_ui" { MENU } else { key };
            if !fields.contains_key(lookup) {
                after.extend_from_slice(line);
                continue;
            }
            if !seen.insert(lookup) {
                return Err(format!(
                    "Поле {lookup} встречается дважды. Изменения отменены."
                ));
            }
            let Some((old, tail)) = quoted(rest) else {
                return Err(format!("Неверное значение {key} в {name}."));
            };
            let number = std::str::from_utf8(old).unwrap_or("");
            if !number.parse::<f64>().is_ok_and(f64::is_finite) {
                return Err(format!("Значение {key} в {name} не является числом."));
            }
            let new = &fields[lookup];
            if old != new.as_bytes() {
                details.push(format!(
                    "{}: {number} → {new}",
                    key.trim_start_matches("setting.")
                ));
            }
            if menu_only {
                menu = Some((number.to_owned(), new.clone()));
            }
            let end = line.len() - tail.len() - 1;
            after.extend_from_slice(&line[..end - old.len()]);
            after.extend_from_slice(new.as_bytes());
            after.extend_from_slice(&line[end..]);
        }
        fields.retain(|key, _| !seen.contains(key.as_str()));
        if seen.is_empty() {
            return Err(format!(
                "В {name} нет нужных полей. Проверьте папку аккаунта и версию CS2."
            ));
        }
        if resolution
            && RESOLUTION
                .iter()
                .any(|key| fields.contains_key(&format!("setting.{key}")))
        {
            return Err("Не все поля режима экрана найдены. Отключите перенос разрешения.".into());
        }
        if let Some((old, new)) = menu {
            self.summary = if details.is_empty() {
                format!("В меню CS2 уже установлен лимит {new} FPS.")
            } else {
                format!("Меню CS2: {old} → {new} FPS.\nЛимит FPS в матче не изменится.")
            };
        } else {
            if !self.summary.is_empty() {
                self.summary.push('\n');
            }
            self.summary
                .push_str(&format!("{name} · изменений: {}", details.len()));
            if !details.is_empty() {
                self.summary.push_str(&format!("\n{}", details.join(", ")));
            }
        }
        if !fields.is_empty() {
            self.summary.push_str(&format!(
                "\nПропущено: {}",
                fields.keys().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        self.push(name, before, after);
        Ok(())
    }
}

/// Для карточки меню читаем только текущий лимит. При неоднозначности не угадываем.
pub fn current_menu(folder: &Path) -> Option<u32> {
    let bytes = read(&folder.join(MACHINE)).ok()?;
    let mut fps = None;
    for line in bytes.split(|&b| b == b'\n') {
        let Some((key, rest)) = quoted(line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line)) else {
            continue;
        };
        if key == MENU.as_bytes() || key == b"fps_max_ui" {
            if fps.is_some() {
                return None;
            }
            fps = Some(std::str::from_utf8(quoted(rest)?.0).ok()?.parse().ok()?);
        }
    }
    fps
}

fn quoted(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let b = line.trim_ascii_start().strip_prefix(b"\"")?;
    let n = b.iter().position(|&x| x == b'"')?;
    Some((&b[..n], &b[n + 1..]))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| {
        format!(
            "Не удалось открыть {}. Проверьте папку и запустите CS2 один раз. {e}",
            path.display()
        )
    })?;
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
        return Err(format!("Неожиданный файл {}", path.display()));
    }
    fs::read(path).map_err(|e| format!("Не удалось прочитать {}. {e}", path.display()))
}

fn normalized(path: &Path) -> String {
    let s = fs::canonicalize(path)
        .unwrap_or_else(|_| path.into())
        .to_string_lossy()
        .to_lowercase();
    if let Some(unc) = s.strip_prefix(r"\\?\unc\") {
        format!(r"\\{unc}")
    } else {
        s.trim_start_matches(r"\\?\").to_string()
    }
}

fn discover(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for root in roots {
        if root.as_os_str().is_empty() {
            continue;
        }
        let Ok(ids) = fs::read_dir(root.join("userdata")) else {
            continue;
        };
        for id in ids.flatten() {
            if !id
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
            {
                continue;
            }
            let path = id.path().join("730/local/cfg");
            if path.join(VIDEO).is_file() && seen.insert(normalized(&path)) {
                paths.push(path);
            }
        }
    }
    paths.sort_by_cached_key(|p| {
        std::cmp::Reverse(fs::metadata(p.join(VIDEO)).and_then(|m| m.modified()).ok())
    });
    paths
}

pub fn accounts(steam: &Path) -> Vec<PathBuf> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        RegKey,
    };
    let mut roots = vec![steam.to_owned()];
    for (hive, key, name) in [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ] {
        if let Ok(path) = RegKey::predef(hive)
            .open_subkey(key)
            .and_then(|k| k.get_value::<String, _>(name))
        {
            roots.push(PathBuf::from(path));
        }
    }
    discover(&roots)
}

fn limit(fps: u32) -> Result<String, String> {
    if matches!(fps, 60 | 90 | 120 | 200) {
        Ok(fps.to_string())
    } else {
        Err("Допустимый лимит меню: 60, 90, 120 или 200 FPS.".into())
    }
}

pub fn plan(
    folder: &Path,
    preset: usize,
    resolution: bool,
    menu_fps: Option<u32>,
) -> Result<Plan, String> {
    let (w, h, reflex, hdr, cpu, gamma, ui) = match preset {
        0 => ("1280", "960", "2", "-1", "2", "1.48", 120),
        1 => ("1440", "1080", "0", "3", "3", "2.2", 200),
        _ => return Err("Профиль CS2 не найден.".into()),
    };
    let mut p = Plan::new(folder);
    let mut video: BTreeMap<String, String> = COMMON
        .iter()
        .map(|(k, v)| (format!("setting.{k}"), v.to_string()))
        .collect();
    for (k, v) in [
        ("r_low_latency", reflex),
        ("videocfg_hdr_detail", hdr),
        ("cpu_level", cpu),
    ] {
        video.insert(format!("setting.{k}"), v.into());
    }
    if resolution {
        for (k, v) in RESOLUTION.iter().zip([w, h, "0", "0", "1"]) {
            video.insert(format!("setting.{k}"), v.into());
        }
    }
    let fps = limit(menu_fps.unwrap_or(ui))?;
    p.patch(VIDEO, video, resolution)?;
    p.patch(
        MACHINE,
        BTreeMap::from([
            ("fps_max".into(), "0".into()),
            (MENU.into(), fps),
            ("fps_max_tools".into(), "120".into()),
            ("r_fullscreen_gamma".into(), gamma.into()),
            ("r_player_visibility_mode".into(), "1".into()),
        ]),
        false,
    )?;
    Ok(p)
}

pub fn menu_plan(folder: &Path, fps: u32) -> Result<Plan, String> {
    let mut p = Plan::new(folder);
    p.patch(MACHINE, BTreeMap::from([(MENU.into(), limit(fps)?)]), false)?;
    Ok(p)
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn backup_folder(path: &Path, base: &Path) -> PathBuf {
    // Такой же каталог, как у Vibra 1.x, включая приведение пути Windows к нижнему регистру.
    base.join(&sha(normalized(path).as_bytes())[..20])
}
fn stamp() -> String {
    format!(
        "v2-{:020}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
fn idle() -> Result<(), String> {
    if playing()? {
        Err("Закройте CS2 перед изменением файлов.".into())
    } else {
        Ok(())
    }
}

pub fn commit(plan: &Plan, base: &Path) -> Result<(), String> {
    write_changes(plan, base, idle)
}

fn write_changes(
    plan: &Plan,
    base: &Path,
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    if plan.changes.is_empty() {
        return Ok(());
    }
    check()?;
    let parent = backup_folder(&plan.folder, base);
    fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let backup = parent.join(stamp());
    fs::create_dir(&backup).map_err(|e| format!("Не удалось создать каталог копии. {e}"))?;
    let mut hashes = BTreeMap::new();
    for c in &plan.changes {
        atomic(&backup.join(&c.file), &c.before)?;
        hashes.insert(&c.file, sha(&c.before));
    }
    let manifest = backup.join("pending.json");
    atomic(
        &manifest,
        &serde_json::to_vec(&hashes).map_err(|e| e.to_string())?,
    )?;
    let mut done = 0;
    let result = (|| -> Result<(), String> {
        for c in &plan.changes {
            check()?;
            let dest = plan.folder.join(&c.file);
            if read(&dest)? != c.before {
                return Err(format!(
                    "{} изменён другой программой. Обновите просмотр.",
                    c.file
                ));
            }
            atomic(&dest, &c.after)?;
            done += 1;
            if read(&dest)? != c.after {
                return Err(format!("Не удалось проверить запись {}.", c.file));
            }
        }
        fs::rename(&manifest, backup.join("files.json")).map_err(|e| e.to_string())
    })();
    if let Err(e) = result {
        let mut failed = false;
        for c in plan.changes[..done].iter().rev() {
            let dest = plan.folder.join(&c.file);
            if !read(&dest).is_ok_and(|bytes| bytes == c.after) || atomic(&dest, &c.before).is_err()
            {
                failed = true;
            }
        }
        if failed {
            return Err(format!(
                "{e}\nПроверьте восстановление вручную. Копии: {}",
                backup.display()
            ));
        }
        return Err(e);
    }
    Ok(())
}

pub fn undo_plan(folder: &Path, base: &Path) -> Result<Plan, String> {
    let root = backup_folder(folder, base);
    let latest = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.join("files.json").is_file())
        .max()
        .ok_or("Нет резервной копии для этой папки.")?;
    let json: Value = serde_json::from_slice(&read(&latest.join("files.json"))?)
        .map_err(|_| "Повреждено описание резервной копии.")?;
    let bad = "Проверьте список файлов в резервной копии CS2.";
    let mut files = BTreeMap::new();
    match &json {
        Value::Object(map) => {
            for (name, value) in map {
                files.insert(name.as_str(), Some(value.as_str().ok_or(bad)?));
            }
        }
        // В ранних версиях сумма не записывалась.
        Value::Array(names) => {
            for name in names {
                files.insert(name.as_str().ok_or(bad)?, None);
            }
        }
        _ => return Err(bad.into()),
    }
    if files.is_empty() {
        return Err(bad.into());
    }
    let mut p = Plan::new(folder);
    for (name, expected) in files {
        if !matches!(name, VIDEO | MACHINE) {
            return Err(bad.into());
        }
        let original = read(&latest.join(name))?;
        if expected.is_some_and(|s| s != sha(&original)) {
            return Err(format!("Копия {name} повреждена. Восстановление отменено."));
        }
        p.push(name, read(&folder.join(name))?, original);
    }
    p.summary = if p.changed {
        format!(
            "Будут восстановлены целиком: {}.\nТекущее состояние сохранится в новой копии.",
            p.changes
                .iter()
                .map(|c| c.file.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    } else {
        "Файлы уже совпадают с копией.".into()
    };
    Ok(p)
}

pub fn autoexec(path: &Path, base: &Path) -> Result<String, String> {
    update_autoexec(path, base, idle)
}

fn update_autoexec(
    path: &Path,
    base: &Path,
    check: impl Fn() -> Result<(), String>,
) -> Result<String, String> {
    if !path
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("autoexec.cfg"))
        || !path.parent().is_some_and(Path::is_dir)
    {
        return Err("Проверьте путь к autoexec.cfg в настройках Vibra.".into());
    }
    check()?;
    let existed = path.try_exists().map_err(|e| e.to_string())?;
    let mut bytes = if existed { read(path)? } else { Vec::new() };
    if bytes.contains(&0) {
        return Err("Неизвестная кодировка autoexec.cfg.".into());
    }
    const BEGIN: &str = "// CS2 Vibrance Controller BEGIN";
    const END: &str = "// CS2 Vibrance Controller END";
    let block = format!("{BEGIN}\r\nfps_max 0\r\ncon_enable 1\r\n{END}");
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    let (begins, ends) = (text.matches(BEGIN).count(), text.matches(END).count());
    if begins + ends > 0 {
        if begins == 1 && ends == 1 && text.contains(&block.replace("\r\n", "\n")) {
            return Ok("Команды уже есть в autoexec.cfg.".into());
        }
        return Err("Блок Vibra был изменён вручную. Файл сохранён без правок.".into());
    }
    let mut message = "Команды добавлены в autoexec.cfg.".to_string();
    if existed {
        let backup = base.join("autoexec").join(format!("{}.cfg", stamp()));
        fs::create_dir_all(base.join("autoexec")).map_err(|e| e.to_string())?;
        atomic(&backup, &bytes)?;
        message.push_str(&format!("\nКопия: {}", backup.display()));
    }
    check()?;
    if path.try_exists().map_err(|e| e.to_string())? != existed || (existed && read(path)? != bytes)
    {
        return Err("Файл autoexec.cfg изменился. Обновите просмотр.".into());
    }
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(block.as_bytes());
    bytes.extend_from_slice(b"\r\n");
    atomic(path, &bytes)?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // У каждого теста отдельная папка. Реальные файлы Steam не открываются.
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "vibra-cs-{}-{}-{}",
                std::process::id(),
                stamp(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const VIDEO_DATA: &str = "\"setting.defaultres\" \"1920\"\n\"setting.r_low_latency\" \"1\"\n";
    const MACHINE_DATA:&str = "\u{feff}\"fps_max\"\t\"444\"\r\n  \"fps_max_ui$2\" \"180\" // меню\r\n\"fps_max_tools\" \"999\"";

    fn setup() -> Temp {
        let t = Temp::new();
        fs::write(t.0.join(VIDEO), VIDEO_DATA).unwrap();
        fs::write(t.0.join(MACHINE), MACHINE_DATA).unwrap();
        t
    }

    #[test]
    fn discovers_numeric_accounts_once() {
        let t = Temp::new();
        let expected = t.0.join("userdata/5678/730/local/cfg");
        for id in ["5678", "guest", "12ab"] {
            let cfg = t.0.join("userdata").join(id).join("730/local/cfg");
            fs::create_dir_all(&cfg).unwrap();
            fs::write(cfg.join(VIDEO), VIDEO_DATA).unwrap();
        }
        assert_eq!(discover(&[t.0.clone(), t.0.clone()]), vec![expected]);
    }

    #[test]
    fn menu_only_preserves_every_other_byte() {
        let t = setup();
        let f = &t.0;
        assert_eq!(current_menu(f), Some(180));
        let base = f.join("backup");
        let p = menu_plan(f, 60).unwrap();
        assert_eq!(p.changes.len(), 1);
        assert_eq!(p.changes[0].file, MACHINE);
        assert_eq!(
            p.changes[0].after,
            MACHINE_DATA.replace("180", "60").as_bytes()
        );
        assert_eq!(read(&f.join(MACHINE)).unwrap(), MACHINE_DATA.as_bytes());
        write_changes(&p, &base, || Ok(())).unwrap();
        assert!(!menu_plan(f, 60).unwrap().changed);
        assert_eq!(read(&f.join(VIDEO)).unwrap(), VIDEO_DATA.as_bytes());
        assert!(menu_plan(f, 61).is_err());
        fs::write(f.join(MACHINE), MACHINE_DATA.replace("$2", "")).unwrap();
        assert!(menu_plan(f, 90).unwrap().changed);
        fs::write(
            f.join(MACHINE),
            format!("{MACHINE_DATA}\n\"fps_max_ui\" \"80\""),
        )
        .unwrap();
        assert!(menu_plan(f, 90).is_err());
    }

    #[test]
    fn presets_keep_resolution_unless_selected() {
        let t = setup();
        let f = &t.0;
        assert!(plan(f, 0, true, None).is_err());
        assert!(plan(f, 2, false, None).is_err());
        for (i, reflex, ui) in [(0, "2", "120"), (1, "0", "200")] {
            let p = plan(f, i, false, None).unwrap();
            assert_eq!(
                p.changes[0].after,
                VIDEO_DATA
                    .replace("\"1\"", &format!("\"{reflex}\""))
                    .as_bytes()
            );
            assert_eq!(
                p.changes[1].after,
                MACHINE_DATA
                    .replace("444", "0")
                    .replace("180", ui)
                    .replace("999", "120")
                    .as_bytes()
            );
        }
        let all=format!("{VIDEO_DATA}\"setting.defaultresheight\" \"1080\"\n\"setting.fullscreen\" \"1\"\n\"setting.nowindowborder\" \"0\"\n\"setting.aspectratiomode\" \"1\"");
        fs::write(f.join(VIDEO), all).unwrap();
        let p = plan(f, 0, true, Some(90)).unwrap();
        assert!(String::from_utf8_lossy(&p.changes[0].after).contains("\"1280\""));
        assert!(String::from_utf8_lossy(&p.changes[1].after).contains("\"90\""));
    }

    #[test]
    fn rollback_and_undo_preserve_external_edits() {
        let t = setup();
        let f = &t.0;
        let base = f.join("backup");
        let p = plan(f, 0, false, None).unwrap();
        assert!(write_changes(&p, &base, || Err("Игра запущена".into())).is_err());
        assert!(!base.exists());
        fs::write(f.join(MACHINE), b"external edit").unwrap();
        assert!(write_changes(&p, &base, || Ok(())).is_err());
        assert_eq!(read(&f.join(VIDEO)).unwrap(), VIDEO_DATA.as_bytes());
        assert_eq!(read(&f.join(MACHINE)).unwrap(), b"external edit");
        assert!(undo_plan(f, &base).is_err());
        fs::write(f.join(MACHINE), MACHINE_DATA).unwrap();
        write_changes(&p, &base, || Ok(())).unwrap();
        let undo = undo_plan(f, &base).unwrap();
        write_changes(&undo, &base, || Ok(())).unwrap();
        assert_eq!(read(&f.join(VIDEO)).unwrap(), VIDEO_DATA.as_bytes());
        assert_eq!(read(&f.join(MACHINE)).unwrap(), MACHINE_DATA.as_bytes());
        let latest = fs::read_dir(backup_folder(f, &base))
            .unwrap()
            .map(|d| d.unwrap().path())
            .max()
            .unwrap();
        fs::write(latest.join(VIDEO), b"invalid").unwrap();
        assert!(undo_plan(f, &base).is_err());
        fs::write(latest.join("files.json"), r#"["../other.cfg"]"#).unwrap();
        assert!(undo_plan(f, &base).is_err());
        fs::write(latest.join("files.json"), r#"["cs2_machine_convars.vcfg"]"#).unwrap();
        assert!(undo_plan(f, &base).unwrap().changed);
    }

    #[test]
    fn autoexec_append_once_and_protect_edits() {
        let t = Temp::new();
        let path = t.0.join("autoexec.cfg");
        let base = t.0.join("backup");
        let old = b"//\xff\nbind f +lookatweapon";
        fs::write(&path, old).unwrap();
        assert!(update_autoexec(&path, &base, || Err("Игра запущена".into())).is_err());
        assert_eq!(read(&path).unwrap(), old);
        update_autoexec(&path, &base, || Ok(())).unwrap();
        let applied = read(&path).unwrap();
        assert!(applied.starts_with(old));
        update_autoexec(&path, &base, || Ok(())).unwrap();
        assert_eq!(read(&path).unwrap(), applied);
        let backups = fs::read_dir(base.join("autoexec"))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(backups.len(), 1);
        assert_eq!(read(&backups[0].path()).unwrap(), old);
        let modified = String::from_utf8_lossy(&applied).replace("fps_max 0", "fps_max 444");
        fs::write(&path, &modified).unwrap();
        assert!(update_autoexec(&path, &base, || Ok(())).is_err());
        assert_eq!(read(&path).unwrap(), modified.as_bytes());
    }
}
