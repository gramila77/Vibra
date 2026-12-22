"""Перенос глобального профиля DRS. Идентификаторы устройств не входят в пресет."""
from dataclasses import asdict, dataclass
import logging
import time
from .config import save, load
from .drs import Session, State

GPU = 0x20D0F3E6
GPU_LIST = 0x10354FF8
# Значения получены из исходного глобального профиля. Порядок задаёт вид таблицы.
REFERENCE = {
    0x1057EB71: ("Управление электропитанием", 1),
    0x00CE2691: ("Качество фильтрации текстур", 20),
    0x00A879CF: ("Вертикальная синхронизация", 0x08416747),
    0x0064B541: ("Предпочтительная частота обновления", 1),
    0x00AC8497: ("Размер кэша шейдеров", 102400),
    0x10835002: ("Лимит FPS", 0),
    0x007BA09E: ("Заранее подготовленные кадры", 1),
    0x20C1221E: ("Потоковая оптимизация", 0),
    0x20FDD1F9: ("Тройная буферизация", 0),
    0x00667329: ("Фоновое затенение", 0),
    0x107EFC5B: ("Сглаживание · режим", 1),
    0x10D773D2: ("Сглаживание · значение", 0),
    0x107D639D: ("Гамма-коррекция сглаживания", 2),
    0x1074C972: ("FXAA", 0),
    0x0098C1AC: ("MFAA", 0),
    0x10D48A85: ("Сглаживание прозрачности", 0),
    0x10D2BB16: ("Анизотропная фильтрация · режим", 1),
    0x101E61A9: ("Анизотропная фильтрация · уровень", 1),
    0x0019BB68: ("Отрицательное отклонение LOD", 0),
    0x002ECAF2: ("Трилинейная оптимизация", 0),
    0x0084CD70: ("Оптимизация анизотропной фильтрации", 1),
    0x00E73211: ("Анизотропная оптимизация выборки", 1),
    0x10444444: ("Масштабирование NVIDIA", 0),
    0x10111133: ("Подготовленные кадры VR", 1),
    0x005A375C: ("Управление разрывами V-Sync", 0x96861077),
    0x1194F158: ("G-SYNC · глобальный режим", 2),
    0x10A879CF: ("G-SYNC · разрешение", 0),
    0x1094F157: ("VRR · глобальный флаг", 1),
    0x1094F1F7: ("VRR · запрос", 1),
    0x10A879CE: ("Переменная частота обновления", 1),
    0x1094F16F: ("Индикатор PhysX", 877871204),
    GPU: ("Видеокарта OpenGL", "local"),
    GPU_LIST: ("Список GPU · выбор драйвера", "none"),
    0x101AE763: ("Плавность AFR", 0),
    0x1033CED1: ("Рендеринг SLI", 0),
    0x1033DCD1: ("Число GPU в SLI", 0),
    0x107AFC5B: ("Сглаживание SLI", 0),
    0x104554B6: ("Длительность уведомлений профиля", 0),
    0x10F9DC80: ("Optimus · совместимость", 16),
    0x10F9DC81: ("Optimus · режим", 16),
    0x10F9DC84: ("Optimus · параметры", 0),
    0x11333333: ("Стерео · порядок кадров", 0),
    0x11AA9E99: ("Стерео · включение", 0),
    0x11AE435C: ("Стерео · обмен ракурсами", 0),
    0x11E91A61: ("Стерео · режим дисплея", 0xFFFFFFFF),
    0x201F619F: ("OpenGL · обмен буферов", 0),
    0x204D9A0C: ("Стерео · затвор", 0),
    0x206C28C4: ("OpenGL · оверлей", 0),
    0x2089BF6C: ("OpenGL · гамма линий", 16),
    0x2097C2F6: ("Глубина цвета 3D", 1),
    0x209AE66F: ("OpenGL · типы пикселей оверлея", 1),
    0x20A29055: ("OpenGL · общий буфер глубины", 0xFFFFFFFF),
}

# Положение «Производительность» описано NVIDIA как набор отдельных опций.
# На новых драйверах нет публичного DRS-параметра Force Mipmaps.
PERFORMANCE = {
    0x00CE2691: 0, 0x107EFC5B: 0, 0x10D2BB16: 0, 0x00A879CF: 0x08416747,
    0x002ECAF2: 0, 0x0084CD70: 1, 0x00E73211: 1,
}

NAMES = {
    0x1057EB71: {0:"Адаптивный",1:"Макс. производительность",2:"Драйвер",5:"Оптимальное питание"},
    0x00CE2691: {0:"Качество",10:"Производительность",20:"Высокая производительность",
                 0xfffffff6:"Высокое качество"},
    0x00A879CF: {0x08416747:"Выкл.",0x47814940:"Вкл.",0x60925292:"Приложение",0x18888888:"Быстро"},
    0x0064B541: {0:"Приложение",1:"Максимальная"},
    0x20C1221E: {0:"Авто",1:"Вкл.",2:"Выкл."},
    0x107EFC5B: {0:"Приложение",1:"Задано драйвером",2:"Улучшить"},
    0x107D639D: {0:"Выкл.",2:"Вкл."},
    0x10D2BB16: {0:"Приложение",1:"Пользователь"},
    0x0019BB68: {0:"Разрешить",1:"Ограничить"},
    0x002ECAF2: {0:"Вкл.",1:"Выкл."},
    0x005A375C: {0x96861077:"Выкл.",0x99941284:"Вкл."},
    0x1194F158: {0:"Выкл.",1:"Полный экран",2:"Оконный и полный экран"},
    0x10A879CF: {0:"Разрешить",1:"Выкл.",2:"Запретить"},
    0x10835002: {0:"Без лимита"},
}


