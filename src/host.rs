//! Один поток Win32. В трее нет кадровой петли, буфера окна и таймера анимации.
use crate::{
    actions::{message, popup},
    game_mode as gm,
    draw::{Canvas, H, W},
    settings::{self, Config, Res},
    view::{Action, Action::*, Ui},
};
use std::{
    cell::RefCell,
    mem::size_of,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};
const TRAY: u32 = WM_APP + 10;
const SHOW: u32 = WM_APP + 11;
const CLASS: *const u16 = w!("VibraMain2");
const POLL: usize = 1;
const TWEEN: usize = 2;
const PREVIEW: usize = 3;
struct App {
    ui: Ui,
    h: HWND,
    icon: HICON,
    tray: bool,
    restart: u32,
    pressed: Option<Action>,
    anim: (Instant, f32, f32),
    visible: bool,
    gaming: gm::Session,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
impl App {
    fn redraw(&self) {
        if self.visible {
            unsafe {
                InvalidateRect(self.h, null(), 0);
            }
        }
    }
    fn tray(&mut self, op: u32) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.h,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        let e = &self.ui.e;
        let s = if !e.error.is_empty() {
            "Проверьте монитор".into()
        } else {
            format!(
                "{}  ·  {}%",
                if e.playing == Some(true) {
                    "CS2"
                } else {
                    "Рабочий стол"
                },
                e.value.unwrap_or(0)
            )
        };
        for (c, dst) in format!("Vibra  ·  {s}")
            .encode_utf16()
            .zip(data.szTip.iter_mut().take(126))
        {
            *dst = c;
        }
        let ok = unsafe { Shell_NotifyIconW(op, &data) } != 0;
        if op == NIM_ADD {
            self.tray = ok;
        }
    }
    fn show(&mut self) {
        self.visible = true;
        self.ui.e.poll(true, true);
        if self.ui.tab == 1 {
            self.ui.plan(crate::drs::inspect(self.ui.e.cfg.performance));
        }
        unsafe {
            ShowWindow(self.h, SW_RESTORE);
            SetForegroundWindow(self.h);
        }
        self.redraw();
    }
    fn hide(&mut self) {
        if !self.tray {
            self.tray(NIM_ADD);
        }
        if !self.tray {
            message(
                self.h,
                "Трей Windows недоступен. Для выхода закройте окно.",
                MB_ICONINFORMATION,
            );
            return;
        }
        self.visible = false;
        self.ui.e.release_driver();
        self.ui.rows = Vec::new();
        self.ui.hits = Vec::new();
        self.ui.hover = None;
        self.ui.focus = None;
        self.ui.offset = self.ui.tab as f32;
        self.ui.knob = self.ui.e.cfg.auto as u8 as f32;
        unsafe {
            KillTimer(self.h, TWEEN);
            ShowWindow(self.h, SW_HIDE);
        }
    }
    fn exit(&mut self, force: bool) {
        if let Err(e) = self.ui.e.close() {
            self.ui.e.cfg.log(&e);
            if !force
                && message(
                    self.h,
                    &format!(
                        "Не удалось вернуть цвет. {e}\n\nВыйти и повторить при следующем запуске?"
                    ),
                    MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
                ) == false
            {
                return;
            }
        }
        self.gaming.release();
        self.tray(NIM_DELETE);
        unsafe {
            PostQuitMessage(0);
        }
    }
    fn poll(&mut self, force: bool) {
        let e = &mut self.ui.e;
        let old = (e.value, e.playing, e.error.is_empty(), e.until.is_some());
        e.poll(self.visible, force);
        let fresh = (e.value, e.playing, e.error.is_empty(), e.until.is_some());
        let mut flags=e.cfg.game_flags;
        if !self.tray{flags &= !gm::APPS;}
        if let Some(cs)=e.playing{
            self.gaming.update((cs && flags & gm::CS!=0)||(e.pubg && flags & gm::BATTLEGROUNDS!=0),flags);
        }
        let expire = self
            .ui
            .notice
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs() >= 4);
        if expire {
            self.ui.notice = None;
        }
        if old != fresh || force {
            self.tray(NIM_MODIFY);
        }
        if old != fresh || force || expire {
            self.redraw();
        }
    }
    fn slide(&mut self, game: bool, x: i32) {
        let pct = ((x - if game { 54 } else { 466 }) * 100 + 172) / 344;
        let c = &mut self.ui.e.cfg;
        let n = if game { &mut c.cs2 } else { &mut c.desktop };
        let pct = pct.clamp(0, 100) as u8;
        if *n != pct {
            *n = pct;
            self.redraw();
        }
    }
    fn act(&mut self, a: Action) {
        if a == Hide {
            self.hide();
            return;
        }
        if let Err(err) = self.ui.activate(self.h, a) {
            self.ui.e.cfg.log(&err);
            if self.ui.e.until.is_some() {
                let _ = self.ui.e.restore_preview();
            }
            message(self.h, &err, MB_ICONWARNING);
        }
        self.tray(NIM_MODIFY);
        unsafe {
            if self.ui.e.until.is_some() {
                SetTimer(self.h, PREVIEW, 1000, None);
            } else {
                KillTimer(self.h, PREVIEW);
            }
            if self.visible && matches!(a, Tab(_) | Auto) {
                // Учитываем системное отключение эффектов, в том числе в сеансе RDP.
                let mut enabled = 1i32;
                SystemParametersInfoW(
                    SPI_GETCLIENTAREAANIMATION,
                    0,
                    (&mut enabled as *mut i32).cast(),
                    0,
                );
                if enabled != 0 {
                    self.anim = (Instant::now(), self.ui.offset, self.ui.knob);
                    SetTimer(self.h, TWEEN, 16, None);
                } else {
                    KillTimer(self.h, TWEEN);
                    self.ui.offset = self.ui.tab as f32;
                    self.ui.knob = self.ui.e.cfg.auto as u8 as f32;
                }
            }
        }
        self.redraw();
    }
    fn key(&mut self, key: u16) {
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
        match key {
            VK_ESCAPE => self.hide(),
            VK_TAB if !self.ui.hits.is_empty() => {
                let n = self.ui.hits.len();
                let idx = self
                    .ui
                    .hits
                    .iter()
                    .position(|h| Some(h.a) == self.ui.focus)
                    .map(|p| if shift { (p + n - 1) % n } else { (p + 1) % n })
                    .unwrap_or(if shift { n - 1 } else { 0 });
                self.ui.focus = Some(self.ui.hits[idx].a);
                self.redraw();
            }
            VK_SPACE | VK_RETURN => {
                if let Some(a) = self.ui.focus {
                    self.act(a);
                }
            }
            VK_LEFT | VK_RIGHT => {
                if let Some(a) = self.ui.focus {
                    let delta = if key == VK_LEFT { -1 } else { 1 };
                    match a {
                        Slide(game) => {
                            let c = &mut self.ui.e.cfg;
                            let n = if game { &mut c.cs2 } else { &mut c.desktop };
                            *n = (*n as i32 + delta).clamp(0, 100) as u8;
                            self.act(a);
                        }
                        Tab(i) => {
                            let a = Tab((i as i32 + delta).rem_euclid(3) as usize);
                            self.act(a);
                            self.ui.focus = Some(a);
                        }
                        _ => (),
                    }
                }
            }
            _ => (),
        }
    }
    unsafe fn handle(&mut self, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        let h = self.h;
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut rect = RECT::default();
                GetClientRect(h, &mut rect);
                if self.visible && rect.right > 0 && rect.bottom > 0 {
                    let mut canvas = Canvas::new(rect.right, rect.bottom);
                    self.ui.frame(&mut canvas);
                    canvas.present(dc);
                }
                EndPaint(h, &ps);
            }
            WM_ERASEBKGND => return Some(1),
            WM_TIMER if wp == POLL => self.poll(false),
            WM_TIMER if wp == PREVIEW => {
                if self.ui.e.until.is_none_or(|t| Instant::now() >= t) {
                    KillTimer(h, PREVIEW);
                    if let Err(e) = self.ui.e.restore_preview() {
                        self.ui.e.cfg.log(&e);
                        self.ui.e.error = e;
                    }
                    self.tray(NIM_MODIFY);
                }
                self.redraw();
            }
            WM_TIMER if wp == TWEEN => {
                let t = (self.anim.0.elapsed().as_secs_f32() / 0.18).min(1.);
                let ease = 1. - (1. - t).powi(3);
                self.ui.offset =
                    (self.anim.1 + (self.ui.tab as f32 - self.anim.1) * ease).clamp(0., 2.);
                self.ui.knob = self.anim.2 + (self.ui.e.cfg.auto as u8 as f32 - self.anim.2) * ease;
                if t >= 1. {
                    KillTimer(h, TWEEN);
                }
                self.redraw();
            }
            WM_DISPLAYCHANGE => self.poll(true),
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                let x = (lp as i16 as i32) * W / r.right.max(1);
                let y = ((lp >> 16) as i16 as i32) * H / r.bottom.max(1);
                let at = self.ui.hit(x, y);
                if msg == WM_LBUTTONDOWN {
                    self.ui.focus = None;
                    self.pressed = at;
                    SetCapture(h);
                }
                if let Some(Slide(game)) = self.pressed {
                    self.slide(game, x);
                }
                if at != self.ui.hover {
                    self.ui.hover = at;
                    self.redraw();
                }
                SetCursor(LoadCursorW(
                    null_mut(),
                    if at.is_some() { IDC_HAND } else { IDC_ARROW },
                ));
                if msg == WM_LBUTTONUP {
                    let a = self.pressed.take();
                    ReleaseCapture();
                    if let Some(a) = a {
                        if at == Some(a) || matches!(a, Slide(_)) {
                            self.act(a);
                        }
                    }
                }
            }
            WM_CAPTURECHANGED => {
                self.pressed = None;
            }
            WM_MOUSEWHEEL if self.ui.tab == 1 => {
                self.act(if (wp >> 16) as i16 > 0 { Prev } else { Next })
            }
            WM_KEYDOWN => self.key(wp as u16),
            WM_SYSCOMMAND if wp as u32 & 0xfff0 == SC_MINIMIZE && self.tray => self.hide(),
            WM_CLOSE => {
                if self.tray {
                    self.hide();
                } else {
                    self.exit(false);
                }
            }
            WM_ENDSESSION if wp != 0 => self.exit(true),
            SHOW => self.show(),
            TRAY => match lp as u32 {
                WM_LBUTTONUP => self.show(),
                WM_RBUTTONUP => {
                    if self.ui.e.until.is_some() {
                        let _ = self.ui.e.restore_preview();
                    }
                    match popup(
                        h,
                        &[
                            "Показать".into(),
                            "Цвет CS2".into(),
                            "Рабочий стол".into(),
                            "Стрим и сеть".into(),
                            "Вернуть окна и обои".into(),
                            "Правила игрового режима".into(),
                            "Выход".into(),
                        ],
                    ) {
                        1 => self.show(),
                        2 => self.act(Game),
                        3 => self.act(Desk),
                        4 => {
                            let report=gm::report();
                            message(h,&format!("{}\n{}",self.gaming.status,report),MB_ICONINFORMATION);
                        }
                        5=>self.gaming.release(),
                        6=>{
                            let flags=self.ui.e.cfg.game_flags;
                            let items=[(gm::CS,"CS2"),(gm::BATTLEGROUNDS,"PUBG"),(gm::SOTA,"Sota в трей"),(gm::WALL,"Пауза Wallpaper Engine"),(gm::APPS,"ChatGPT в трей Vibra"),(gm::REPORT,"Статистика OBS")];
                            let labels=items.iter().map(|(flag,name)|format!("{}  {name}",if flags & flag!=0{"✓"}else{"—"})).collect::<Vec<_>>();
                            let id=popup(h,&labels);
                            if id>0 && id<=items.len(){
                                if let Err(err)=self.ui.e.edit(|c|c.game_flags=flags^items[id-1].0){message(h,&err,MB_ICONWARNING);}
                            }
                        }
                        7=>self.exit(false),
                        _ => (),
                    }
                }
                _ => (),
            },
            n if n == self.restart => {
                self.tray(NIM_ADD);
                if !self.tray {
                    self.show();
                }
            }
            _ => return None,
        }
        Some(0)
    }
}
unsafe extern "system" fn procedure(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    // Модальные окна могут синхронно прислать вложенное сообщение.
    let result = APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut()?.handle(msg, wp, lp));
    result.unwrap_or_else(|| DefWindowProcW(h, msg, wp, lp))
}
pub unsafe fn run(tray: bool, test: bool) -> Res<()> {
    let _ = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    let inst = GetModuleHandleW(null());
    let icon = LoadIconW(inst, 1usize as _);
    if icon.is_null() {
        return Err("Ресурс значка недоступен.".into());
    }
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: inst,
        hIcon: icon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: CLASS,
        ..Default::default()
    };
    if !test {
        let mutex = CreateMutexW(null(), 0, w!("Local\\VibraController2"));
        if mutex.is_null() {
            return Err("Не удалось создать блокировку Vibra.".into());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let old = FindWindowW(CLASS, null());
            if !old.is_null() {
                PostMessageW(old, SHOW, 0, 0);
            }
            return Ok(());
        }
        let lock = settings::root().join("app.lock");
        if let Ok(data) = std::fs::read_to_string(lock) {
            if let Some(pid) = data.lines().next().and_then(|s| s.parse::<u32>().ok()) {
                let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !proc.is_null() {
                    CloseHandle(proc);
                    return Err("Закройте предыдущую версию Vibra через её меню в трее.".into());
                }
            }
        }
    }
    if RegisterClassW(&class) == 0 {
        return Err("Не удалось зарегистрировать окно.".into());
    }
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let aw = area.right - area.left;
    let ah = area.bottom - area.top;
    let dpi = GetDpiForSystem();
    let scale = (dpi as f32 / 96.)
        .min((aw - 54) as f32 / W as f32)
        .min((ah - 85) as f32 / H as f32)
        .max(0.5);
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut r = RECT {
        right: (W as f32 * scale) as i32,
        bottom: (H as f32 * scale) as i32,
        ..Default::default()
    };
    AdjustWindowRectExForDpi(&mut r, style, 0, 0, dpi);
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let h = CreateWindowExW(
        0,
        CLASS,
        w!("Vibra  ·  CS2 Vibrance Controller"),
        style,
        area.left + (aw - width) / 2,
        area.top + (ah - height) / 2,
        width,
        height,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if h.is_null() {
        return Err("Не удалось создать окно.".into());
    }
    let dark = 1i32;
    DwmSetWindowAttribute(h, 20, (&dark as *const i32).cast(), 4);
    if test {
        crate::smoke(h);
        DestroyWindow(h);
        return Ok(());
    }
    let mut ui = Ui::new(Config::load()?);
    ui.start = settings::autostart();
    ui.e.poll(!tray, true);
    let mut app = App {
        ui,
        h,
        icon,
        tray: false,
        restart: RegisterWindowMessageW(w!("TaskbarCreated")),
        pressed: None,
        anim: (Instant::now(), 0., 0.),
        visible: false,
        gaming: gm::Session::default(),
    };
    app.tray(NIM_ADD);
    let show = !tray || !app.tray;
    app.visible = show;
    APP.with(|c| *c.borrow_mut() = Some(app));
    if SetTimer(h, POLL, 2000, None) == 0 {
        return Err("Не удалось запустить мониторинг.".into());
    }
    if show {
        ShowWindow(h, SW_SHOW);
        UpdateWindow(h);
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    APP.with(|c| c.borrow_mut().take());
    DestroyWindow(h);
    CoUninitialize();
    Ok(())
}
