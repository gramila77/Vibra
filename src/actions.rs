//! Диалоги подтверждения и ручное применение профилей.
use crate::{
    cs, display, drs,
    settings::{self, location, Res},
    view::{Action, Action::*, Ui},
};
use std::{
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::Com::CoTaskMemFree,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn message(h: HWND, s: &str, flags: u32) -> bool {
    unsafe { MessageBoxW(h, wide(s).as_ptr(), w!("Vibra"), flags) == IDYES }
}
fn confirm(h: HWND, s: &str) -> bool {
    message(h, s, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2)
}
pub fn popup(h: HWND, labels: &[String]) -> usize {
    unsafe {
        let menu = CreatePopupMenu();
        for (i, s) in labels.iter().enumerate() {
            AppendMenuW(menu, MF_STRING, i + 1, wide(&s.replace('&', "&&")).as_ptr());
        }
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            h,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        id as usize
    }
}
fn browse(h: HWND) -> Option<PathBuf> {
    unsafe {
        let b = BROWSEINFOW {
            hwndOwner: h,
            lpszTitle: w!("Выберите папку 730\\local\\cfg с файлом cs2_video.txt"),
            ulFlags: 0x51,
            ..Default::default()
        };
        let id = SHBrowseForFolderW(&b);
        if id.is_null() {
            return None;
        }
        let mut name = [0u16; 260];
        let ok = SHGetPathFromIDListW(id, name.as_mut_ptr());
        CoTaskMemFree(id.cast());
        (ok != 0).then(|| {
            PathBuf::from(String::from_utf16_lossy(
                &name[..name.iter().position(|&n| n == 0).unwrap_or(260)],
            ))
        })
    }
}
fn account_name(folder: &Path) -> String {
    let name = folder
        .ancestors()
        .nth(3)
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if !name.is_empty() && name.bytes().all(|n| n.is_ascii_digit()) {
        format!("Steam  ·  {name}")
    } else {
        "Папка CS2".into()
    }
}
fn profile_note(plan: &drs::Plan) -> String {
    let mut changes = plan
        .rows
        .iter()
        .filter(|r| r.changed)
        .map(|r| format!("{}   {} → {}", r.name, r.current, r.target))
        .collect::<Vec<_>>();
    let n = changes.len();
    if n > 8 {
        changes.truncate(8);
        changes.push(format!("… и ещё {}", n - 8));
    }
    format!(
        "Глобальный профиль NVIDIA затронет все игры.\nИзменений — {n}. Пропущено — {}.\n{}",
        plan.skipped.len(),
        changes.join("\n")
    )
}
pub fn error(s: &str) {
    message(null_mut(), s, MB_ICONERROR);
}
impl Ui {
    fn account(&mut self, h: HWND, ask: bool) -> Res<Option<PathBuf>> {
        let mut folder = location(&self.e.cfg.cfg_folder);
        let options = cs::accounts(&location(&self.e.cfg.steam));
        if ask {
            let mut labels = options
                .iter()
                .map(|p| format!("{}   —   {}", account_name(p), p.display()))
                .collect::<Vec<_>>();
            labels.push("Выбрать папку вручную…".into());
            let i = popup(h, &labels);
            if i == 0 {
                return Ok(None);
            }
            folder = if i <= options.len() {
                options[i - 1].clone()
            } else if let Some(p) = browse(h) {
                p
            } else {
                return Ok(None);
            };
            if !folder.join("cs2_video.txt").is_file() {
                return Err("В этой папке нет cs2_video.txt.".into());
            }
            self.e
                .edit(|c| c.cfg_folder = folder.to_string_lossy().to_string())?;
        } else if self.e.cfg.cfg_folder.is_empty() && options.len() == 1 {
            folder = options[0].clone();
        }
        if !folder.join("cs2_video.txt").is_file() {
            self.current_fps = None;
            self.account = if options.len() > 1 {
                "Выбрать аккаунт".into()
            } else {
                "Выбрать папку CS2".into()
            };
            return Ok(None);
        }
        self.account = account_name(&folder);
        self.current_fps = cs::current_menu(&folder);
        Ok(Some(folder))
    }
    fn refresh(&mut self) {
        self.plan(drs::inspect(self.e.cfg.performance));
    }
    fn say(&mut self, note: &str) {
        self.e.cfg.log(note);
        self.notice = Some((note.into(), Instant::now()));
    }
    pub fn activate(&mut self, h: HWND, a: Action) -> Res<()> {
        let base = location(&self.e.cfg.backups);
        if a != Preview && self.e.until.is_some() {
            self.e.restore_preview()?;
        }
        match a {
            Tab(i) => {
                self.tab = i;
                self.focus = None;
                if i == 1 {
                    self.refresh();
                }
                if i == 2 {
                    self.account(h, false)?;
                }
            }
            Slide(_) => {
                self.e.cfg.save()?;
                self.say("Значения сохранены");
            }
            Auto => self.e.automate()?,
            Desk | Game => {
                self.e.mode(a == Game)?;
                self.say(if a == Game {
                    "Цвет CS2 применён"
                } else {
                    "Цвет рабочего стола восстановлен"
                });
            }
            Preview => self.e.preview()?,
            Bind => {
                if let Err(e) = self.e.scan(false) {
                    if !e.contains("Подтвердите") {
                        return Err(e);
                    }
                    if !confirm(h,"Перепривязать Vibra к текущему основному экрану Windows?\n\nСтарая привязка будет удалена. Если на прежнем экране остался игровой цвет, его нужно вернуть вручную."){return Ok(());}
                    self.e.scan(true)?;
                }
                self.e.tick(true, true)?;
                self.e.error.clear();
                let s = self.e.screen.as_ref().ok_or("Нет связи с экраном")?;
                message(h,&format!("{}\n{}  ·  выход NVIDIA {}\n\nЦвет можно менять только на этом экране.\nОстальные экраны заблокированы.",s.name,s.device,s.port),MB_ICONINFORMATION);
            }
            Startup => {
                settings::startup(!self.start).map_err(|e| e.to_string())?;
                self.start = settings::autostart();
            }
            Filter => {
                self.filter = !self.filter;
                self.page = 0;
            }
            Next => self.page = (self.page + 1) % self.pages(),
            Prev => self.page = (self.page + self.pages() - 1) % self.pages(),
            Perf(p) => {
                self.e.edit(|c| c.performance = p)?;
                self.refresh();
            }
            Refresh => self.refresh(),
            Details => {
                let plan = drs::inspect(self.e.cfg.performance)?;
                let intro = "Режим «Производительность» меняет фильтрацию текстур, сглаживание и анизотропную фильтрацию через DRS. Положение ползунка в панели NVIDIA не проверяется.";
                let visible = plan.rows.iter().filter(|r| !self.filter || r.changed)
                    .skip(self.page * crate::view::PAGE).take(crate::view::PAGE)
                    .map(|r| format!("{}   {} → {}", r.name, r.current, r.target))
                    .collect::<Vec<_>>().join("\n");
                let skipped = if plan.skipped.is_empty() {String::new()} else {
                    format!("\n\nПропущенные параметры\n{}", plan.skipped.join(", "))
                };
                message(
                    h,
                    &format!("{intro}\n\nСтраница {}\n{visible}{skipped}", self.page + 1),
                    MB_ICONINFORMATION,
                );
            }
            Apply3d | Undo3d => {
                let plan = if a == Apply3d {
                    drs::inspect(self.e.cfg.performance)?
                } else {
                    drs::restore_plan(&base)?
                };
                if !plan.rows.iter().any(|r| r.changed) {
                    self.say("Нет отличий для записи");
                    return Ok(());
                }
                if confirm(
                    h,
                    &format!(
                        "{}\n\nСохранить резервную копию и применить?",
                        profile_note(&plan)
                    ),
                ) {
                    drs::apply(&plan, &base)?;
                    self.refresh();
                    self.say("Параметры NVIDIA проверены");
                }
            }
            Account => {
                self.account(h, true)?;
            }
            Preset(i) => self.e.edit(|c| c.preset = i)?,
            Resolution => self.resolution = !self.resolution,
            Global => self.global = !self.global,
            Fps(n) => self.e.edit(|c| c.menu_fps = n)?,
            ApplyCs | UndoCs | Menu | Exec => {
                if display::playing()? {
                    return Err("Сначала закройте CS2.".into());
                }
                if a == Exec {
                    let path = location(&self.e.cfg.autoexec);
                    if confirm(h,&format!("Добавить fps_max 0 и con_enable 1?\n{}\n\nПри наличии файла будет создана резервная копия.",path.display())){
                        let info=cs::autoexec(&path,&base)?;self.e.cfg.log(&info);message(h,&info,MB_ICONINFORMATION);
                    }
                    return Ok(());
                }
                let folder = if let Some(p) = self.account(h, false)? {
                    p
                } else if let Some(p) = self.account(h, true)? {
                    p
                } else {
                    return Ok(());
                };
                let c = &self.e.cfg;
                let plan = match a {
                    Menu => cs::menu_plan(&folder, c.menu_fps)?,
                    UndoCs => cs::undo_plan(&folder, &base)?,
                    _ => cs::plan(&folder, c.preset, self.resolution, Some(c.menu_fps))?,
                };
                let global = if self.global && a == ApplyCs {
                    Some(drs::inspect(c.performance)?)
                } else {
                    None
                };
                let mut summary = format!("{}\n\n{}", folder.display(), plan.summary);
                if let Some(p) = &global {
                    summary.push_str(&format!("\n\n{}", profile_note(p)));
                }
                if !plan.changed
                    && !global
                        .as_ref()
                        .is_some_and(|p| p.rows.iter().any(|r| r.changed))
                {
                    message(h, &summary, MB_ICONINFORMATION);
                    return Ok(());
                }
                if !confirm(
                    h,
                    &format!("{summary}\n\nСохранить копию и применить изменения?"),
                ) {
                    return Ok(());
                }
                if display::playing()? {
                    return Err("CS2 уже открыта. Изменения отменены.".into());
                }
                if let Some(p) = &global {
                    drs::apply(p, &base)?;
                }
                if let Err(reason) = cs::commit(&plan, &base) {
                    if let Some(p) = global {
                        drs::apply(&p.reversed(), &base)
                            .map_err(|e| format!("{reason}\nОшибка отката NVIDIA. {e}"))?;
                    }
                    return Err(reason);
                }
                self.current_fps = cs::current_menu(&folder);
                self.say(if a == Menu {
                    "Лимит FPS в меню применён"
                } else {
                    "Изменения CS2 сохранены"
                });
            }
            Hide => {}
        }
        Ok(())
    }
}
