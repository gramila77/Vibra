"""Главное окно. Только Watcher решает, когда требуется менять цвет."""
import logging
import os
from PySide6.QtCore import QTimer, QEvent, Qt, QPropertyAnimation
from PySide6.QtGui import QPixmap
from PySide6.QtWidgets import (QMainWindow, QSystemTrayIcon, QMenu, QMessageBox,
    QWidget, QFrame, QStackedWidget, QGraphicsOpacityEffect, QSlider, QApplication, QDialog, QComboBox)
from core.nvidia_controller import Nvidia, resolve, eligible
from core.monitor_watcher import Watcher, playing
from core.config import save, FILE, ASSETS, DEFAULTS, startup, location
from .profiles_dialog import Profiles
from .driver_dialog import DriverDialog
from .style import Switch, Hero, box, label, symbol, button

TITLE = "Vibra"


def icon(name, color="#a6d875", size=24):
    widget = label("")
    widget.setPixmap(symbol(name, color, size))
    return widget


class Window(QMainWindow):
    def __init__(self, data, poll=True):
        super().__init__()
        self.data = data
        self.setWindowTitle(TITLE)
        self.watch = Watcher()
        self.driver = self.screen = self.error = None
        self.screens = []
        self.asked = self.exiting = False
        self.tray = None
        self.build()
        self.timer = QTimer(self, interval=2000)
        self.timer.timeout.connect(self.tick)
        if poll:
            self.install_tray()
            self.timer.start()
            QTimer.singleShot(0, self.tick)

    def build(self):
        central = QWidget()
        self.setCentralWidget(central)
        self.setMinimumWidth(686)
        self.resize(780, 644)
        outer = box(central, 14, 21)
        head = box(row=True, gap=12)
        outer.addLayout(head)
        logo = label("")
        logo.setPixmap(QPixmap(str(ASSETS/"shield.png")).scaled(49,49,Qt.KeepAspectRatio,Qt.SmoothTransformation))
        head.addWidget(logo)
        title = box(gap=1)
        title.addWidget(label(TITLE,"title"))
        self.status = label("Проверка подключения…","small")
        title.addWidget(self.status)
        head.addLayout(title,1)
        self.tabs = []
        nav = box(row=True,gap=8)
        outer.addLayout(nav)
        for i,(name,sym) in enumerate([("Насыщенность","monitor"),("NVIDIA 3D","tune"),("CS2","aim")]):
            btn = button("  "+name,lambda i=i:self.select(i),sym,"tab")
            btn.setCheckable(True)
            btn.setChecked(i==0)
            nav.addWidget(btn,1)
            self.tabs.append(btn)
        more = button("", self.more, "more", "square")
        more.setAccessibleName("Дополнительно")
        more.setToolTip("Мониторы, настройки и журнал")
        self.extra = more
        head.addWidget(more)

        self.stack = QStackedWidget()
        outer.addWidget(self.stack,1)
        self.pages = [QWidget() for _ in self.tabs]
        for page in self.pages:
            self.stack.addWidget(page)
        outer = box(self.pages[0],14)
        hero = Hero()
        outer.addWidget(hero)
        line = box(hero, 12, 22, True)
        texts = box(gap=5)
        texts.addWidget(label("Авто-режим CS2","heading"))
        self.summary = label("","muted")
        texts.addWidget(self.summary)
        line.addLayout(texts,1)
        self.auto = Switch("Авто-режим CS2", self.data["auto"], True)
        self.auto.clicked.connect(self.change_auto)
        line.addWidget(self.auto)
        cards = box(gap=15,row=True)
        outer.addLayout(cards,1)
        for active in (True,False):
            card = QFrame()
            card.setObjectName("card" if active else "locked")
            cards.addWidget(card, 3 if active else 2)
            v = box(card,8,17)
            row = box(row=True)
            v.addLayout(row)
            row.addWidget(icon("monitor", "#a2d96d" if active else "#87958d"))
            screen_name = label("Основной" if active else "Другие экраны","name")
            row.addWidget(screen_name,1)
            if active:
                self.live = label("Ожидание","chip")
                row.addWidget(self.live)
                self.primary_name = screen_name
                self.aoc = label("Ожидание дисплея","small")
                v.addWidget(self.aoc)
                v.addStretch(1)
                self.game_slider = self.slider(v, "В CS2", "cs2")
                v.addSpacing(6)
                self.desk_slider = self.slider(v, "Рабочий стол", "desktop")
                v.addStretch(1)
            else:
                row.addWidget(icon("lock","#98a69d",21))
                self.other_name = screen_name
                self.other_card = card
                self.skg = label("Только чтение","small")
                v.addWidget(self.skg)
                v.addStretch()
                self.lock_slider = self.slider(v, "Насыщенность", "locked_last")
                v.addSpacing(5)
                note = label("Монитор заблокирован.\nПрофили его не меняют.", "small")
                v.addWidget(note)
                v.addStretch()
        actions = box(gap=15,row=True)
        outer.addLayout(actions)
        self.apply = button("  Применить цвет CS2",lambda: self.manual(True),"aim","primary")
        self.reset = button("  Вернуть рабочий стол",lambda: self.manual(False),"back")
        for b in (self.apply,self.reset):
            b.setMinimumHeight(48)
            b.setStyleSheet("font-size:15px;")
            b.setEnabled(False)
            actions.addWidget(b,1)
        footer = box(gap=10,row=True)
        outer.addLayout(footer)
        footer.addWidget(icon("windows","#99a99f",18))
        footer.addWidget(label("Запускать вместе с Windows","muted"))
        self.start = Switch("Запускать вместе с Windows",startup())
        self.start.clicked.connect(self.change_startup)
        footer.addWidget(self.start)
        footer.addStretch()
        self.hide_btn = button("Свернуть в трей",self.to_tray)
        footer.addWidget(self.hide_btn)
        self.update_summary()

    def slider(self, layout, text, key):
        row = box(row=True)
        layout.addLayout(row)
        locked = key == "locked_last"
        row.addWidget(label(text, "muted" if locked else ""),1)
        value = label("", "value" if locked else "lime")
        row.addWidget(value)
        slider = QSlider(Qt.Horizontal)
        slider.setAccessibleName(text)
        slider.setRange(0,100)
        slider.setPageStep(5)
        slider.setEnabled(not locked)
        slider.setCursor(Qt.ForbiddenCursor if locked else Qt.PointingHandCursor)
        slider.valueChanged.connect(lambda v: value.setText(f"{v}%"))
        slider.setValue(self.data[key] or 0)
        value.setText("—" if self.data[key] is None else str(slider.value())+"%")
        if locked:
            self.lock_value = value
        else:
            slider.valueChanged.connect(lambda v: self.set_level(key,v,value))
            slider.sliderReleased.connect(self.tick)
        layout.addWidget(slider)
        return slider

    def update_summary(self):
        self.summary.setText(f"В игре {self.data['cs2']}%   /   Рабочий стол {self.data['desktop']}%"
                             if self.auto.isChecked() else "Ручное управление насыщенностью")

    def persist(self):
        save(FILE, self.data)

    def mark(self, pending):
        if self.data["return_pending"] != pending:
            self.data["return_pending"] = pending
            try:
                self.persist()
            except Exception:
                self.data["return_pending"] = not pending
                raise

    def set_level(self,key,v,caption):
        previous = self.data[key]
        self.data[key] = v
        self.update_summary()
        try:
            self.persist()
        except OSError as err:
            self.data[key] = previous
            slider = self.game_slider if key == "cs2" else self.desk_slider
            from PySide6.QtCore import QSignalBlocker
            with QSignalBlocker(slider):
                slider.setValue(previous)
            caption.setText(f"{previous}%")
            self.update_summary()
            self.failure(str(err))

    def change_auto(self, enabled):
        self.data["auto"] = enabled
        self.watch.manual = None
        self.update_summary()
        try:
            self.persist()
            logging.info("Авторежим: %s", enabled)
            self.tick()
        except Exception as err:
            self.data["auto"] = not enabled
            self.auto.setChecked(not enabled)
            self.update_summary()
            self.failure(str(err))

    def change_startup(self, enabled):
        try:
            startup(enabled)
            logging.info("Автозапуск: %s",enabled)
        except OSError as err:
            self.start.setChecked(startup())
            QMessageBox.warning(self,TITLE,str(err))

    def manual(self, game):
        self.watch.manual = game
        self.tick()

    def select(self,index):
        page = self.pages[index]
        try:
            if index and not page.layout():
                panel = DriverDialog(self,location(self.data["backups"])) if index==1 else Profiles(self)
                panel.setParent(page,Qt.Widget)
                panel.layout().setContentsMargins(2,0,2,0)
                box(page).addWidget(panel)
                if index==1:
                    panel.close_btn.hide()
                    self.driver_panel = panel
            elif index==1:
                self.driver_panel.refresh()
            self.stack.setCurrentIndex(index)
            effect = QGraphicsOpacityEffect(page)
            page.setGraphicsEffect(effect)
            anim = QPropertyAnimation(effect,b"opacity",effect)
            anim.setDuration(155)
            anim.setStartValue(.45)
            anim.setEndValue(1.0)
            anim.finished.connect(lambda: page.setGraphicsEffect(None))
            anim.start()
        except Exception as err:
            QMessageBox.warning(self,TITLE,str(err))
        for i,t in enumerate(self.tabs):
            t.setChecked(i==self.stack.currentIndex())

    def more(self):
        menu = QMenu(self)
        menu.addAction("Выбрать выход дисплея…",self.choose)
        menu.addAction("Сбросить уровни до 100% и 60%",self.defaults)
        menu.addAction("Открыть папку настроек",lambda: os.startfile(str(FILE.parent)))
        menu.addAction("Открыть журнал",lambda: os.startfile(str(location(self.data["logs"]))))
        menu.addSeparator()
        menu.addAction("Выход",self.quit_app)
        menu.exec(self.extra.mapToGlobal(self.extra.rect().bottomLeft()))
        menu.deleteLater()

    def defaults(self):
        self.game_slider.setValue(DEFAULTS["cs2"])
        self.desk_slider.setValue(DEFAULTS["desktop"])
        self.watch.manual = None
        self.tick()

    def choose(self):
        self.timer.stop()
        try:
            dlg = QDialog(self)
            dlg.setWindowTitle("Выбор выхода дисплея")
            layout = box(dlg,14,24)
            layout.addWidget(label("Основной монитор NVIDIA","heading"))
            desc = label("Выберите физический выход. Если его нет в списке,\n"
                         "подключите монитор напрямую к NVIDIA и сделайте основным\n"
                         "в Windows. Другие экраны заблокированы.","muted")
            layout.addWidget(desc)
            options = QComboBox()
            for s in self.screens:
                if eligible(s):
                    options.addItem(f"{s.name}  ·  {s.device}  ·  выход {s.port}",s)
            layout.addWidget(options)
            ok = button("Сохранить выход",dlg.accept,style="primary")
            ok.setEnabled(options.count()>0)
            layout.addWidget(ok)
            layout.addWidget(button("Позже",dlg.reject))
            if dlg.exec() == QDialog.Accepted:
                s = options.currentData()
                self.data.update(aoc_id=s.key,aoc_port=s.port)
                self.persist()
                self.watch.applied = None
        finally:
            self.timer.start()
            QTimer.singleShot(0,self.tick)

    def failure(self,text):
        self.apply.setEnabled(False)
        self.reset.setEnabled(False)
        self.live.setText("Нет связи")
        self.status.setStyleSheet("color:#f3be75;")
        self.status.setText(text if len(text)<63 else text[:59]+"…")
        self.status.setToolTip(text)
        if self.error != text:
            logging.warning(text)
            if self.error is None:
                self.error = text
                if self.isVisible():
                    QTimer.singleShot(0,lambda: QMessageBox.warning(self,TITLE,text) if self.error==text else None)
                elif self.tray:
                    self.tray.showMessage(TITLE,text,QSystemTrayIcon.Warning)
        self.error = text

    def tick(self):
        if self.exiting:
            return
        try:
            active = playing()
            if self.watch.game != active:
                logging.info("cs2.exe: %s",active)
            profile = self.watch.choose(active,self.data["auto"])
            if not self.driver:
                self.driver = Nvidia()
            self.screens = self.driver.screens()
            locked = next((s for s in self.screens if not s.primary),None)
            if locked:
                try:
                    level = self.driver.read(locked).percent
                except (RuntimeError, OSError):
                    # Отсоединение второго экрана не должно мешать возврату цвета.
                    locked = None
            self.other_card.setVisible(bool(locked))
            if locked:
                self.other_name.setText(locked.name[:17])
                self.other_name.setToolTip("\n".join(s.name for s in self.screens if not s.primary))
                self.lock_slider.setValue(level)
                self.lock_value.setText(f"{level}%")
                self.skg.setText(f"Только чтение  ·  выход {locked.port}")
                if (level,locked.port) != (self.data["locked_last"],self.data["locked_port"]):
                    self.data.update(locked_last=level,locked_port=locked.port)
                    try:
                        self.persist()
                    except OSError:
                        logging.warning("Не удалось сохранить показание второго экрана")
            else:
                self.skg.setText("Не подключён")
                self.lock_value.setText("—")
            self.screen = resolve(self.screens,self.data)
            if not self.screen:
                if not self.asked:
                    self.asked = True
                    self.error = "Выберите выход дисплея в меню •••"
                    self.failure(self.error)
                    self.open()
                    self.choose()
                else:
                    self.failure("Выберите выход дисплея в меню •••")
                return
            s = self.screen
            if (self.data["aoc_id"],self.data["aoc_port"]) != (s.key,s.port):
                previous = self.data["aoc_id"],self.data["aoc_port"]
                self.data.update(aoc_id=s.key,aoc_port=s.port)
                try:
                    self.persist()
                except OSError:
                    self.data["aoc_id"],self.data["aoc_port"] = previous
                    raise
            self.primary_name.setText(s.name[:18])
            self.aoc.setText(f"Основной  ·  выход {s.port}")
            if profile is None and self.data["return_pending"]:
                profile = False
            if self.game_slider.isSliderDown() or self.desk_slider.isSliderDown():
                return
            before = self.watch.applied
            now = self.watch.sync(self.driver,s,profile,self.data,self.mark)
            if self.watch.applied != before:
                logging.info("Экран %s: %s%%, профиль %s",s.port,now,profile)
            self.error = None
            self.apply.setEnabled(True)
            self.reset.setEnabled(True)
            self.live.setText(f"Сейчас {now}%")
            self.status.setToolTip("")
            text = "CS2 активен" if active else "CS2 не запущен"
            if self.watch.manual is not None:
                text += "   ·   "+("Игровой профиль" if profile else "Рабочий стол")+" вручную"
            elif active and profile:
                text += " — профиль применён"
            self.status.setStyleSheet("color:#aedf84;" if profile else "color:#adbbb1;")
            self.status.setText("●  "+text)
            if self.tray:
                self.tray.setToolTip(f"{text}\n{s.name}  ·  {now}%")
        except Exception as err:
            self.failure(str(err))

    def install_tray(self):
        if QSystemTrayIcon.isSystemTrayAvailable():
            self.tray = QSystemTrayIcon(self.windowIcon(),self)
            menu = QMenu(self)
            menu.addAction("Показать",self.open)
            menu.addAction("Выход",self.quit_app)
            self.tray.setContextMenu(menu)
            self.tray.activated.connect(lambda why: self.open() if why in
                                        (QSystemTrayIcon.Trigger,QSystemTrayIcon.DoubleClick) else None)
            self.tray.show()
        else:
            self.hide_btn.setText("Свернуть")

    def open(self):
        self.showNormal()
        self.raise_()
        self.activateWindow()

    def to_tray(self):
        if self.tray:
            self.hide()
        else:
            self.showMinimized()

    def changeEvent(self,event):
        super().changeEvent(event)
        if event.type()==QEvent.WindowStateChange and self.isMinimized() and self.tray:
            QTimer.singleShot(0,self.hide)

    def closeEvent(self,event):
        if self.tray and not self.exiting:
            event.ignore()
            self.hide()
        else:
            event.accept()
            self.quit_app()

    def restore(self):
        if self.data["return_pending"] and self.driver and self.screen:
            try:
                self.watch.sync(self.driver,self.screen,False,self.data,self.mark)
                logging.info("Возвращён профиль рабочего стола")
            except Exception:
                logging.exception("Возврат отложен до следующего запуска")

    def quit_app(self):
        if self.exiting:
            return
        self.exiting = True
        self.timer.stop()
        self.restore()
        if self.tray:
            self.tray.hide()
        QApplication.quit()
