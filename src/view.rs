//! Отрисовка всех вкладок. Одни и те же координаты служат для мыши и фокуса клавиатуры.
use crate::{draw::*, drs, engine::Engine, settings::Config};
use std::time::Instant;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Tab(usize),
    Auto,
    Slide(bool),
    Game,
    Preview,
    Desk,
    Bind,
    Startup,
    Hide,
    Filter,
    Perf(bool),
    Refresh,
    Prev,
    Next,
    Apply3d,
    Undo3d,
    Account,
    Preset(usize),
    Resolution,
    Global,
    Fps(u32),
    Menu,
    ApplyCs,
    UndoCs,
    Exec,
    Details,
}
use Action::*;
#[derive(Clone, Copy)]
pub struct Hit {
    pub a: Action,
    pub rect: [i32; 4],
}
pub struct Ui {
    pub e: Engine,
    pub tab: usize,
    pub hover: Option<Action>,
    pub focus: Option<Action>,
    pub hits: Vec<Hit>,
    pub start: bool,
    pub offset: f32,
    pub knob: f32,
    pub filter: bool,
    pub page: usize,
    pub rows: Vec<(String, String, String, bool)>,
    pub drs_note: String,
    pub account: String,
    pub current_fps: Option<u32>,
    pub resolution: bool,
    pub global: bool,
    pub notice: Option<(String, Instant)>,
}
pub const PAGE: usize = 7;
const POS: [i32; 3] = [204, 392, 553];
const WIDTH: [i32; 3] = [154, 130, 68];
impl Ui {
    pub fn new(cfg: Config) -> Self {
        Self {
            knob: cfg.auto as u8 as f32,
            e: Engine::new(cfg),
            tab: 0,
            hover: None,
            focus: None,
            hits: vec![],
            start: false,
            offset: 0.,
            filter: false,
            page: 0,
            rows: vec![],
            drs_note: String::new(),
            account: "Выбрать папку Steam".into(),
            current_fps: None,
            resolution: false,
            global: false,
            notice: None,
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|h| {
                let [a, b, w, t] = h.rect;
                (a..a + w).contains(&x) && (b..b + t).contains(&y)
            })
            .map(|h| h.a)
    }
    fn area(&mut self, c: &Canvas, a: Action, r: [i32; 4]) {
        let [x, y, w, h] = r;
        self.hits.push(Hit { a, rect: r });
        if self.focus == Some(a) {
            c.rect(x - 3, y - 3, w + 6, h + 6, 10, 0, MINT);
        }
    }
    fn button(&mut self, c: &mut Canvas, a: Action, r: [i32; 4], text: &str, active: bool) {
        let [x, y, w, h] = r;
        self.area(c, a, r);
        let hot = self.hover == Some(a);
        let bg = match (active, hot) {
            (true, true) => 0xc5ffa0,
            (true, false) => MINT,
            (false, true) => 0x2a4036,
            _ => 0x192622,
        };
        c.rect(
            x,
            y,
            w,
            h,
            if h > 40 { 12 } else { 9 },
            bg,
            if active {
                0
            } else if hot {
                0x5d8369
            } else {
                0x34483f
            },
        );
        c.text(
            x + 3,
            y + h / 2,
            w - 6,
            text,
            if h > 40 { 16 } else { 14 },
            if active { INK } else { WHITE },
            true,
            1,
        );
    }
    fn check(&mut self, c: &mut Canvas, a: Action, x: i32, y: i32, w: i32, label: &str, on: bool) {
        self.area(c, a, [x, y - 14, w, 28]);
        let hot = self.hover == Some(a);
        c.rect(
            x,
            y - 9,
            18,
            18,
            5,
            if on { MINT } else { BG },
            if hot {
                WHITE
            } else if on {
                0
            } else {
                0x6a8077
            },
        );
        if on {
            c.line(&[(x + 4, y), (x + 8, y + 4), (x + 14, y - 4)], 2., INK);
        }
        c.text(
            x + 26,
            y,
            w - 26,
            label,
            15,
            if hot { MINT } else { WHITE },
            false,
            0,
        );
    }
    pub fn plan(&mut self, plan: Result<drs::Plan, String>) {
        self.page = 0;
        self.rows.clear();
        self.drs_note = match plan {
            Ok(p) => {
                let diff = p.rows.iter().filter(|r| r.changed).count();
                let total = p.rows.len();
                self.rows = p
                    .rows
                    .into_iter()
                    .map(|r| (r.name, r.current, r.target, r.changed))
                    .collect();
                format!(
                    "Доступно {total}     /     Отличий {diff}     /     Пропущено {}",
                    p.skipped.len()
                )
            }
            Err(s) => s,
        };
    }
    pub fn pages(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| !self.filter || r.3)
            .count()
            .div_ceil(PAGE)
            .max(1)
    }
    pub fn frame(&mut self, c: &mut Canvas) {
        self.hits.clear();
        // Фирменный знак и навигация.
        c.line(&[(33, 27), (45, 51), (58, 25)], 6.5, MINT);
        c.line(&[(57, 49), (67, 28)], 5., 0x5baa70);
        c.text(79, 37, 110, "Vibra", 27, WHITE, true, 0);
        c.rect(28, 72, 808, 1, 0, EDGE, 0);
        for (i, s) in ["Насыщенность", "NVIDIA 3D", "CS2"].iter().enumerate() {
            self.area(c, Tab(i), [POS[i], 15, WIDTH[i], 47]);
            c.text(
                POS[i],
                39,
                WIDTH[i],
                s,
                17,
                if self.tab == i {
                    MINT
                } else if self.hover == Some(Tab(i)) {
                    WHITE
                } else {
                    DIM
                },
                true,
                1,
            );
        }
        let nav = |d: [i32; 3]| {
            let i = self.offset.floor() as usize;
            mix_pos(d[i], d[(i + 1).min(2)], self.offset.fract())
        };
        c.rect(nav(POS) + 6, 71, nav(WIDTH) - 12, 3, 1, MINT, 0);
        let live = self.e.playing == Some(true);
        c.dot(669, 40, 4, if live { MINT } else { 0x879b93 });
        c.text(
            680,
            39,
            156,
            match self.e.playing {
                Some(true) => "CS2 запущена",
                Some(false) => "CS2 не запущена",
                None => "Проверка CS2",
            },
            15,
            if live { MINT } else { DIM },
            false,
            0,
        );
        match self.tab {
            0 => self.color(c),
            1 => self.nvidia(c),
            _ => self.game(c),
        }
        c.rect(28, 598, 808, 1, 0, EDGE, 0);
        self.check(c, Startup, 30, 635, 246, "Запускать с Windows", self.start);
        self.button(c, Hide, [669, 616, 167, 38], "Свернуть в трей", false);
        if let Some((note, _)) = &self.notice {
            c.text(279, 635, 378, note, 14, MINT, true, 1);
        } else {
            c.text(
                246,
                635,
                395,
                if self.e.until.is_some() {
                    "Проба цвета · возврат через 5 секунд"
                } else if self.e.cfg.auto {
                    "Проверка запуска CS2 каждые 2 с"
                } else {
                    "Ручное управление цветом"
                },
                14,
                DIM,
                false,
                1,
            );
        }
    }
    fn color(&mut self, c: &mut Canvas) {
        let on = self.e.cfg.auto;
        c.wave(92, 144, on);
        c.text(52, 137, 311, "Авто-режим CS2", 29, WHITE, true, 0);
        self.area(c, Auto, [48, 112, 347, 94]);
        let x = 317;
        c.rect(
            x,
            122,
            57,
            32,
            16,
            mix(0x536960, MINT, self.knob),
            if self.hover == Some(Auto) { WHITE } else { 0 },
        );
        c.dot(
            x + 16 + (25. * self.knob) as i32,
            138,
            12,
            mix(WHITE, INK, self.knob),
        );
        let message = if self.e.until.is_some() {
            "Проба цвета • идёт отсчёт"
        } else if !self.e.error.is_empty() {
            "Проверьте подключение экрана"
        } else if !on {
            "Выберите профиль вручную"
        } else if self.e.playing == Some(true) && self.e.value == Some(self.e.cfg.cs2) {
            "CS2 активна • профиль применён"
        } else if self.e.value == Some(self.e.cfg.desktop) {
            "Рабочий стол • ждём запуска игры"
        } else {
            "Профиль выбран вручную"
        };
        c.text(53, 184, 376, message, 17, 0xc4e2cb, false, 0);
        for (game, x, title, val) in [
            (true, 28, "В игре", self.e.cfg.cs2),
            (false, 440, "Рабочий стол", self.e.cfg.desktop),
        ] {
            let col = if game { MINT } else { 0x92d9c2 };
            c.rect(x, 254, 396, 146, 16, CARD, EDGE);
            let u = x + 35;
            let v = 294;
            if game {
                c.rect(u - 10, v - 10, 20, 20, 10, 0, col);
                c.dot(u, v, 3, col);
                for (a, b) in [(-1, 0), (1, 0), (0, 1), (0, -1)] {
                    c.line(&[(u + a * 8, v + b * 8), (u + a * 14, v + b * 14)], 2., col);
                }
            } else {
                monitor(c, u, v, col);
            }
            c.text(x + 58, v, 195, title, 19, WHITE, true, 0);
            c.text(x + 244, v - 1, 132, &format!("{val}%"), 31, col, true, 2);
            let y = 344;
            let thumb = x + 26 + 344 * val as i32 / 100;
            c.rect(x + 26, y - 3, 344, 6, 3, 0x35463f, 0);
            c.rect(x + 26, y - 3, thumb - x - 26, 6, 3, col, 0);
            self.area(c, Slide(game), [x + 14, y - 17, 368, 34]);
            if self.hover == Some(Slide(game)) {
                c.dot(thumb, y, 15, mix(col, CARD, 0.68));
            }
            c.dot(thumb, y, 10, col);
            c.dot(thumb, y, 4, INK);
            for (p, s) in [(0, "0"), (50, "50"), (100, "100")] {
                c.text(x + 7 + p * 344 / 100, 373, 38, s, 13, DIM, false, 1);
            }
        }
        self.button(c, Game, [28, 418, 258, 49], "Применить цвет CS2", true);
        let preview = self
            .e
            .until
            .map(|t| {
                format!(
                    "Вернуть цвет  ·  {} с",
                    t.saturating_duration_since(Instant::now()).as_secs() + 1
                )
            })
            .unwrap_or_else(|| "Проба на 5 секунд".into());
        self.button(c, Preview, [300, 418, 264, 49], &preview, false);
        self.button(c, Desk, [578, 418, 258, 49], "Вернуть рабочий стол", false);
        c.rect(28, 485, 808, 94, 15, 0x111c18, EDGE);
        if self.e.error.is_empty() && self.e.screen.is_some() {
            c.dot(56, 515, 5, MINT);
            let name = &self.e.screen.as_ref().unwrap().name;
            let value = self.e.value.unwrap_or(0);
            c.text(
                72,
                514,
                475,
                &format!("{name}    ·    Основной"),
                17,
                WHITE,
                true,
                0,
            );
            c.text(
                542,
                514,
                269,
                &format!("Сейчас   {value}%"),
                18,
                MINT,
                true,
                2,
            );
            let other = if self.e.others.is_empty() {
                "Только основной экран доступен через NVIDIA".to_owned()
            } else {
                format!("{}    ·    Только чтение", self.e.others.join(", "))
            };
            c.rect(51, 545, 11, 11, 2, DIM, 0);
            c.rect(53, 539, 7, 10, 4, 0, DIM);
            c.text(72, 548, 556, &other, 14, DIM, false, 0);
        } else {
            c.text(
                49,
                515,
                595,
                "Переключение приостановлено",
                17,
                0xffcd91,
                true,
                0,
            );
            c.text(49, 547, 610, &self.e.error, 14, DIM, false, 0);
        }
        self.area(c, Bind, [657, 533, 160, 29]);
        c.text(
            657,
            547,
            155,
            "Проверить экран",
            14,
            if self.hover == Some(Bind) {
                WHITE
            } else {
                MINT
            },
            true,
            2,
        );
    }
    fn nvidia(&mut self, c: &mut Canvas) {
        c.wave(92, 98, true);
        c.text(51, 122, 420, "Глобальный профиль", 25, WHITE, true, 0);
        c.text(52, 160, 428, &self.drs_note, 15, 0xc8e6d3, false, 0);
        let perf = self.e.cfg.performance;
        self.button(c, Perf(false), [480, 121, 127, 40], "Профиль 3D", !perf);
        self.button(
            c,
            Perf(true),
            [615, 121, 201, 40],
            "Производительность",
            perf,
        );
        self.check(c, Filter, 31, 219, 203, "Только отличия", self.filter);
        self.button(c, Refresh, [244, 202, 110, 34], "Обновить", false);
        self.button(c, Prev, [660, 202, 41, 34], "‹", false);
        c.text(
            703,
            219,
            90,
            &format!("{} / {}", self.page + 1, self.pages()),
            14,
            DIM,
            true,
            1,
        );
        self.button(c, Next, [795, 202, 41, 34], "›", false);
        c.rect(28, 248, 808, 264, 13, CARD, EDGE);
        for (x, s) in [(48, "ПАРАМЕТР"), (411, "СЕЙЧАС"), (614, "ПРОФИЛЬ")] {
            c.text(x, 266, 190, s, 12, DIM, true, 0);
        }
        for (i, (s, a, b, d)) in self
            .rows
            .iter()
            .filter(|r| r.3 || !self.filter)
            .skip(self.page * PAGE)
            .take(PAGE)
            .enumerate()
        {
            let y = 300 + i as i32 * 32;
            c.rect(44, y - 16, 776, 1, 0, EDGE, 0);
            c.text(48, y, 353, s, 14, WHITE, false, 0);
            c.text(411, y, 188, a, 14, DIM, false, 0);
            c.text(614, y, 209, b, 14, if *d { MINT } else { DIM }, *d, 0);
        }
        if self.rows.is_empty() || !self.rows.iter().any(|r| !self.filter || r.3) {
            c.text(
                54,
                369,
                755,
                if self.rows.is_empty() {
                    &self.drs_note
                } else {
                    "Все доступные параметры совпадают"
                },
                16,
                WHITE,
                false,
                1,
            );
        }
        self.area(c, Details, [28, 525, 241, 50]);
        c.text(
            29,
            550,
            238,
            "Сведения о профиле",
            15,
            if self.hover == Some(Details) {
                WHITE
            } else {
                MINT
            },
            true,
            0,
        );
        self.button(c, Undo3d, [278, 527, 255, 48], "Откатить изменения", false);
        self.button(c, Apply3d, [548, 527, 288, 48], "Применить глобально", true);
    }
    fn game(&mut self, c: &mut Canvas) {
        c.wave(92, 99, true);
        c.text(51, 123, 387, "Настройки CS2", 26, WHITE, true, 0);
        c.text(
            52,
            160,
            403,
            "С резервной копией перед записью",
            16,
            0xc8e6d3,
            false,
            0,
        );
        self.button(
            c,
            Account,
            [536, 119, 276, 44],
            &format!("{}    ▾", self.account),
            false,
        );
        for (i, x, name, note) in [
            (0, 28, "Reflex + Boost", "1280 × 960   /   Гамма 1.48"),
            (1, 440, "Без Reflex", "1440 × 1080   /   Гамма 2.2"),
        ] {
            let active = self.e.cfg.preset == i;
            self.area(c, Preset(i), [x, 208, 396, 101]);
            let hot = self.hover == Some(Preset(i));
            c.rect(
                x,
                208,
                396,
                101,
                15,
                if active { 0x1b3325 } else { CARD },
                if active {
                    MINT
                } else if hot {
                    DIM
                } else {
                    EDGE
                },
            );
            c.text(
                x + 21,
                240,
                290,
                name,
                19,
                if active { MINT } else { WHITE },
                true,
                0,
            );
            c.text(x + 21, 275, 330, note, 15, DIM, false, 0);
            c.rect(x + 348, 232, 19, 19, 10, 0, if active { MINT } else { DIM });
            if active {
                c.dot(x + 358, 242, 5, MINT);
            }
        }
        self.check(
            c,
            Resolution,
            31,
            339,
            382,
            "Менять разрешение и режим экрана",
            self.resolution,
        );
        self.check(
            c,
            Global,
            443,
            339,
            391,
            "Применить также глобальный профиль 3D",
            self.global,
        );
        c.rect(28, 371, 808, 114, 15, CARD, EDGE);
        c.text(48, 404, 316, "Лимит FPS в меню", 20, WHITE, true, 0);
        c.text(
            48,
            446,
            334,
            &match self.current_fps {
                Some(0) => "Сейчас в файле игры без лимита".into(),
                Some(n) => format!("Сейчас в файле игры   ·   {n} FPS"),
                None => "Отдельно от лимита в матче".into(),
            },
            15,
            DIM,
            false,
            0,
        );
        for (i, n) in [60, 90, 120, 200].into_iter().enumerate() {
            self.button(
                c,
                Fps(n),
                [394 + 66 * i as i32, 406, 59, 40],
                &n.to_string(),
                self.e.cfg.menu_fps == n,
            );
        }
        self.button(c, Menu, [666, 406, 149, 40], "Только меню", false);
        self.button(c, Exec, [28, 521, 231, 51], "Записать autoexec", false);
        self.button(c, UndoCs, [273, 521, 240, 51], "Откатить CS2", false);
        self.button(
            c,
            ApplyCs,
            [527, 521, 309, 51],
            "Применить профиль CS2",
            true,
        );
    }
}
fn mix_pos(a: i32, b: i32, v: f32) -> i32 {
    (a as f32 + (b - a) as f32 * v).round() as i32
}
fn monitor(c: &Canvas, x: i32, y: i32, col: u32) {
    c.rect(x - 13, y - 10, 26, 17, 3, 0, col);
    c.line(&[(x, y + 7), (x, y + 12)], 1.8, col);
    c.line(&[(x - 7, y + 12), (x + 7, y + 12)], 1.8, col);
}
