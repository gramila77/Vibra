"""Настройки на пользователя, отдельно от временной папки PyInstaller."""
import json
import os
from pathlib import Path
import tempfile
import sys
import subprocess
import winreg

BASE = Path(os.environ["LOCALAPPDATA"]) / "CS2VibranceController"
FILE = BASE / "config.json"
ASSETS = Path(__file__).resolve().parents[1] / "assets"
DEFAULTS = {
    "auto": True, "cs2": 100, "desktop": 60,
    "aoc_id": "", "aoc_port": 0, "locked_port": 0, "locked_last": None,
    "return_pending": False, "preset": 0, "cfg_folder": "",
    "steam": r"%ProgramFiles(x86)%\Steam",
    "autoexec": r"%ProgramFiles(x86)%\Steam\steamapps\common\Counter-Strike Global Offensive\game\csgo\cfg\autoexec.cfg",
    "logs": "logs", "backups": "backups",
}


def atomic(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as file:
        tmp = Path(file.name)
        try:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        except Exception:
            file.close()
            tmp.unlink(missing_ok=True)
            raise
    try:
        os.replace(tmp, path)
    finally:
        tmp.unlink(missing_ok=True)


def save(path, data):
    atomic(path, json.dumps(data, ensure_ascii=False, indent=2).encode())


def load(path, default):
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else default



def settings():
    loaded = load(FILE, {})
    if not isinstance(loaded, dict):
        raise ValueError("Ожидается объект JSON в config.json.")
    data = {**DEFAULTS, **loaded}
    if data["locked_last"] is not None and (type(data["locked_last"]) is not int
                                            or not 0 <= data["locked_last"] <= 100):
        data["locked_last"] = None
    for key in ("cs2", "desktop", "aoc_port", "locked_port", "preset"):
        limit = {"aoc_port": 0xffffffff, "locked_port": 0xffffffff, "preset": 1}.get(key, 100)
        if type(data[key]) is not int or not 0 <= data[key] <= limit:
            raise ValueError(f"Недопустимое значение {key} в config.json.")
    for key, default in DEFAULTS.items():
        if default is not None and type(data[key]) is not type(default):
            raise ValueError(f"Проверьте поле {key} в config.json.")
    if not FILE.exists():
        save(FILE, data)
    return data


def location(value):
    path = Path(os.path.expandvars(value))
    return path if path.is_absolute() else BASE / path


RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"


def startup_command():
    args = [sys.executable] if getattr(sys, "frozen", False) else [
        str(Path(sys.executable).with_name("pythonw.exe")), str(Path(sys.argv[0]).resolve())]
    return subprocess.list2cmdline(args + ["--tray"])


def startup(enable=None):
    if enable is None:
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN) as key:
                return winreg.QueryValueEx(key, "CS2VibranceController")[0] == startup_command()
        except OSError:
            return False
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, RUN, 0, winreg.KEY_SET_VALUE) as key:
        if enable:
            winreg.SetValueEx(key, "CS2VibranceController", 0, winreg.REG_SZ, startup_command())
        else:
            winreg.DeleteValue(key, "CS2VibranceController")
