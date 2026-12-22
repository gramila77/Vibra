"""Снимок процессов Windows. Не открывает процесс игры и не читает её память."""
import ctypes as C
from .nvidia_controller import api, PTR, INT, UINT

kernel = C.WinDLL("kernel32", use_last_error=True)
class ProcessEntry(C.Structure):
    _fields_ = [("size", UINT), ("usage", UINT), ("pid", UINT), ("heap", PTR),
                ("module", UINT), ("threads", UINT), ("parent", UINT),
                ("priority", INT), ("flags", UINT), ("name", C.c_wchar*260)]


snapshot = api(kernel, "CreateToolhelp32Snapshot", PTR, UINT, UINT)
first = api(kernel, "Process32FirstW", INT, PTR, C.POINTER(ProcessEntry))
advance = api(kernel, "Process32NextW", INT, PTR, C.POINTER(ProcessEntry))
close = api(kernel, "CloseHandle", INT, PTR)


def playing():
    handle = snapshot(2, 0)
    if handle == PTR(-1).value:
        raise C.WinError(C.get_last_error())
    try:
        entry = ProcessEntry(C.sizeof(ProcessEntry))
        ok = first(handle, C.byref(entry))
        while ok:
            if entry.name.lower() == "cs2.exe":
                return True
            ok = advance(handle, C.byref(entry))
        if C.get_last_error() != 18:
            raise C.WinError(C.get_last_error())
        return False
    finally:
        close(handle)

class Watcher:
    """Ручной выбор живёт до ближайшего запуска или выхода из CS2."""
    def __init__(self):
        self.game = None
        self.manual = None
        self.applied = None

    def choose(self, active, auto):
        if self.game is not None and active != self.game:
            self.manual = None
            self.applied = None
        self.game = active
        return self.manual if self.manual is not None else (active if auto else None)

    def sync(self, driver, screen, profile, config, mark):
        if profile is None:
            self.applied = None
            return driver.read(screen).percent
        goal = config["cs2" if profile else "desktop"]
        current = driver.read(screen).percent
        if profile and self.applied != (screen.key, profile, goal):
            mark(True)
        if current != goal:
            driver.set(screen, goal)
            current = driver.read(screen).percent
            if current != goal:
                raise RuntimeError("Не удалось подтвердить уровень насыщенности.")
        if not profile:
            mark(False)
        self.applied = (screen.key, profile, goal)
        return current
