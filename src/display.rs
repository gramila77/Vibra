//! Обнаружение CS2 и управление цифровой насыщенностью только основного экрана.
use std::ffi::{c_void, CString};
use std::mem::{size_of, transmute};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::{
        CloseHandle, FreeLibrary, GetLastError, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_FILES,
        HMODULE, INVALID_HANDLE_VALUE,
    },
    Graphics::Gdi::{
        EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
        DISPLAY_DEVICE_PRIMARY_DEVICE,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

fn is_cs2(name: &[u16]) -> bool {
    // Сравнение на месте без создания String для каждого процесса.
    let exe = b"cs2.exe";
    name.get(exe.len()) == Some(&0)
        && name
            .iter()
            .zip(exe)
            .all(|(&c, &b)| c <= 127 && (c as u8).eq_ignore_ascii_case(&b))
}

/// Открывает только снимок имён процессов. Не требует прав на доступ к памяти CS2.
pub fn playing() -> Result<bool, String> {
    games().map(|(cs,_)|cs)
}

pub fn games() -> Result<(bool,bool),String> {
    let (mut cs,mut pubg)=(false,false);
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err(format!(
                "Не удалось получить список процессов ({})",
                GetLastError()
            ));
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut entry);
        let result = loop {
            if ok == 0 {
                let err = GetLastError();
                break if err == ERROR_NO_MORE_FILES {
                    Ok((cs,pubg))
                } else {
                    Err(format!("Ошибка чтения списка процессов ({err})"))
                };
            }
            if is_cs2(&entry.szExeFile) { cs=true; }
            let t=b"tslgame.exe";
            if entry.szExeFile[t.len()]==0 && entry.szExeFile.iter().zip(t).all(|(&x,&y)| x<128 && (x as u8).eq_ignore_ascii_case(&y)) { pubg=true; }
            if cs && pubg {break Ok((true,true));}
            ok = Process32NextW(snap, &mut entry);
        };
        CloseHandle(snap);
        result
    }
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub key: String,    // Локальный PnP-путь, не для вывода в интерфейсе.
    pub name: String,   // Отображаемое имя EDID либо код модели.
    pub device: String, // Имя источника Windows. Может измениться при переподключении.
    pub port: u32,
    pub primary: bool,
}

fn text(data: &[u16]) -> String {
    let len = data.iter().position(|&x| x == 0).unwrap_or(data.len());
    String::from_utf16_lossy(&data[..len])
}

fn device(source: Option<&[u16]>, index: u32) -> Option<DISPLAY_DEVICEW> {
    let mut dev = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // EDD_GET_DEVICE_INTERFACE_NAME запрашивает путь интерфейса монитора.
    let (ptr, flags) = match source {
        Some(wide) if wide.contains(&0) => (wide.as_ptr(), 1),
        Some(_) => return None,
        None => (std::ptr::null(), 0),
    };
    (unsafe { EnumDisplayDevicesW(ptr, index, &mut dev, flags) } != 0).then_some(dev)
}

fn active_paths() -> Result<Vec<DISPLAYCONFIG_PATH_INFO>, String> {
    // Между запросами размеров и данных монитор может отключиться.
    for _ in 0..3 {
        let (mut n, mut m) = (0, 0);
        let flags = QDC_ONLY_ACTIVE_PATHS;
        if unsafe { GetDisplayConfigBufferSizes(flags, &mut n, &mut m) } != 0 {
            break;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
        let code = unsafe {
            QueryDisplayConfig(
                flags,
                &mut n,
                paths.as_mut_ptr(),
                &mut m,
                modes.as_mut_ptr(),
                null_mut(),
            )
        };
        if code == 0 {
            paths.truncate(n as usize);
            return Ok(paths);
        }
        if code != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
    }
    Err("Windows не вернула схему дисплеев. Проверьте подключение монитора.".into())
}

fn is_clone(paths: &[DISPLAYCONFIG_PATH_INFO], path: &DISPLAYCONFIG_PATH_INFO) -> bool {
    let src = &path.sourceInfo;
    paths
        .iter()
        .filter(|other| {
            let x = &other.sourceInfo;
            x.id == src.id
                && x.adapterId.LowPart == src.adapterId.LowPart
                && x.adapterId.HighPart == src.adapterId.HighPart
        })
        .count()
        != 1
}

/// Перечисление устройств выполняется заново перед каждой записью.
fn attached() -> Result<Vec<Screen>, String> {
    let paths = active_paths()?;
    let mut screens = Vec::new();
    for path in &paths {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
            continue;
        }
        let gdi = text(&source.viewGdiDeviceName);
        let adapter = (0..).map_while(|i| device(None, i)).find(|dev| {
            dev.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0
                && text(&dev.DeviceName).eq_ignore_ascii_case(&gdi)
        });
        let Some(adapter) = adapter else { continue };
        let primary = adapter.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0;
        if is_clone(&paths, path) || device(Some(&adapter.DeviceName), 1).is_some() {
            if primary {
                return Err(
                    "Экраны дублируются. Выберите «Расширить» в настройках Windows.".into(),
                );
            }
            continue;
        }
        let Some(monitor) = device(Some(&adapter.DeviceName), 0) else {
            continue;
        };
        let key = text(&monitor.DeviceID);
        if key.is_empty() || gdi.is_empty() {
            continue;
        }
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        let mut name = String::new();
        if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0 {
            let id = text(&target.monitorDevicePath);
            if !id.is_empty() && !key.eq_ignore_ascii_case(&id) {
                continue;
            }
            name = text(&target.monitorFriendlyDeviceName).trim().to_owned();
        }
        if name.is_empty() {
            name = key
                .split('#')
                .nth(1)
                .filter(|s| !s.is_empty())
                .unwrap_or("Монитор")
                .to_owned();
        }
        screens.push(Screen {
            key,
            name,
            device: gdi,
            port: 0,
            primary,
        });
    }
    screens.sort_by_key(|s| !s.primary);
    Ok(screens)
}

