"""Выбор аккаунта Steam, перенос пресета и восстановление."""
import logging
from pathlib import Path
from PySide6.QtWidgets import QDialog, QFileDialog, QComboBox, QCheckBox, QMessageBox
from core import profiles as cfg
from core.config import location
from .style import box, button, label
from .driver_dialog import MODES, DriverDialog, confirm, summary
from core import global_profile as gpu
from core.monitor_watcher import playing


class Profiles(QDialog):
    def __init__(self, parent):
        super().__init__(parent)
        self.owner = parent
        self.data = parent.data
        self.base = location(self.data["backups"])
        self.setWindowTitle("Профили CS2")
        self.setMinimumWidth(550)
        layout = box(self, 10, 22)
        layout.addWidget(label("Настройки графики CS2", "heading"))
        layout.addWidget(label("Папка аккаунта Steam  ·  730 / local / cfg", "small"))
        row = box(row=True)
        layout.addLayout(row)
        self.folder = QComboBox()
        row.addWidget(self.folder, 1)
        row.addWidget(button("Выбрать папку", self.browse))
        for path in cfg.accounts(location(self.data["steam"])):
            self.add_folder(path)
        if self.data["cfg_folder"]:
            self.add_folder(location(self.data["cfg_folder"]), True)
        if self.folder.count() > 1 and not self.data["cfg_folder"]:
            self.folder.setPlaceholderText("Выберите аккаунт")
            self.folder.setCurrentIndex(-1)
        layout.addWidget(label("Профиль", "small"))
        self.preset = QComboBox()
        self.preset.addItems([x[0] for x in cfg.PRESETS])
        self.preset.setCurrentIndex(self.data["preset"])
        layout.addWidget(self.preset)
        self.info = label("", "muted")
        self.info.setWordWrap(True)
        layout.addWidget(self.info)
        self.preset.currentIndexChanged.connect(self.details)
        self.details()
        self.resolution = QCheckBox("Также перенести разрешение и режим окна без рамки")
        layout.addWidget(self.resolution)
        layout.addWidget(label("Бинды, прицел и чувствительность останутся прежними.", "small"))
        layout.addWidget(label("NVIDIA  ·  глобальные настройки для всех игр","name"))
        driver = box(row=True)
        layout.addLayout(driver)
        self.mode = QComboBox()
        self.mode.addItems(MODES + ["Только CS2  ·  не менять NVIDIA"])
        driver.addWidget(self.mode,1)
        compare = button("Сравнить",self.compare)
        self.mode.currentIndexChanged.connect(lambda index: compare.setEnabled(index!=2))
        driver.addWidget(compare)
        layout.addWidget(label("Для отката NVIDIA откройте «NVIDIA 3D» в главном окне.", "small"))
        row = box(row=True)
        layout.addLayout(row)
        row.addWidget(button("Применить сейчас", lambda: self.write(False), style="primary"))
        row.addWidget(button("Вернуть файлы CS2", lambda: self.write(True)))
        layout.addSpacing(6)
        layout.addWidget(button("Добавить fps_max 0 и con_enable 1 в autoexec.cfg", self.autoexec))
        layout.addWidget(label("Перед записью закройте CS2. Копии создаются автоматически.", "small"))

    def details(self):
        item = cfg.PRESETS[self.preset.currentIndex()]
        self.info.setText(f"MSAA 2×  ·  V-Sync выкл.  ·  Низкие текстуры и частицы\n"
                          f"Контраст игроков вкл.  ·  Гамма {item[6]}  ·  Без лимита FPS\n"
                          f"Лимит в меню {item[7]} FPS  ·  Отдельные настройки HDR и CPU")

    def add_folder(self, path, select=False):
        idx = self.folder.findData(str(path))
        if idx < 0:
            account = path.parents[2].name if len(path.parents) >= 3 else ""
            name = "Steam ID  "+account if account.isdigit() else path.name
            self.folder.addItem(name, str(path))
            idx = self.folder.count()-1
        if select:
            self.folder.setCurrentIndex(idx)

    def browse(self):
        path = QFileDialog.getExistingDirectory(self, "Выберите папку 730/local/cfg")
        if path:
            self.add_folder(Path(path), True)

    def compare(self):
        dlg = DriverDialog(self,self.base,self.mode.currentIndex())
        dlg.exec()
        if self.mode.currentIndex()!=2:
            self.mode.setCurrentIndex(dlg.mode.currentIndex())

    def write(self, undo):
        try:
            if not self.folder.currentData():
                raise ValueError("Выберите папку аккаунта Steam.")
            path = Path(self.folder.currentData())
            preset = self.preset.currentIndex()
            if undo:
                changes, skipped = cfg.undo_plan(path, self.base), []
            else:
                changes, skipped = cfg.plan(path, preset, self.resolution.isChecked())
            note = ("\nПропущены отсутствующие поля: "+", ".join(skipped)) if skipped else ""
            include = not undo and self.mode.currentIndex()!=2
            rows,skipped3d = gpu.inspect(self.mode.currentIndex()==1) if include else ([],[])
            if not changes and not gpu.changes(rows):
                detail = "\n"+summary(rows,skipped3d) if include else ""
                QMessageBox.information(self,"Профили CS2","Изменения не нужны."+note+detail)
                return
            action = "Вернуть файлы из последней копии" if undo else "Применить выбранный профиль"
            message = f"{action}?\n{path}\n\n"+(", ".join(changes) or "Файлы CS2 уже совпадают.")+note
            if include:
                if not confirm(self,rows,skipped3d,message):
                    return
            elif QMessageBox.question(self, "Профили CS2", message) != QMessageBox.Yes:
                return
            if playing():
                raise RuntimeError("Закройте CS2 перед применением профиля.")
            driver_backup = gpu.apply(rows,self.base)
            try:
                backup = cfg.commit(path, changes, self.base)
            except Exception:
                if driver_backup:
                    reverse = gpu.apply([gpu.Row(r.key,r.new,r.old) for r in gpu.changes(rows)],self.base)
                    for copy in (driver_backup,reverse):
                        copy.rename(copy.with_suffix(".reverted"))
                raise
            self.data.update(cfg_folder=str(path), preset=preset)
            self.owner.persist()
            logging.info("CS2: %s, пресет %s", action, preset)
            copies = "\n".join(str(p) for p in (backup,driver_backup) if p)
            QMessageBox.information(self,"Готово",f"Профиль применён. Резервные копии:\n{copies}")
        except Exception as error:
            logging.exception("Ошибка применения профиля")
            QMessageBox.warning(self, "Профили CS2", str(error))

    def autoexec(self):
        try:
            path = location(self.data["autoexec"])
            if QMessageBox.question(self, "autoexec.cfg", f"Записать команды в файл?\n{path}") == QMessageBox.Yes:
                result = cfg.autoexec(path, self.base)
                logging.info("Обновление autoexec.cfg")
                QMessageBox.information(self, "autoexec.cfg", result)
        except Exception as error:
            logging.exception("Ошибка autoexec")
            QMessageBox.warning(self, "autoexec.cfg", str(error))
