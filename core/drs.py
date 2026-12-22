"""Настройки 3D из активного глобального профиля NVIDIA. NVAPI DRS V1."""
import ctypes as C
from dataclasses import dataclass
from .nvidia_controller import api, PTR, INT, UINT


class Value(C.Union):
    _fields_ = [("number", UINT), ("raw", C.c_byte * 4100), ("text", C.c_wchar*2048)]


class Values(C.Structure):
    _pack_ = 4
    _fields_ = [("version", UINT), ("count", UINT), ("kind", UINT),
                ("default", Value), ("allowed", Value*100)]


class Setting(C.Structure):
    _pack_ = 4
    _fields_ = [("version", UINT), ("name", C.c_wchar * 2048), ("id", UINT),
                ("kind", UINT), ("location", UINT), ("predefined", UINT),
                ("valid", UINT), ("default", Value), ("current", Value)]


VERSION = 0x10000 | C.sizeof(Setting)


def check(status):
    if status:
        reason = {-137: "Драйвер требует права администратора для этой операции.",
                  -160: "Параметр не поддерживается драйвером.",
                  -104: "Нет доступа к профилю NVIDIA."}
        raise RuntimeError(f"NVAPI DRS ({status}). "+reason.get(status,
            "Проверьте драйвер и закройте другие редакторы профилей NVIDIA."))


@dataclass(frozen=True)
class State:
    value: int | str
    custom: bool


class Session:
    def __init__(self):
        try:
            self.dll = C.WinDLL("nvapi64.dll", winmode=0x800)
        except OSError:
            raise RuntimeError("Установите 64-разрядный драйвер NVIDIA.") from None
        query = api(self.dll, "nvapi_QueryInterface", PTR, UINT)

        def bind(code, *args):
            addr = query(code)
            if not addr:
                raise RuntimeError("Этот драйвер не предоставляет интерфейс профилей 3D.")
            return C.CFUNCTYPE(INT, *args)(addr)

        init = bind(0x0150E828)
        self.unload = bind(0xD22BDD7E)
        self.create = bind(0x0694D52E, C.POINTER(PTR))
        self.destroy = bind(0xDAD9CFF8, PTR)
        self.load = bind(0x375DBD6B, PTR)
        self.save = bind(0xFCBC7E14, PTR)
        self.global_profile = bind(0x617BFF9F, PTR, C.POINTER(PTR))
        self.get = bind(0x73BF8338, PTR, PTR, UINT, C.POINTER(Setting))
        self.set = bind(0x577DD202, PTR, PTR, C.POINTER(Setting))
        self.reset = bind(0x53F0381E, PTR, PTR, UINT)
        self.enumerate = bind(0x2EC39F90, UINT, C.POINTER(UINT), C.POINTER(Values))
        check(init())
        self.session = PTR()
        self.profile = PTR()

    def __enter__(self):
        try:
            check(self.create(C.byref(self.session)))
            check(self.load(self.session))
            check(self.global_profile(self.session, C.byref(self.profile)))
            if not self.profile:
                raise RuntimeError("Нет активного глобального профиля NVIDIA.")
            return self
        except Exception:
            self.__exit__()
            raise

    def __exit__(self, *args):
        if self.session:
            self.destroy(self.session)
        self.unload()

    def options(self, key):
        opts = Values(C.sizeof(Values) | 65536)
        count = UINT(100)
        rc = self.enumerate(key, C.byref(count), C.byref(opts))
        if rc == -160:
            return None
        check(rc)
        if opts.kind not in (0, 3) or opts.count > 100:
            return None
        field = "text" if opts.kind == 3 else "number"
        return (getattr(opts.default, field),
                [getattr(x, field) for x in opts.allowed[:opts.count]])

    def read(self, key):
        data = Setting(VERSION)
        code = self.get(self.session, self.profile, key, C.byref(data))
        if code == -160:
            # Запись отсутствует в профиле. Узнаём заводское значение у драйвера.
            options = self.options(key)
            return State(options[0], False) if options else None
        check(code)
        if data.kind not in (0,3) or data.id != key:
            return None
        value = data.current.text if data.kind == 3 else data.current.number
        return State(value, not data.predefined and data.location == 0)

    def write(self, key, state):
        if not state.custom:
            check(self.reset(self.session, self.profile, key))
        else:
            item = Setting(VERSION)
            item.id = key
            if isinstance(state.value,str):
                item.kind = 3
                item.current.text = state.value
            else:
                item.current.number = state.value
            check(self.set(self.session, self.profile, C.byref(item)))

    def commit(self):
        check(self.save(self.session))
