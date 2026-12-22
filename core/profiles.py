"""Меняем только известные ключи. Копии сохраняются перед каждой записью."""
import hashlib
from pathlib import Path
import re
import time
import winreg
from .config import BASE, atomic, save, load
from .monitor_watcher import playing

VIDEO = "cs2_video.txt"
MACHINE = "cs2_machine_convars.vcfg"
# Только обезличенные параметры графики и производительности.
COMMON = {
    "mat_vsync": 0, "shaderquality": 0, "r_texturefilteringquality": 0,
    "msaa_samples": 2, "r_csgo_cmaa_enable": 0, "videocfg_shadow_quality": 0,
    "videocfg_dynamic_shadows": 1, "videocfg_texture_detail": 0,
    "videocfg_particle_detail": 0, "videocfg_ao_detail": 0,
    "videocfg_fsr_detail": 0, "videocfg_parallax_detail": 0,
    "gpu_mem_level": 3, "gpu_level": 3
}
PRESETS = [
    ("1280 × 960   ·   Reflex + Boost", 1280, 960, 2, -1, 2, "1.48", 120),
    ("1440 × 1080   ·   Без Reflex", 1440, 1080, 0, 3, 3, "2.2", 200)
]


def profile(index, resolution):
    _, w, h, reflex, hdr, cpu, gamma, ui = PRESETS[index]
    video = dict(COMMON, r_low_latency=reflex, videocfg_hdr_detail=hdr, cpu_level=cpu)
    if resolution:
        video.update(defaultres=w, defaultresheight=h, aspectratiomode=0,
                     fullscreen=0, nowindowborder=1)
    return {VIDEO: {"setting."+k: str(v) for k, v in video.items()},
            MACHINE: {"fps_max": "0", "fps_max_ui$2": str(ui), "fps_max_tools": "120",
                      "r_fullscreen_gamma": gamma, "r_player_visibility_mode": "1"}}


def accounts(steam):
    roots = [steam]
    for hive, sub, name in [(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
                            (winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath")]:
        try:
            with winreg.OpenKey(hive, sub) as key:
                roots.append(Path(winreg.QueryValueEx(key, name)[0]))
        except OSError:
            pass
    paths = {p.parent for root in set(roots) for p in (root/"userdata").glob("*/730/local/cfg/"+VIDEO)
             if p.parents[3].name.isdigit()}
    return sorted(paths, key=lambda p: (p/VIDEO).stat().st_mtime, reverse=True)


def patch(data, fields):
    """Сохраняем исходную кодировку, отступы и окончания строк."""
    missed = []
    for key, value in fields.items():
        pattern = rb'(?m)^([ \t]*"' + re.escape(key.encode()) + rb'"[ \t]+")[-0-9.]+(".*)$'
        data, n = re.subn(pattern, lambda m: m[1]+value.encode()+m[2], data)
        if n > 1:
            raise ValueError(f"Поле {key} встречается дважды. Изменения отменены.")
        if not n:
            missed.append(key)
    return data, missed


def plan(folder, index, resolution):
    changes, missing = {}, []
    for name, fields in profile(index, resolution).items():
        path = folder / name
        if not path.is_file():
            raise ValueError(f"Нет {name}. Запустите CS2 один раз и закройте игру.")
        old = path.read_bytes()
        new, skipped = patch(old, fields)
        if len(skipped) == len(fields):
            raise ValueError(f"Незнакомый формат {name}. Файл оставлен без изменений.")
        if resolution and name == VIDEO and set(skipped) & {
                "setting."+k for k in ("defaultres","defaultresheight","aspectratiomode",
                                        "fullscreen","nowindowborder")}:
            raise ValueError("Нет полей режима экрана. Снимите флажок разрешения.")
        missing.extend(skipped)
        if old != new:
            changes[name] = (old, new)
    return changes, missing


def backups(folder, base=BASE):
    label = hashlib.sha256(str(folder.resolve()).lower().encode()).hexdigest()[:20]
    return base / label


def commit(folder, changes, base=BASE, check=playing):
    if not changes:
        return
    if check():
        raise ValueError("Закройте CS2 перед изменением файлов.")
    backup = backups(folder, base) / (time.strftime("%Y%m%d-%H%M%S") + f"-{time.time_ns()%10**9:09}")
    for name, (old, _) in changes.items():
        atomic(backup / name, old)
    # Незавершённое применение не должно заслонять последнюю успешную копию.
    save(backup / "pending.json", {name: hashlib.sha256(old).hexdigest()
                                   for name,(old,_) in changes.items()})
    done = []
    try:
        for name, (old, new) in changes.items():
            path = folder / name
            if check() or path.read_bytes() != old:
                raise RuntimeError("Игра запущена или файл изменился. Повторите после выхода.")
            atomic(path, new)
            done.append(name)
        (backup/"pending.json").replace(backup/"files.json")
    except Exception:
        for name in reversed(done):
            if (folder/name).read_bytes() == changes[name][1]:
                atomic(folder / name, changes[name][0])
        raise
    return backup


def undo_plan(folder, base=BASE):
    latest = max(backups(folder, base).glob("*/files.json"), default=None)
    if not latest:
        raise ValueError("Нет резервной копии для этой папки.")
    result = {}
    files = load(latest, [])
    # Старые версии сохраняли список без контрольных сумм.
    if not isinstance(files,(list,dict)) or not files:
        raise ValueError("Повреждено описание резервной копии CS2.")
    for name in files:
        if name not in (VIDEO, MACHINE):
            raise ValueError("Некорректная резервная копия.")
        original = (latest.parent/name).read_bytes()
        if isinstance(files,dict) and hashlib.sha256(original).hexdigest()!=files[name]:
            raise ValueError(f"Файл {name} в копии повреждён. Восстановление отменено.")
        current = (folder/name).read_bytes()
        if current != original:
            result[name] = (current,original)
    return result


def autoexec(path, base, check=playing):
    if path.name.lower() != "autoexec.cfg" or not path.parent.is_dir():
        raise ValueError("Укажите правильный путь к autoexec.cfg в config.json.")
    if check():
        raise ValueError("Сначала закройте CS2.")
    existed = path.exists()
    old = path.read_bytes() if existed else b""
    begin, end = b"// CS2 Vibrance Controller BEGIN", b"// CS2 Vibrance Controller END"
    block = b"\r\n".join([begin, b"fps_max 0", b"con_enable 1", end])
    if begin in old or end in old:
        if old.count(begin) != 1 or old.count(end) != 1 or old.index(begin) > old.index(end):
            raise ValueError("Проверьте границы блока в autoexec.cfg.")
        existing = old[old.index(begin):old.index(end)+len(end)]
        if existing.splitlines() != block.splitlines():
            raise ValueError("Блок в autoexec.cfg отредактирован вручную. Файл оставлен без изменений.")
        return "Команды уже есть в autoexec.cfg."
    else:
        new = old + (b"\r\n" if old and not old.endswith(b"\n") else b"") + block + b"\r\n"
    if new == old:
        return "Команды уже есть в autoexec.cfg."
    if existed:
        backup = base / "autoexec" / f"{time.time_ns()}.cfg"
        atomic(backup, old)
    if check() or existed != path.exists() or (existed and path.read_bytes() != old):
        raise RuntimeError("Игра запущена или файл изменился. Повторите после выхода.")
    atomic(path, new)
    return "Сохранено в autoexec.cfg." + (f"\nКопия: {backup}" if existed else "")