#[repr(C)]
#[derive(Default)]
struct Level {
    version: u32,
    value: i32,
    low: i32,
    high: i32,
    default: i32,
}

impl Level {
    fn valid(&self) -> bool {
        self.low >= -100_000
            && self.low < self.high
            && self.high <= 100_000
            && (self.low..=self.high).contains(&self.value)
            && (self.low..=self.high).contains(&self.default)
    }
    fn percent(&self) -> u8 {
        let range = self.high - self.low;
        (((self.value - self.low) * 100 + range / 2) / range) as u8
    }
    fn raw(&self, percent: u8) -> i32 {
        self.low + ((self.high - self.low) * i32::from(percent) + 50) / 100
    }
}

type Handle = *mut c_void;
type Query = unsafe extern "C" fn(u32) -> *const c_void;
type Init = unsafe extern "C" fn() -> i32;
type DisplayHandle = unsafe extern "C" fn(*const i8, *mut Handle) -> i32;
type Output = unsafe extern "C" fn(Handle, *mut u32) -> i32;
type Dvc = unsafe extern "C" fn(Handle, u32, *mut Level) -> i32;

struct Module(HMODULE);

impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

pub struct Nvidia {
    _module: Module,
    unload: Init,
    handle: DisplayHandle,
    output: Output,
    get: Dvc,
    put: Dvc,
}

fn check(status: i32) -> Result<(), String> {
    match status {
        0 => Ok(()),
        _ => Err(format!(
            "Ошибка NVAPI {status}. Проверьте подключение и драйвер NVIDIA."
        )),
    }
}

