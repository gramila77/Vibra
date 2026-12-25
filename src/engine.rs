//! Автомат переключения. Быстрый таймер нужен только для короткой пробы.
use crate::{
    display::{self, Nvidia, Screen},
    settings::{Config, Res},
};
use std::time::{Duration, Instant};
pub struct Engine {
    pub cfg: Config,
    driver: Option<Nvidia>,
    pub screen: Option<Screen>,
    pub others: Vec<String>,
    pub value: Option<u8>,
    pub playing: Option<bool>,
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
impl Engine {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            driver: None,
            screen: None,
            others: vec![],
            value: None,
            playing: None,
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
    fn nv(&self) -> Res<&Nvidia> {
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
            self.driver = Some(Nvidia::new()?);
        }
        let screens = self.nv()?.screens()?;
        self.others = screens
            .iter()
            .filter(|s| !s.primary)
            .map(|s| s.name.clone())
            .collect();
        let s = primary(&screens, &self.cfg, replace)?;
        let value = self.nv()?.read(&s)?;
        if self.cfg.monitor_id != s.key || self.cfg.port != s.port {
            self.edit(|c| {
                c.monitor_id = s.key.clone();
                c.port = s.port;
                if replace {
                    c.return_pending = false;
                    c.preview_return = None;
                }
            })?;
            self.cfg.log("Сохранена привязка основного монитора");
        }
        self.screen = Some(s);
        self.value = Some(value);
        Ok(())
    }
    fn output(&mut self, percent: u8) -> Res<()> {
        let s = self.screen.as_ref().ok_or("Проверьте основной экран.")?;
        self.nv()?.set(s, percent)?;
        self.value = Some(percent);
        self.cfg.log(&format!("Digital Vibrance {percent}%"));
        Ok(())
    }
    pub fn mode(&mut self, game: bool) -> Res<()> {
        if self.until.is_some() {
            self.restore_preview()?;
        }
        if self.screen.is_none() {
            self.scan(false)?;
        }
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
        let game = display::playing()?;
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
            90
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
            return Err(self.error.clone());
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
