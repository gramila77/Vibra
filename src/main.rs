#![windows_subsystem = "windows"]
//! Vibra для Windows x64. Вся логика приложения работает локально.
mod actions;
mod cs;
mod display;
mod draw;
mod drs;
mod engine;
mod host;
mod game_mode;
mod settings;
mod view;
use settings::atomic;
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{GetDC, ReleaseDC},
    System::{ProcessStatus::*, Threading::GetCurrentProcess},
};

fn working_set() -> usize {
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&m) as u32;
    m.cb = size;
    unsafe {
        K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size);
    }
    m.WorkingSetSize / 1024
}
/// Проверка упакованного EXE на чистой Windows. Используются только демонстрационные данные.
fn smoke(h: HWND) {
    use draw::{Canvas, H, W};
    use view::{Action, Ui};
    let mut u = Ui::new(settings::Config::default());
    u.e.playing = Some(false);
    u.e.screen = Some(display::Screen {
        name: "Игровой дисплей".into(),
        key: String::new(),
        device: String::new(),
        primary: true,
        port: 1,
    });
    u.e.others.push("Второй дисплей".into());
    u.e.value = Some(60);
    u.drs_note = "Доступно 7     /     Отличий 4     /     Пропущено 0".into();
    for (a, b, c) in [
        ("Управление электропитанием", "Обычный", "Макс. производит."),
        ("Вертикальная синхронизация", "Включено", "Выключено"),
        ("Фильтрация текстур", "Качество", "Производительность"),
        ("Лимит FPS", "165", "Выкл."),
        ("Тройная буферизация", "Выкл.", "Выкл."),
        ("Частота обновления", "Наивысшая", "Наивысшая"),
        ("Кэш шейдеров", "100 ГБ", "100 ГБ"),
    ] {
        u.rows.push((a.into(), b.into(), c.into(), b != c));
    }
    u.account = "Аккаунт Steam".into();
    u.current_fps = Some(200);
    let mut sizes = vec![working_set()];
    for (i, name) in ["preview", "nvidia", "cs2"].into_iter().enumerate() {
        u.tab = i;
        u.offset = i as f32;
        let mut frame = Canvas::new(W, H);
        u.frame(&mut frame);
        assert!(u.hits.len() >= 10);
        assert_eq!(u.hit(253, 39), Some(Action::Tab(0)));
        for hit in &u.hits {
            let [x, y, w, h] = hit.rect;
            assert_eq!(u.hit(x + w / 2, y + h / 2), Some(hit.a));
        }
        unsafe {
            let dc = GetDC(h);
            frame.present(dc);
            ReleaseDC(h, dc);
        }
        sizes.push(working_set());
        if std::env::args().any(|a| a == "--screenshots") {
            frame.export(&format!("assets/{name}.png"));
        }
    }
    for _ in 0..10 {
        let mut c = Canvas::new(W * 3 / 2, H * 3 / 2);
        u.frame(&mut c);
    }
    assert!(display::playing().is_ok());
    sizes.push(working_set());
    if std::env::args().any(|a| a == "--screenshots") {
        std::fs::write("smoke.txt",format!("Working set (KiB), hidden window, each 1x frame, after 10 extra 1.5x frames without NVAPI: {sizes:?}")).unwrap();
    }
}
/// Отчёт без имён мониторов, Steam и локальных путей. Нет доступа к записи в NVAPI.
fn diagnostic() -> Result<(), String> {
    use std::fmt::Write as _;
    use std::{fs::OpenOptions, io::Write};
    let mut report = format!("Vibra {}\n", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(report, "cs2.exe = {:?}", display::playing());
    match display::Nvidia::new().and_then(|nv| {
        let screens = nv.screens()?;
        let _ = writeln!(report, "NVIDIA displays = {}", screens.len());
        for s in screens {
            let _ = writeln!(
                report,
                "{} = {:?}",
                if s.primary { "Primary" } else { "Read-only" },
                nv.read(&s)
            );
        }
        Ok(())
    }) {
        Err(e) => {
            let _ = writeln!(report, "Display check: {e}");
        }
        Ok(()) => (),
    }
    let _ = writeln!(
        report,
        "DRS = {:?}",
        drs::inspect(false).map(|p| (p.rows.len(), p.skipped.len()))
    );
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open("vibra-diagnostic.txt")
        .map_err(|e| e.to_string())?;
    f.write_all(report.as_bytes()).map_err(|e| e.to_string())
}
fn main() {
    if std::env::args().any(|a| a == "--check-display") {
        if diagnostic().is_err() {
            std::process::exit(1);
        }
        return;
    }
    let _graphics = draw::Graphics::start();
    let test = std::env::args().any(|a| a == "--self-test");
    let tray = std::env::args().any(|a| a == "--tray");
    if let Err(e) = unsafe { host::run(tray, test) } {
        if !test {
            actions::error(&e);
        }
        std::process::exit(1);
    }
}