impl Nvidia {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let module = LoadLibraryExW(
                windows_sys::core::w!("nvapi64.dll"),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if module.is_null() {
                return Err("Не найден 64-разрядный драйвер NVIDIA.".into());
            }
            let dll = Module(module);
            let addr = GetProcAddress(dll.0, windows_sys::core::s!("nvapi_QueryInterface"))
                .ok_or("Интерфейс NVAPI недоступен.")?;
            let query: Query = transmute(addr);
            macro_rules! bind {
                ($id:expr, $sig:ty) => {{
                    let p = query($id);
                    if p.is_null() {
                        return Err("Драйвер не поддерживает Digital Vibrance.".into());
                    }
                    transmute::<*const c_void, $sig>(p)
                }};
            }
            let init = bind!(0x0150E828, Init);
            let unload = bind!(0xD22BDD7E, Init);
            let handle = bind!(0x35C29134, DisplayHandle);
            let output = bind!(0xD995937E, Output);
            let get = bind!(0x0E45002D, Dvc);
            let put = bind!(0x4A82C2B1, Dvc);
            check(init())?;
            Ok(Self {
                _module: dll,
                unload,
                handle,
                output,
                get,
                put,
            })
        }
    }

    fn resolve(&self, name: &str) -> Result<(Handle, u32), String> {
        let source = CString::new(name).map_err(|_| "Некорректное имя дисплея.")?;
        let mut handle = null_mut();
        let mut output = 0;
        unsafe {
            check((self.handle)(source.as_ptr(), &mut handle))?;
            if handle.is_null() {
                return Err("Нет подключения к монитору.".into());
            }
            check((self.output)(handle, &mut output))?;
        }
        if output == 0 {
            return Err("Не найден физический выход NVIDIA.".into());
        }
        Ok((handle, output))
    }

    fn target(&self, screen: &Screen) -> Result<Handle, String> {
        let dev: Vec<_> = screen.device.encode_utf16().chain([0]).collect();
        let monitor = device(Some(&dev), 0).ok_or("Монитор отключён.")?;
        let (handle, port) = self.resolve(&screen.device)?;
        if port != screen.port || !text(&monitor.DeviceID).eq_ignore_ascii_case(&screen.key) {
            return Err("Подключение монитора изменилось. Обновите список экранов.".into());
        }
        Ok(handle)
    }

    fn level(&self, handle: Handle) -> Result<Level, String> {
        let mut level = Level {
            version: 0x10000 | size_of::<Level>() as u32,
            ..Level::default()
        };
        unsafe { check((self.get)(handle, 0, &mut level))? };
        if !level.valid() {
            return Err("Некорректный диапазон Digital Vibrance.".into());
        }
        Ok(level)
    }

    pub fn screens(&self) -> Result<Vec<Screen>, String> {
        let mut list = Vec::new();
        for mut screen in attached()? {
            if let Ok((handle, port)) = self.resolve(&screen.device) {
                if self.level(handle).is_ok() {
                    screen.port = port;
                    list.push(screen);
                }
            }
        }
        if list.is_empty() {
            Err("Нет совместимых экранов. Проверьте подключение к NVIDIA.".into())
        } else {
            Ok(list)
        }
    }

    pub fn read(&self, screen: &Screen) -> Result<u8, String> {
        Ok(self.level(self.target(screen)?)?.percent())
    }

    pub fn set(&self, screen: &Screen, percent: u8) -> Result<(), String> {
        if percent > 100 {
            return Err("Допустимый диапазон насыщенности — 0–100%.".into());
        }
        let mut level = self.level(self.target(screen)?)?;
        let goal = level.raw(percent);
        // Проверяем основное назначение и отсутствие клонов после чтения из драйвера.
        if !writable(screen, &attached()?) {
            return Err("Запись разрешена только для подключённого основного экрана.".into());
        }
        if level.value != goal {
            level.value = goal;
            // Повторная сверка PnP и порта. Нулевой глобальный дескриптор запрещён.
            let handle = self.target(screen)?;
            unsafe { check((self.put)(handle, 0, &mut level))? };
            if self.level(self.target(screen)?)?.value != goal {
                return Err("Драйвер не подтвердил изменение насыщенности.".into());
            }
        }
        Ok(())
    }
}

fn writable(selected: &Screen, screens: &[Screen]) -> bool {
    let mut primary = screens.iter().filter(|s| s.primary);
    let Some(current) = primary.next() else {
        return false;
    };
    selected.primary
        && selected.port != 0
        && !selected.key.is_empty()
        && primary.next().is_none()
        && selected.device == current.device
        && selected.key.eq_ignore_ascii_case(&current.key)
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            (self.unload)();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_match_is_exact() {
        for (name, expected) in [
            ("Cs2.ExE", true),
            ("cs2.exe.bak", false),
            ("mycs2.exe", false),
            ("cs2", false),
            ("cs2.exť", false),
        ] {
            let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
            assert_eq!(is_cs2(&wide), expected);
        }
    }

    #[test]
    fn dvc_scale_and_layout() {
        assert_eq!(size_of::<Level>(), 20);
        for (low, high) in [(0, 100), (-100, 100), (10, 310)] {
            let mut l = Level {
                low,
                high,
                value: low,
                default: low,
                version: 0,
            };
            assert!(l.valid());
            for n in 0..=100 {
                l.value = l.raw(n);
                assert_eq!(l.percent(), n);
            }
        }
        assert!(!Level::default().valid());
    }

    #[test]
    fn refuses_clones_and_changed_primary() {
        let path = DISPLAYCONFIG_PATH_INFO::default();
        assert!(is_clone(&[path, path], &path));
        assert!(!is_clone(&[path], &path));
        let a = Screen {
            name: "Панель".into(),
            key: "001".into(),
            device: "DISPLAY7".into(),
            port: 4,
            primary: true,
        };
        let b = Screen {
            key: "002".into(),
            ..a.clone()
        };
        let other = Screen {
            primary: false,
            ..b.clone()
        };
        assert!(writable(&a, &[a.clone(), other.clone()]));
        assert!(!writable(&a, &[b.clone()]));
        assert!(!writable(&a, &[a.clone(), b]));
        assert!(!writable(&other, &[a]));
    }
}
