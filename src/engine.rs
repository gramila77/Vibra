//! Автомат переключения. Быстрый таймер нужен только для короткой пробы.
use crate::{
    display::{self, Nvidia, Screen},
    settings::{Config, Res},
};
use std::time::{Duration, Instant};
// Один интерфейс для драйвера и проверки сценариев без доступа к оборудованию.
pub trait Output: Sized {
    fn open() -> Res<Self>;
    fn list(&self) -> Res<Vec<Screen>>;
    fn read_level(&self, screen: &Screen) -> Res<u8>;
    fn write_level(&self, screen: &Screen, percent: u8) -> Res<()>;
}
impl Output for Nvidia {
    fn open() -> Res<Self> {
        Self::new()
    }
    fn list(&self) -> Res<Vec<Screen>> {
        self.screens()
    }
    fn read_level(&self, s: &Screen) -> Res<u8> {
        self.read(s)
    }
    fn write_level(&self, s: &Screen, level: u8) -> Res<()> {
        self.set(s, level)
    }
}
pub struct Engine<D: Output = Nvidia> {
    pub cfg: Config,
    driver: Option<D>,
    pub screen: Option<Screen>,
    pub others: Vec<String>,
    pub value: Option<u8>,
    pub playing: Option<bool>,
    pub pubg: bool,
    pub error: String,
    pub until: Option<Instant>,
    last_scan: Option<Instant>,
    applied: Option<bool>,
}
fn primary(screens: &[Screen], cfg: &Config, replace: bool) -> Res<Screen> {
    let mut list = screens.iter().filter(|s| s.primary);
    let s = list
        .next()
        .ok_or("Основной дисплей Windows недоступен через NVIDIA.")?;
    if list.next().is_some() || s.port == 0 || s.key.is_empty() {
        return Err("Не удалось однозначно определить основной экран.".into());
    }
    if !replace
        && ((!cfg.monitor_id.is_empty() && !cfg.monitor_id.eq_ignore_ascii_case(&s.key))
            || (cfg.port != 0 && cfg.port != s.port))
    {
        return Err("Основной экран изменился. Подтвердите новый выход.".into());
    }
    Ok(s.clone())
}
impl<D: Output> Engine<D> {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            driver: None,
            screen: None,
            others: vec![],
            value: None,
            playing: None,
            pubg: false,
            error: String::new(),
            until: None,
            last_scan: None,
            applied: None,
        }
    }
    pub fn edit(&mut self, change: impl FnOnce(&mut Config)) -> Res<()> {
        let mut next = self.cfg.clone();
        change(&mut next);
        next.save()?;
        self.cfg = next;
        Ok(())
    }
    fn nv(&self) -> Res<&D> {
        self.driver
            .as_ref()
            .ok_or_else(|| "Драйвер NVIDIA недоступен.".to_owned())
    }
    pub fn scan(&mut self, replace: bool) -> Res<()> {
        self.last_scan = Some(Instant::now());
        self.screen = None;
        self.value = None;
        self.others.clear();
        if self.driver.is_none() {
            self.driver = Some(D::open()?);
        }
        let screens = self.nv()?.list()?;
        self.others = screens
            .iter()
            .filter(|s| !s.primary)
            .map(|s| s.name.clone())
            .collect();
        let s = primary(&screens, &self.cfg, replace)?;
        let value = self.nv()?.read_level(&s)?;
        if self.cfg.monitor_id != s.key || self.cfg.port != s.port {
            self.edit(|c| {
                c.monitor_id = s.key.clone();
                c.port = s.port;
                if replace {
                    c.return_pending = false;
                    c.preview_return = None;
                }
            })?;
            self.applied = None;
            self.cfg.log("Сохранена привязка основного монитора");
        }
        self.screen = Some(s);
        self.value = Some(value);
        Ok(())
    }
    fn output(&mut self, percent: u8) -> Res<()> {
        let s = self.screen.as_ref().ok_or("Проверьте основной экран.")?;
        self.nv()?.write_level(s, percent)?;
        self.value = Some(percent);
        self.cfg.log(&format!("Digital Vibrance {percent}%"));
        Ok(())
    }
    pub fn mode(&mut self, game: bool) -> Res<()> {
        if self.screen.is_none() || self.driver.is_none() {
            self.scan(false)?;
        }
        self.restore_preview()?;
        // Сначала фиксируем необходимость возврата на случай аварии или перезагрузки.
        if game && !self.cfg.return_pending {
            self.edit(|c| c.return_pending = true)?;
        }
        let pct = if game { self.cfg.cs2 } else { self.cfg.desktop };
        self.output(pct)?;
        if !game && self.cfg.return_pending {
            self.edit(|c| c.return_pending = false)?;
        }
        self.applied = self.playing;
        Ok(())
    }
    pub fn preview(&mut self) -> Res<()> {
        if self.cfg.preview_return.is_some() {
            return self.restore_preview();
        }
        self.scan(false)?;
        let last = self.value;
        self.edit(|c| c.preview_return = last)?;
        self.until = Some(Instant::now() + Duration::from_secs(5));
        self.output(self.cfg.cs2)
    }
    pub fn restore_preview(&mut self) -> Res<()> {
        self.until = None;
        if let Some(value) = self.cfg.preview_return {
            self.output(value)?;
            self.edit(|c| c.preview_return = None)?;
        }
        Ok(())
    }
    pub fn tick(&mut self, visible: bool, force: bool) -> Res<()> {
        let (cs,pubg) = display::games()?;
        self.pubg=pubg;
        self.advance(cs, visible, force)
    }
    fn advance(&mut self, game: bool, visible: bool, force: bool) -> Res<()> {
        let transition = self.playing != Some(game);
        self.playing = Some(game);
        if transition {
            self.cfg.log(if game {
                "CS2 запущена"
            } else {
                "CS2 закрыта"
            });
        }
        let refresh = if self.screen.is_none() {
            10
        } else if visible {
            12
        } else {
            // Скрытое окно получает WM_DISPLAYCHANGE. Драйвер понадобится только
            // при смене подключения, переходе игры или ручном действии.
            u64::MAX
        };
        if force
            || transition
            || self
                .last_scan
                .is_none_or(|t| t.elapsed().as_secs() >= refresh)
        {
            let missing = self.screen.is_none();
            if let Err(e) = self.scan(false) {
                self.driver = None;
                self.applied = None;
                return Err(e);
            }
            if missing {
                self.applied = None;
            }
        }
        if self.screen.is_none() {
            return Err(if self.error.is_empty() {
                "Нет связи с основным экраном.".into()
            } else {
                self.error.clone()
            });
        }
        if self.until.is_some_and(|t| Instant::now() < t) && !transition {
            return Ok(());
        }
        self.restore_preview()?;
        if self.applied != Some(game) {
            if self.cfg.auto {
                self.mode(game)?;
            } else if self.cfg.return_pending && (!game || self.applied.is_none()) {
                self.mode(false)?;
            }
            self.applied = Some(game);
        }
        Ok(())
    }
    pub fn poll(&mut self, visible: bool, force: bool) {
        let e = self.tick(visible, force).err().unwrap_or_default();
        if !e.is_empty() && self.error != e {
            self.cfg.log(&e);
        }
        self.error = e;
        if !visible {
            self.release_driver();
        }
    }
    pub fn release_driver(&mut self) {
        if self.cfg.preview_return.is_none() {
            self.driver = None;
        }
    }
    pub fn automate(&mut self) -> Res<()> {
        self.edit(|c| c.auto = !c.auto)?;
        self.applied = None;
        self.tick(true, true)
    }
    pub fn close(&mut self) -> Res<()> {
        self.restore_preview()?;
        if self.cfg.return_pending {
            self.mode(false)?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::root;
    use std::cell::{Cell, RefCell};
    struct Mock {
        level: Cell<u8>,
        writes: RefCell<Vec<u8>>,
        fail: Cell<bool>,
        swapped: Cell<bool>,
    }
    impl Output for Mock {
        fn open() -> Res<Self> {
            Ok(Self {
                level: Cell::new(47),
                writes: RefCell::new(Vec::new()),
                fail: Cell::new(false),
                swapped: Cell::new(false),
            })
        }
        fn list(&self) -> Res<Vec<Screen>> {
            let mut list = vec![screen(false), screen(true)];
            if self.swapped.get() {
                list[0].primary = true;
                list[1].primary = false;
            }
            Ok(list)
        }
        fn read_level(&self, s: &Screen) -> Res<u8> {
            assert_eq!(s.key, "FIRST");
            Ok(self.level.get())
        }
        fn write_level(&self, s: &Screen, pct: u8) -> Res<()> {
            assert_eq!(s.key, "FIRST");
            assert!(s.primary);
            if self.fail.get() {
                return Err("Потеря связи".into());
            }
            self.writes.borrow_mut().push(pct);
            self.level.set(pct);
            Ok(())
        }
    }
    struct Sandbox;
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let p = root();
            assert!(p.starts_with(std::env::temp_dir()));
            let _ = std::fs::remove_dir_all(p);
        }
    }
    #[test]
    fn switch_only_on_transitions() {
        let _dir = Sandbox;
        let mut e = Engine::<Mock>::new(Config::default());
        for game in [false, false, true, true, true, false, false] {
            e.advance(game, false, false).unwrap();
            assert_eq!(Config::load().unwrap().return_pending, game);
        }
        assert_eq!(*e.nv().unwrap().writes.borrow(), [60, 100, 60]);
    }
    #[test]
    fn preview_recovers_exact_value_and_survives_restart() {
        let _dir = Sandbox;
        let mut e = Engine::<Mock>::new(Config {
            auto: false,
            ..Config::default()
        });
        e.advance(false, true, false).unwrap();
        assert!(e.nv().unwrap().writes.borrow().is_empty());
        e.preview().unwrap();
        assert_eq!(e.value, Some(100));
        e.until = Some(Instant::now() - Duration::from_secs(1));
        e.advance(false, true, false).unwrap();
        assert_eq!(e.value, Some(47));
        e.preview().unwrap();
        let mut restart = Engine::<Mock>::new(Config::load().unwrap());
        restart.advance(false, false, false).unwrap();
        assert_eq!(*restart.nv().unwrap().writes.borrow(), [47]);
        assert_eq!(Config::load().unwrap().preview_return, None);
    }
    #[test]
    fn changing_primary_stops_writes_and_close_restores_after_failure() {
        let _dir = Sandbox;
        let mut e = Engine::<Mock>::new(Config::default());
        e.advance(true, false, false).unwrap();
        e.nv().unwrap().swapped.set(true);
        assert!(e.advance(false, false, true).is_err());
        assert!(e.screen.is_none());
        assert!(Config::load().unwrap().return_pending);
        e.scan(false).unwrap();
        e.nv().unwrap().fail.set(true);
        assert!(e.close().is_err());
        assert!(Config::load().unwrap().return_pending);
        e.nv().unwrap().fail.set(false);
        e.close().unwrap();
        assert!(!Config::load().unwrap().return_pending);
        assert_eq!(*e.nv().unwrap().writes.borrow(), [60]);
    }
    #[test]
    fn manual_profile_and_exit() {
        let _dir = Sandbox;
        let mut e = Engine::<Mock>::new(Config::default());
        e.advance(false, true, false).unwrap();
        e.mode(true).unwrap();
        e.advance(false, true, false).unwrap();
        assert_eq!(e.value, Some(100));
        e.close().unwrap();
        assert_eq!(e.value, Some(60));
    }
    #[test]
    fn tray_idle_keeps_no_driver_and_restores_at_exit() {
        let _dir = Sandbox;
        let mut e = Engine::<Mock>::new(Config::default());
        e.advance(true, false, false).unwrap();
        e.release_driver();
        e.advance(true, false, false).unwrap();
        assert!(e.driver.is_none());
        e.close().unwrap();
        assert_eq!(*e.nv().unwrap().writes.borrow(), [60]);
        e.preview().unwrap();
        e.release_driver();
        assert!(e.driver.is_some());
        e.restore_preview().unwrap();
    }
    fn screen(is_primary: bool) -> Screen {
        Screen {
            primary: is_primary,
            name: "Test".into(),
            key: if is_primary { "FIRST" } else { "OTHER" }.into(),
            port: 2,
            device: "DISPLAY".into(),
        }
    }
    #[test]
    fn no_fallback() {
        let mut c = Config::default();
        let list = [screen(false), screen(true)];
        assert_eq!(primary(&list, &c, false).unwrap().key, "FIRST");
        c.monitor_id = "OTHER".into();
        assert!(primary(&list, &c, false).is_err());
        assert!(primary(&list[..1], &c, true).is_err());
        assert_eq!(primary(&list, &c, true).unwrap().key, "FIRST");
    }
    #[test]
    fn reject_ambiguous() {
        assert!(primary(&[screen(true), screen(true)], &Config::default(), true).is_err());
    }
}
