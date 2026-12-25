//! Глобальный профиль NVIDIA. Выбор видеокарты определяется на текущем ПК.
//! Прямое обращение к драйверу изолировано в модуле ffi.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

type Outcome<T> = Result<T, String>;
const GPU: u32 = 0x20D0F3E6;
const GPU_LIST: u32 = 0x10354FF8;

// Снимок исходных параметров. Два строковых идентификатора вычисляются отдельно.
const PROFILE: &[(u32, &str, u32)] = &[
    (0x1057EB71, "Управление электропитанием", 1),
    (0x00CE2691, "Качество фильтрации текстур", 20),
    (0x00A879CF, "Вертикальная синхронизация", 0x08416747),
    (0x0064B541, "Предпочтительная частота обновления", 1),
    (0x00AC8497, "Размер кэша шейдеров", 102400),
    (0x10835002, "Лимит FPS", 0),
    (0x007BA09E, "Заранее подготовленные кадры", 1),
    (0x20C1221E, "Потоковая оптимизация", 0),
    (0x20FDD1F9, "Тройная буферизация", 0),
    (0x00667329, "Фоновое затенение", 0),
    (0x107EFC5B, "Сглаживание · режим", 1),
    (0x10D773D2, "Сглаживание · значение", 0),
    (0x107D639D, "Гамма-коррекция сглаживания", 2),
    (0x1074C972, "FXAA", 0),
    (0x0098C1AC, "MFAA", 0),
    (0x10D48A85, "Сглаживание прозрачности", 0),
    (0x10D2BB16, "Анизотропная фильтрация · режим", 1),
    (0x101E61A9, "Анизотропная фильтрация · уровень", 1),
    (0x0019BB68, "Отрицательное отклонение LOD", 0),
    (0x002ECAF2, "Трилинейная оптимизация", 0),
    (0x0084CD70, "Оптимизация анизотропной фильтрации", 1),
    (0x00E73211, "Анизотропная оптимизация выборки", 1),
    (0x10444444, "Масштабирование NVIDIA", 0),
    (0x10111133, "Подготовленные кадры VR", 1),
    (0x005A375C, "Управление разрывами V-Sync", 0x96861077),
    (0x1194F158, "G-SYNC · глобальный режим", 2),
    (0x10A879CF, "G-SYNC · разрешение", 0),
    (0x1094F157, "Индикатор VRR", 1),
    (0x1094F1F7, "VRR · запрос", 1),
    (0x10A879CE, "Переменная частота обновления", 1),
    (0x1094F16F, "Индикатор PhysX", 0x34534064),
    (GPU, "Видеокарта OpenGL", 0),
    (GPU_LIST, "Список GPU · выбор драйвера", 0),
    (0x101AE763, "Плавность AFR", 0),
    (0x1033CED1, "Рендеринг SLI", 0),
    (0x1033DCD1, "Число GPU в SLI", 0),
    (0x107AFC5B, "Сглаживание SLI", 0),
    (0x104554B6, "Длительность уведомлений профиля", 0),
    (0x10F9DC80, "Optimus · совместимость", 16),
    (0x10F9DC81, "Optimus · режим", 16),
    (0x10F9DC84, "Optimus · параметры", 0),
    (0x11333333, "Стерео · порядок кадров", 0),
    (0x11AA9E99, "Стерео · включение", 0),
    (0x11AE435C, "Стерео · обмен ракурсами", 0),
    (0x11E91A61, "Стерео · режим дисплея", 0xFFFFFFFF),
    (0x201F619F, "OpenGL · принудительный Blit", 0),
    (0x204D9A0C, "OpenGL · принудительное стерео", 0),
    (0x206C28C4, "OpenGL · оверлей", 0),
    (0x2089BF6C, "OpenGL · гамма линий", 16),
    (0x2097C2F6, "Глубина цвета 3D", 1),
    (0x209AE66F, "OpenGL · типы пикселей оверлея", 1),
    (0x20A29055, "OpenGL · общий буфер глубины", 0xFFFFFFFF),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum Value {
    Number(u32),
    Text(String),
}

fn label(id: u32, value: &Value) -> String {
    let v = match value {
        Value::Text(s) => {
            return match (id, s.as_str()) {
                (GPU_LIST, "none") => "По умолчанию",
                (GPU_LIST, _) => "Свой список",
                (_, s) if s.starts_with("id,") => "Выбор GPU",
                _ => "Автовыбор",
            }
            .into()
        }
        Value::Number(v) => *v,
    };
    match (id, v) {
        (0x0019BB68, 0) => "Разрешить",
        (0x0019BB68, 1) => "Ограничить",
        (0x002ECAF2, 0) => "Вкл.",
        (0x002ECAF2, 1) => "Выкл.",
        (0x005A375C, 0x96861077) => "Выкл.",
        (0x005A375C, 0x99941284) => "Вкл.",
        (0x0064B541, 0) => "Приложение",
        (0x0064B541, 1) => "Максимальная",
        (0x00A879CF, 0x08416747) => "Выкл.",
        (0x00A879CF, 0x18888888) => "Быстро",
        (0x00A879CF, 0x47814940) => "Вкл.",
        (0x00A879CF, 0x60925292) => "Приложение",
        (0x00CE2691, 0) => "Качество",
        (0x00CE2691, 10) => "Производительность",
        (0x00CE2691, 20) => "Высокая производительность",
        (0x00CE2691, 0xFFFFFFF6) => "Высокое качество",
        (0x1057EB71, 0) => "Адаптивный",
        (0x1057EB71, 1) => "Макс. производительность",
        (0x1057EB71, 2) => "Драйвер",
        (0x1057EB71, 3) => "Стабильная производительность",
        (0x1057EB71, 4) => "Мин. энергопотребление",
        (0x1057EB71, 5) => "Оптимальное питание",
        (0x107D639D, 0) => "Выкл.",
        (0x107D639D, 2) => "Вкл.",
        (0x107EFC5B, 0) => "Приложение",
        (0x107EFC5B, 1) => "Задано драйвером",
        (0x107EFC5B, 2) => "Улучшить",
        (0x10835002, 0) => "Без лимита",
        (0x10A879CF, 0) => "Разрешить",
        (0x10A879CF, 1) => "Выкл.",
        (0x10A879CF, 2) => "Запретить",
        (0x10A879CF, 3) => "ULMB",
        (0x10A879CF, 4) => "Фиксированная частота",
        (0x10D2BB16, 0) => "Приложение",
        (0x10D2BB16, 1) => "Пользователь",
        (0x1194F158, 0) => "Выкл.",
        (0x1194F158, 1) => "Полный экран",
        (0x1194F158, 2) => "Оконный и полный экран",
        (0x20C1221E, 0) => "Авто",
        (0x20C1221E, 1) => "Вкл.",
        (0x20C1221E, 2) => "Выкл.",
        (0x00AC8497, u32::MAX) => "Без ограничений",
        (0x00AC8497, 0) => "Выкл.",
        (0x00AC8497, _) => return format!("{} ГБ", f64::from(v) / 1024.0),
        (0x10835002, _) => return format!("{} FPS", v),
        (0x1094F16F, 0x34534064) => "Выкл.",
        (0x1094F16F, 0x24545582) => "Вкл.",
        (0x1094F1F7, 0) => "Выкл.",
        (0x1094F1F7, 1) => "Полный экран",
        (0x1094F1F7, 2) => "Оконный и полный экран",
        (0x10F9DC80 | 0x10F9DC81, 16) | (0x1033CED1 | 0x1033DCD1, 0) => "Авто",
        (0x101E61A9, 0) => "Точечная",
        (0x101E61A9, 1) => "Линейная",
        (0x101E61A9, 2..=16) => return format!("{v}×"),
        (0x00667329 | 0x10D773D2 | 0x10D48A85 | 0x104554B6, 0) => "Выкл.",
        (0x00667329, 1) => "Низкое",
        (0x00667329, 2) => "Среднее",
        (0x00667329, 3) => "Высокое",
        (0x104554B6, _) => return format!("{v} с"),
        (0x2089BF6C, 16) => "Выкл.",
        (0x2089BF6C, 35) => "Вкл.",
        (0x10F9DC84, 0) | (0x11E91A61 | 0x20A29055, u32::MAX) => "По умолчанию",
        (0x11333333, 0) => "Приложение",
        (0x11333333, 1) => "Для каждого глаза",
        (0x11333333, 2) => "Для пары глаз",
        (0x209AE66F, 0) => "Нет",
        (0x209AE66F, 1) => "CI",
        (0x209AE66F, 2) => "RGBA",
        (0x209AE66F, 3) => "CI и RGBA",
        (
            0x20FDD1F9 | 0x1074C972 | 0x0098C1AC | 0x0084CD70 | 0x00E73211 | 0x10444444
            | 0x1094F157 | 0x10A879CE | 0x2097C2F6 | 0x11AA9E99 | 0x11AE435C | 0x201F619F
            | 0x101AE763 | 0x206C28C4 | 0x20A29055 | 0x107AFC5B | 0x204D9A0C,
            0 | 1,
        ) => {
            if v == 0 {
                "Выкл."
            } else {
                "Вкл."
            }
        }
        _ if v >= 1000000 => return format!("0x{v:08X}"),
        _ => return v.to_string(),
    }
    .into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct State {
    value: Value,
    custom: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Change {
    key: u32,
    old: State,
    new: State,
}

impl Change {
    fn reverse(&self) -> Self {
        Self {
            key: self.key,
            old: self.new.clone(),
            new: self.old.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub current: String,
    pub target: String,
    pub changed: bool,
    change: Change,
}

impl Row {
    fn build(title: &str, change: Change) -> Self {
        Self {
            name: title.to_owned(),
            current: label(change.key, &change.old.value),
            target: label(change.key, &change.new.value),
            changed: change.old != change.new,
            change,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub rows: Vec<Row>,
    pub skipped: Vec<String>,
}

impl Plan {
    pub fn reversed(&self) -> Self {
        let rows = self
            .rows
            .iter()
            .filter(|r| r.changed)
            .map(|r| Row::build(&r.name, r.change.reverse()))
            .collect();
        Self {
            rows,
            skipped: Vec::new(),
        }
    }
}

trait Backend {
    fn read(&mut self, key: u32) -> Outcome<Option<State>>;
    fn options(&mut self, key: u32) -> Outcome<Vec<Value>>;
    fn stage(&mut self, change: &Change) -> Outcome<()>;
    fn commit(&mut self) -> Outcome<()>;
}

fn target(db: &mut impl Backend, key: u32, v: u32, performance: bool) -> Outcome<Option<Value>> {
    if key == GPU || key == GPU_LIST {
        let choices = db.options(key)?;
        if key == GPU_LIST {
            return Ok(choices
                .into_iter()
                .find(|x| matches!(x,Value::Text(s) if s=="none")));
        }
        let mut cards = choices
            .into_iter()
            .filter(|x| matches!(x,Value::Text(s) if s.starts_with("id,")));
        let first = cards.next();
        return Ok(if cards.next().is_none() { first } else { None });
    }
    // Отличия режима предпросмотра от исходного профиля.
    let value = if performance && matches!(key, 0x00CE2691 | 0x107EFC5B | 0x10D2BB16) {
        0
    } else {
        v
    };
    Ok(Some(Value::Number(value)))
}

fn compare(db: &mut impl Backend, performance: bool) -> Outcome<Plan> {
    let mut plan = Plan::default();
    for &(key, title, v) in PROFILE {
        if let Some(old) = db.read(key)? {
            if let Some(value) = target(db, key, v, performance)? {
                if std::mem::discriminant(&old.value) == std::mem::discriminant(&value) {
                    let new = if old.value == value {
                        old.clone()
                    } else {
                        State {
                            value,
                            custom: true,
                        }
                    };
                    plan.rows.push(Row::build(title, Change { key, old, new }));
                    continue;
                }
            }
        }
        plan.skipped.push(title.into())
    }
    if plan.rows.is_empty() {
        return Err("Нет совместимых параметров NVIDIA 3D.".into());
    }
    plan.rows.sort_by_key(|r| !r.changed);
    Ok(plan)
}

pub fn inspect(performance: bool) -> Result<Plan, String> {
    compare(&mut ffi::Session::open()?, performance)
}

fn reversal(db: &mut impl Backend, records: &[Change]) -> Outcome<Plan> {
    let mut plan = Plan::default();
    let mut seen = std::collections::HashSet::new();
    for record in records {
        let key = record.key;
        let err = "Повреждена резервная копия NVIDIA.";
        let &(_, title, _) = PROFILE.iter().find(|r| r.0 == key).ok_or(err)?;
        if !seen.insert(key)
            || [&record.old, &record.new]
                .iter()
                .any(|s| matches!(s.value, Value::Text(_)) != matches!(key, GPU | GPU_LIST))
        {
            return Err(err.into());
        }
        let current = db.read(key)?;
        if current.as_ref() == Some(&record.old) {
            continue;
        }
        if current.as_ref() != Some(&record.new) {
            return Err(format!(
                "Значение «{title}» изменено вне Vibra. Откат отменён."
            ));
        }
        plan.rows.push(Row::build(title, record.reverse()));
    }
    Ok(plan)
}

pub fn restore_plan(base: &Path) -> Result<Plan, String> {
    let none = "Копий профиля NVIDIA пока нет.";
    let file = fs::read_dir(base.join("NVIDIA"))
        .map_err(|_| none)?
        .filter_map(Result::ok)
        .filter_map(|f| {
            Some((
                f.path()
                    .file_name()?
                    .to_str()?
                    .strip_suffix(".json")?
                    .parse::<u128>()
                    .ok()?,
                f.path(),
            ))
        })
        .max_by_key(|x| x.0)
        .ok_or(none)?
        .1;
    let data = fs::read(&file).map_err(|e| e.to_string())?;
    let records: Vec<Change> =
        serde_json::from_slice(&data).map_err(|_| "Повреждена копия NVIDIA.")?;
    reversal(&mut ffi::Session::open()?, &records)
}

fn apply_using<B: Backend>(plan: &Plan, base: &Path, open: impl Fn() -> Outcome<B>) -> Outcome<()> {
    let rows = plan.rows.iter().filter(|r| r.change.old != r.change.new);
    let changes = rows.clone().map(|r| r.change.clone()).collect::<Vec<_>>();
    if changes.is_empty() {
        return Ok(());
    }
    let mut db = open()?;
    for c in &changes {
        if db.read(c.key)?.as_ref() != Some(&c.old) {
            return Err("Профиль изменён. Обновите просмотр.".into());
        }
    }
    for row in rows {
        db.stage(&row.change)
            .map_err(|e| format!("{}. {e}", row.name))?;
    }
    // До commit все изменения существуют только внутри сессии NVAPI.
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let folder = base.join("NVIDIA");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join(format!("{stamp}.json"));
    crate::atomic(
        &file,
        &serde_json::to_vec_pretty(&changes).map_err(|e| e.to_string())?,
    )?;
    let status = db.commit();
    drop(db);
    let verify = |entries: &[Change]| -> Outcome<()> {
        let mut reader = open()?;
        for c in entries {
            if reader.read(c.key)?.as_ref() != Some(&c.new) {
                return Err("Драйвер не подтвердил новые значения.".into());
            }
        }
        Ok(())
    };
    if let Err(reason) = status.and_then(|_| verify(&changes)) {
        // Не перезаписываем изменения других программ, даже при частичном отказе.
        let rollback = (|| -> Outcome<()> {
            let mut reader = open()?;
            let undo = reversal(&mut reader, &changes)?;
            for row in &undo.rows {
                reader.stage(&row.change)?;
            }
            if !undo.rows.is_empty() {
                reader.commit()?;
            }
            drop(reader);
            verify(&changes.iter().map(Change::reverse).collect::<Vec<_>>())?;
            fs::rename(&file, file.with_extension("failed")).map_err(|e| e.to_string())
        })();
        return Err(match rollback {
            Ok(()) => format!("{reason} Исходные значения сохранены."),
            Err(e) => format!(
                "{reason} Проверьте восстановление: {e}\nКопия: {}",
                file.display()
            ),
        });
    }
    Ok(())
}

pub fn apply(plan: &Plan, base: &Path) -> Result<(), String> {
    apply_using(plan, base, ffi::Session::open)
}

mod ffi {
    use super::{Backend, Change, Outcome, State, Value};
    use std::{ffi::c_void, mem, ptr};
    use windows_sys::Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    };
    type Handle = *mut c_void;
    type Status = i32;
    type Simple = unsafe extern "C" fn() -> Status;
    type Unary = unsafe extern "C" fn(Handle) -> Status;
    type Query = unsafe extern "C" fn(u32) -> Handle;
    type Create = unsafe extern "C" fn(*mut Handle) -> Status;
    type Profile = unsafe extern "C" fn(Handle, *mut Handle) -> Status;
    type Get = unsafe extern "C" fn(Handle, Handle, u32, *mut u32) -> Status;
    type Set = unsafe extern "C" fn(Handle, Handle, *mut u32) -> Status;
    type Reset = unsafe extern "C" fn(Handle, Handle, u32) -> Status;
    type Enum = unsafe extern "C" fn(u32, *mut u32, *mut u32) -> Status;

    fn check(code: Status) -> Outcome<()> {
        if code == 0 {
            return Ok(());
        }
        let message = match code {
            -137 => "Драйвер требует права администратора для этой операции.",
            -160 => "Драйвер не поддерживает параметр.",
            -104 => "Нет доступа к профилю NVIDIA.",
            _ => "Проверьте драйвер и закройте другие редакторы профилей.",
        };
        Err(format!("NVAPI DRS ({code}). {message}"))
    }

    struct Module(HMODULE);
    impl Drop for Module {
        fn drop(&mut self) {
            unsafe {
                FreeLibrary(self.0);
            }
        }
    }

    pub(super) struct Session {
        session: Handle,
        profile: Handle,
        get: Get,
        set: Set,
        reset: Reset,
        enumerate: Enum,
        save: Unary,
        destroy: Unary,
        unload: Simple,
        _dll: Module,
    }
    impl Drop for Session {
        fn drop(&mut self) {
            unsafe {
                if !self.session.is_null() {
                    (self.destroy)(self.session);
                }
                (self.unload)();
            }
        }
    }

    // В NVDRS_SETTING_V1 и NVDRS_SETTING_VALUES выравнивание 4 байта.
    // Union хранит до 4096 байтов полезной нагрузки плюс длину.
    const SLOT: usize = 1025;
    const ID: usize = 1 + 1024;
    const CURRENT: usize = ID + 5 + SLOT;
    const RECORD: usize = CURRENT + SLOT;
    const VALUES: usize = 3 + 101 * SLOT;
    const _: () = assert!(RECORD * 4 == 12320 && VALUES * 4 == 414112);
    fn version(words: usize) -> u32 {
        0x10000 | (words * 4) as u32
    }

    fn decode(kind: u32, slot: &[u32]) -> Option<Value> {
        match kind {
            0 => Some(Value::Number(slot[0])),
            3 => {
                let text = slot
                    .iter()
                    .flat_map(|x| [*x as u16, (*x >> 16) as u16])
                    .take(2048)
                    .take_while(|x| *x != 0)
                    .collect::<Vec<_>>();
                String::from_utf16(&text).ok().map(Value::Text)
            }
            _ => None,
        }
    }

    impl Session {
        pub(super) fn open() -> Outcome<Self> {
            // LOAD_LIBRARY_SEARCH_SYSTEM32 запрещает подмену DLL из каталога игры.
            unsafe {
                let module = LoadLibraryExW(
                    windows_sys::core::w!("nvapi64.dll"),
                    ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                );
                if module.is_null() {
                    return Err("Установите 64-разрядный драйвер NVIDIA.".into());
                }
                let dll = Module(module);
                let address = GetProcAddress(module, windows_sys::core::s!("nvapi_QueryInterface"))
                    .ok_or("NVAPI недоступен.")?;
                let query: Query = mem::transmute(address);
                // Каждая сигнатура и ID согласованы с nvapi.h и nvapi_interface.h.
                macro_rules! bind {
                    ($id:expr,$ty:ty) => {{
                        let addr = query($id);
                        if addr.is_null() {
                            return Err("Нет поддержки профилей 3D.".into());
                        }
                        mem::transmute::<Handle, $ty>(addr)
                    }};
                }
                let init = bind!(0x0150E828, Simple);
                let create = bind!(0x0694D52E, Create);
                let load = bind!(0x375DBD6B, Unary);
                let profile = bind!(0x617BFF9F, Profile);
                let destroy = bind!(0xDAD9CFF8, Unary);
                let unload = bind!(0xD22BDD7E, Simple);
                let get = bind!(0x73BF8338, Get);
                let set = bind!(0x577DD202, Set);
                let reset = bind!(0x53F0381E, Reset);
                let enumerate = bind!(0x2EC39F90, Enum);
                let save = bind!(0xFCBC7E14, Unary);
                check(init())?;
                let mut n = Self {
                    session: ptr::null_mut(),
                    profile: ptr::null_mut(),
                    get,
                    set,
                    reset,
                    enumerate,
                    save,
                    destroy,
                    unload,
                    _dll: dll,
                };
                check(create(&mut n.session))?;
                if n.session.is_null() {
                    return Err("Ошибка сессии NVIDIA.".into());
                }
                check(load(n.session))?;
                check(profile(n.session, &mut n.profile))?;
                if n.profile.is_null() {
                    return Err("Нет глобального профиля NVIDIA.".into());
                }
                Ok(n)
            }
        }

        fn values(&self, key: u32) -> Outcome<Option<(Value, Vec<Value>)>> {
            // Большой буфер на 100 возвращаемых вариантов выделяется вне стека.
            let mut raw = vec![0u32; VALUES];
            raw[0] = version(VALUES);
            let mut count = 100;
            let code = unsafe { (self.enumerate)(key, &mut count, raw.as_mut_ptr()) };
            if code == -160 {
                return Ok(None);
            }
            check(code)?;
            if raw[1] > 100 || count > 100 {
                return Ok(None);
            }
            let Some(default) = decode(raw[2], &raw[3..3 + SLOT]) else {
                return Ok(None);
            };
            let choices = raw[3 + SLOT..]
                .chunks_exact(SLOT)
                .take(count.min(raw[1]) as usize)
                .filter_map(|s| decode(raw[2], s))
                .collect();
            Ok(Some((default, choices)))
        }
    }
    impl Backend for Session {
        fn options(&mut self, key: u32) -> Outcome<Vec<Value>> {
            Ok(self
                .values(key)?
                .map(|(_, choices)| choices)
                .unwrap_or_default())
        }
        fn read(&mut self, key: u32) -> Outcome<Option<State>> {
            let mut data = [0u32; RECORD];
            data[0] = version(RECORD);
            let code = unsafe { (self.get)(self.session, self.profile, key, data.as_mut_ptr()) };
            if code == -160 {
                return Ok(self.values(key)?.map(|(value, _)| State {
                    value,
                    custom: false,
                }));
            }
            check(code)?;
            if data[ID] != key {
                return Ok(None);
            }
            let custom = data[ID + 2] == 0 && data[ID + 3] == 0;
            Ok(decode(data[ID + 1], &data[CURRENT..]).map(|value| State { value, custom }))
        }
        fn stage(&mut self, c: &Change) -> Outcome<()> {
            if !c.new.custom {
                return check(unsafe { (self.reset)(self.session, self.profile, c.key) });
            }
            let mut data = [0u32; RECORD];
            data[0] = version(RECORD);
            data[ID] = c.key;
            match &c.new.value {
                Value::Number(x) => data[CURRENT] = *x,
                Value::Text(s) => {
                    if s.encode_utf16().count() >= 2048 || s.contains('\0') {
                        return Err("Повреждено имя графического устройства.".into());
                    }
                    data[ID + 1] = 3;
                    for (i, u) in s.encode_utf16().enumerate() {
                        data[CURRENT + i / 2] |= (u as u32) << ((i % 2) * 16);
                    }
                }
            }
            check(unsafe { (self.set)(self.session, self.profile, data.as_mut_ptr()) })
        }
        fn commit(&mut self) -> Outcome<()> {
            check(unsafe { (self.save)(self.session) })
        }
    }

    #[test]
    fn typed_values() {
        assert_eq!(decode(0, &[123]), Some(Value::Number(123)));
        assert_eq!(
            decode(3, &[0x00640069, 0x2c]),
            Some(Value::Text("id,".into()))
        );
        assert_eq!(decode(1, &[3]), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap, rc::Rc};

    // У каждой сессии свой набор отложенных изменений и общий снимок драйвера.
    #[derive(Clone, Default)]
    struct Mock {
        states: Rc<RefCell<HashMap<u32, State>>>,
        staged: Vec<Change>,
        fail_once: Rc<RefCell<bool>>,
        multiple_gpus: bool,
    }

    impl Mock {
        fn reference() -> Self {
            let db = Self::default();
            for &(key, _, n) in PROFILE {
                let value = match key {
                    GPU => Value::Text("id,mock".into()),
                    GPU_LIST => Value::Text("none".into()),
                    _ => Value::Number(n),
                };
                db.states.borrow_mut().insert(
                    key,
                    State {
                        value,
                        custom: false,
                    },
                );
            }
            db
        }
    }

    impl Backend for Mock {
        fn read(&mut self, key: u32) -> Outcome<Option<State>> {
            Ok(self.states.borrow().get(&key).cloned())
        }
        fn options(&mut self, key: u32) -> Outcome<Vec<Value>> {
            let mut list = vec![Value::Text("none".into())];
            if key == GPU {
                list.push(Value::Text("id,mock".into()));
                if self.multiple_gpus {
                    list.push(Value::Text("id,other".into()));
                }
            }
            Ok(list)
        }
        fn stage(&mut self, c: &Change) -> Outcome<()> {
            self.staged.push(c.clone());
            Ok(())
        }
        fn commit(&mut self) -> Outcome<()> {
            for change in self.staged.drain(..) {
                self.states.borrow_mut().insert(change.key, change.new);
                if self.fail_once.replace(false) {
                    return Err("частичная запись".into());
                }
            }
            Ok(())
        }
    }

    #[test]
    fn profile_coverage_and_performance() {
        let mut db = Mock::reference();
        let plain = compare(&mut db, false).unwrap();
        assert_eq!(plain.rows.len(), 52);
        assert_eq!(db.states.borrow().len(), 52);
        assert!(plain.skipped.is_empty());
        assert!(plain.rows.iter().all(|r| !r.changed));
        let plan = compare(&mut db, true).unwrap();
        let diff = plan
            .rows
            .iter()
            .filter(|r| r.changed)
            .map(|r| r.change.key)
            .collect::<Vec<_>>();
        assert_eq!(diff, [0x00CE2691, 0x107EFC5B, 0x10D2BB16]);
        assert_eq!(plan.reversed().rows.len(), 3);
        assert_eq!(label(0x00AC8497, &Value::Number(102400)), "100 ГБ");
        assert_eq!(label(0x00A879CF, &Value::Number(0x08416747)), "Выкл.");
    }

    #[test]
    fn skips_ambiguous_gpu_and_unavailable_settings() {
        let mut db = Mock::reference();
        db.multiple_gpus = true;
        db.states.borrow_mut().remove(&0x00CE2691);
        let plan = compare(&mut db, true).unwrap();
        assert_eq!(plan.skipped.len(), 2);
        assert!(plan
            .rows
            .iter()
            .all(|r| !matches!(r.change.key, GPU | 0x00CE2691)));
    }

    #[test]
    fn legacy_backups_refuse_duplicates_and_unrelated_changes() {
        let mut db = Mock::reference();
        let key = PROFILE[0].0;
        let record: Change = serde_json::from_value(serde_json::json!({
            "key":key, "old":{"value":5,"custom":true},
            "new":{"value":1,"custom":false}
        }))
        .unwrap();
        let records = std::slice::from_ref(&record);
        assert_eq!(reversal(&mut db, records).unwrap().rows.len(), 1);
        assert!(reversal(&mut db, &[record.clone(), record.clone()]).is_err());
        db.states.borrow_mut().get_mut(&key).unwrap().value = Value::Number(3);
        assert!(reversal(&mut db, records).is_err());
    }

    #[test]
    fn partial_failure_rolls_back_and_stale_preview_cannot_overwrite() {
        let mut db = Mock::reference();
        let plan = compare(&mut db, true).unwrap();
        let original = db.states.borrow().clone();
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("vibra-drs-test-{id}"));
        fs::create_dir(&base).unwrap();
        let open = || Ok(db.clone());
        db.fail_once.replace(true);
        let err = apply_using(&plan, &base, open).unwrap_err();
        assert!(err.contains("частичная запись"));
        assert_eq!(*db.states.borrow(), original);
        let files = fs::read_dir(base.join("NVIDIA")).unwrap();
        assert!(files
            .into_iter()
            .any(|f| f.unwrap().path().extension().unwrap() == "failed"));
        apply_using(&plan, &base, open).unwrap();
        assert_ne!(*db.states.borrow(), original);
        assert!(apply_using(&plan, &base, open).is_err());
        apply_using(&plan.reversed(), &base, open).unwrap();
        assert_eq!(*db.states.borrow(), original);
        fs::remove_dir_all(&base).unwrap();
    }
}
