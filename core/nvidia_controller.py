import ctypes as C
from ctypes import wintypes as W
from dataclasses import dataclass
user = C.WinDLL("user32", use_last_error=True)
PTR = C.c_void_p
INT = C.c_int
UINT = C.c_uint


def api(dll, name, result, *args):
    fn = getattr(dll, name)
    fn.restype, fn.argtypes = result, args
    return fn


class DisplayDevice(C.Structure):
    _fields_ = [("size", UINT), ("name", C.c_wchar*32), ("label", C.c_wchar*128),
                ("flags", UINT), ("device", C.c_wchar*128), ("key", C.c_wchar*128)]


enum_device = api(user, "EnumDisplayDevicesW", INT, W.LPCWSTR, UINT,
                  C.POINTER(DisplayDevice), UINT)


@dataclass(frozen=True)
class Screen:
    key: str
    device: str
    name: str
    primary: bool
    port: int = 0


class Level(C.Structure):
    _fields_ = [(name, INT) for name in ("version", "value", "low", "high", "default")]

    def at(self, percent):
        if not 0 <= percent <= 100:
            raise ValueError("Уровень должен быть от 0 до 100%.")
        return self.low + round(percent * (self.high - self.low) / 100)

    @property
    def percent(self):
        return round(100 * (self.value - self.low) / (self.high - self.low))


class Nvidia:
    """Приватный Digital Vibrance Ex. Диапазон значений запрашиваем у драйвера."""
    def __init__(self):
        self.started = False
        if C.sizeof(PTR) != 8:
            raise RuntimeError("Нужен 64-битный Python.")
        try:
            self.dll = C.WinDLL("nvapi64.dll", winmode=0x800)  # только System32
        except OSError:
            raise RuntimeError("Не найден 64-битный драйвер NVIDIA.") from None
        query = api(self.dll, "nvapi_QueryInterface", PTR, UINT)

        def bind(code, *args):
            addr = query(code)
            if not addr:
                raise RuntimeError("Драйвер не поддерживает Digital Vibrance.")
            return C.CFUNCTYPE(INT, *args)(addr)

        init = bind(0x0150E828)
        self.unload = bind(0xD22BDD7E)
        self.handle = bind(0x35C29134, C.c_char_p, C.POINTER(PTR))
        self.output = bind(0xD995937E, PTR, C.POINTER(UINT))
        self.get = bind(0x0E45002D, PTR, UINT, C.POINTER(Level))
        self.put = bind(0x4A82C2B1, PTR, UINT, C.POINTER(Level))
        self.check(init())
        self.started = True

    def close(self):
        if self.started:
            self.started = False
            self.unload()

    @staticmethod
    def check(code):
        if code:
            raise RuntimeError(f"Ошибка NVAPI {code}. Проверьте драйвер и подключение дисплея.")

    def screens(self):
        screens = []
        adapter = DisplayDevice(C.sizeof(DisplayDevice))
        monitor = DisplayDevice(C.sizeof(DisplayDevice))
        i = 0
        while enum_device(None, i, C.byref(adapter), 0):
            i += 1
            if not adapter.flags & 1 or not enum_device(adapter.name, 0, C.byref(monitor), 1):
                continue
            if not monitor.device:
                continue
            name = monitor.device.split("#")[1] if "#" in monitor.device else monitor.label
            screen = Screen(monitor.device, adapter.name, name, bool(adapter.flags & 4))
            try:
                port = self.port_of(screen)
                screen = Screen(screen.key, screen.device, screen.name.upper(), screen.primary, port)
                self.read(screen)
            except RuntimeError:
                continue
            screens.append(screen)
        return sorted(screens, key=lambda x: not x.primary)

    def target(self, screen):
        monitor = DisplayDevice(C.sizeof(DisplayDevice))
        if (not enum_device(screen.device, 0, C.byref(monitor), 1)
                or monitor.device != screen.key):
            raise RuntimeError("Подключение монитора изменилось.")
        h = PTR()
        self.check(self.handle(screen.device.encode("ascii"), C.byref(h)))
        if not h:
            raise RuntimeError("Нет подключения к монитору.")
        return h

    def read(self, screen):
        info = Level(0x10000 | C.sizeof(Level))
        self.check(self.get(self.target(screen), 0, C.byref(info)))
        if not (-100000 <= info.low < info.high <= 100000
                and info.low <= info.value <= info.high
                and info.low <= info.default <= info.high):
            raise RuntimeError("Неподдерживаемый диапазон Digital Vibrance.")
        return info

    def port_of(self, screen):
        output = UINT()
        self.check(self.output(self.target(screen), C.byref(output)))
        return output.value

    def set(self, screen, percent):
        # Повторно проверяем модель, основной экран, физический выход и отсутствие клонирования.
        if not eligible(screen) or screen not in self.screens():
            raise RuntimeError("Запись запрещена. Проверьте подключение основного дисплея.")
        other = DisplayDevice(C.sizeof(DisplayDevice))
        if enum_device(screen.device, 1, C.byref(other), 1):
            raise RuntimeError("Обнаружены дублированные экраны. Включите расширение рабочего стола.")
        if self.port_of(screen) != screen.port:
            raise RuntimeError("Идентификатор выхода изменился.")
        info = self.read(screen)
        value = info.at(percent)
        if info.value != value:
            info.value = value
            # Указываем только проверенный дескриптор, без глобального NVAPI_DEFAULT_HANDLE.
            self.check(self.put(self.target(screen), 0, C.byref(info)))
            if self.read(screen).value != value:
                raise RuntimeError("Драйвер не подтвердил смену насыщенности.")



def eligible(screen):
    return bool(screen.primary and screen.port and screen.key and screen.name
                and f"#{screen.name.upper()}#" in screen.key.upper())


def resolve(screens, config):
    valid = [s for s in screens if eligible(s)
             and (not config["aoc_port"] or config["aoc_port"] == s.port)
             and (not config["aoc_id"] or config["aoc_id"] == s.key)]
    return valid[0] if len(valid) == 1 else None