def describe(key, value):
    if key == GPU:
        return "Выбор GPU" if value.startswith("id,") else "Автовыбор"
    if key == GPU_LIST:
        return "По умолчанию" if value=="none" else "Свой список"
    if key == 0x00AC8497 and value and value != 0xFFFFFFFF:
        return f"{value/1024:g} ГБ"
    if key in (0x20FDD1F9,0x1074C972,0x0098C1AC,0x0084CD70,0x00E73211,0x10444444):
        return "Вкл." if value else "Выкл."
    return NAMES.get(key,{}).get(value, str(value) if value < 1000000 else f"0x{value:08X}")


@dataclass(frozen=True)
class Row:
    key: int
    old: State
    new: State


def inspect(performance=False, factory=Session):
    rows, skipped = [], []
    with factory() as n:
        for key,(title,value) in REFERENCE.items():
            previous = n.read(key)
            if previous is None or type(previous.value) is not type(value):
                skipped.append(title)
                continue
            if key in (GPU,GPU_LIST):
                options = n.options(key)
                choices = options[1] if options else []
                if key == GPU:
                    cards = [s for s in choices if isinstance(s,str) and s.startswith("id,")]
                    if len(cards) != 1:
                        skipped.append(title)
                        continue
                    value = cards[0]
                elif value not in choices:
                    skipped.append(title)
                    continue
            if performance:
                value = PERFORMANCE.get(key,value)
            target = previous if previous.value == value else State(value,True)
            rows.append(Row(key,previous,target))
    if not rows:
        raise RuntimeError("Драйвер не вернул совместимые настройки 3D.")
    return rows,skipped


def changes(rows):
    return [r for r in rows if r.old != r.new]


def restore_plan(base,factory=Session):
    path = max((base/"NVIDIA").glob("*.json"),default=None)
    if not path:
        raise ValueError("Копий профиля NVIDIA пока нет.")
    records = load(path,[])
    result = []
    with factory() as n:
        for item in records:
            key = item["key"]
            if key not in REFERENCE or not isinstance(item["old"]["custom"],bool):
                raise ValueError("Повреждена резервная копия NVIDIA.")
            old, applied = State(**item["old"]), State(**item["new"])
            current = n.read(key)
            if current == old:
                continue
            if type(old.value) is not type(REFERENCE[key][1]) or current != applied:
                raise RuntimeError("После применения изменён параметр «"+REFERENCE[key][0]+
                                   "». Откат отменён, чтобы сохранить новые настройки.")
            result.append(Row(key,current,old))
    return result


def update(rows, factory, before_commit=None):
    with factory() as n:
        if any(n.read(r.key) != r.old for r in rows):
            raise RuntimeError("Параметры NVIDIA изменились. Обновите просмотр.")
        for row in rows:
            try:
                n.write(row.key,row.new)
            except RuntimeError as err:
                raise RuntimeError(REFERENCE[row.key][0]+". "+str(err)) from err
        if before_commit:
            before_commit()
        n.commit()


def apply(rows,base,factory=Session):
    rows = changes(rows)
    if not rows:
        return None
    target = base/"NVIDIA"/f"{time.time_ns()}.json"
    save(target,[asdict(r) for r in rows])
    saving = False
    def mark_saving():
        nonlocal saving
        saving = True
    try:
        update(rows,factory,mark_saving)
        with factory() as n:
            if any(n.read(r.key) != r.new for r in rows):
                raise RuntimeError("Повторное чтение не подтвердило изменение.")
    except Exception as err:
        if not saving:
            # Не откатываем изменения, сделанные другим приложением до нашего сохранения.
            target.rename(target.with_suffix(".failed"))
            raise
        # При отказе записи проверяем реальное состояние в новой сессии.
        try:
            undo = []
            with factory() as n:
                for r in rows:
                    current = n.read(r.key)
                    if current == r.new:
                        undo.append(Row(r.key,current,r.old))
                    elif current != r.old:
                        raise RuntimeError("Профиль изменён сторонней программой.")
            if undo:
                update(undo,factory)
                with factory() as n:
                    if any(n.read(r.key) != r.old for r in undo):
                        raise RuntimeError("Не все значения восстановлены.")
            target.rename(target.with_suffix(".failed"))
        except Exception as failure:
            raise RuntimeError(f"{err}\nПроверьте восстановление: {failure}\nКопия: {target}") from err
        raise RuntimeError(f"{err}\nИзменения NVIDIA не сохранены.") from err
    logging.info("Глобальный профиль NVIDIA: изменено %d",len(rows))
    return target
