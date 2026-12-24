"""Предпросмотр глобального профиля, включая значения, которые не изменятся."""
import logging
import os
from PySide6.QtWidgets import (QDialog,QComboBox,QMessageBox,QTableWidget,QTableWidgetItem,
                               QHeaderView,QAbstractItemView)
from PySide6.QtGui import QColor
from PySide6.QtCore import Qt
from .style import box,label,button
from core import global_profile as gpu
from core.monitor_watcher import playing

MODES = ["Мой профиль 3D  ·  точная копия", "Производительность  ·  параметры предпросмотра"]
PANEL = r"shell:AppsFolder\NVIDIACorp.NVIDIAControlPanel_56jybvy8sckqj!NVIDIACorp.NVIDIAControlPanel"


def open_panel(parent):
    try:
        os.startfile(PANEL)
    except OSError:
        QMessageBox.information(parent,"NVIDIA","Откройте панель управления NVIDIA через меню «Пуск».")


def summary(rows,skipped):
    edits = gpu.changes(rows)
    text = f"Глобальные настройки NVIDIA для всех игр: {len(edits)} изм., {len(rows)-len(edits)} совп."
    if skipped:
        text += "\nПропущено: "+", ".join(skipped)
    return text


def confirm(parent,rows,skipped,extra="",undo=False):
    message = QMessageBox(parent)
    message.setWindowTitle("Откат настроек" if undo else "Применить профиль")
    message.setTextFormat(Qt.PlainText)
    message.setText(extra+("\n\n" if extra else "")+summary(rows,skipped))
    edits = gpu.changes(rows)
    if edits:
        message.setInformativeText("Изменения затронут все приложения и сохранятся после выхода из игры. "
                                   "Перед записью будет создана копия.")
        message.setDetailedText("\n".join(
            f"{gpu.REFERENCE[r.key][0]}: {gpu.describe(r.key,r.old.value)} → {gpu.describe(r.key,r.new.value)}"
            for r in edits))
    message.setStandardButtons(QMessageBox.Yes|QMessageBox.Cancel)
    message.setDefaultButton(QMessageBox.Cancel)
    message.button(QMessageBox.Yes).setText("Восстановить" if undo else "Применить")
    message.button(QMessageBox.Cancel).setText("Отмена")
    return message.exec() == QMessageBox.Yes


class DriverDialog(QDialog):
    def __init__(self,parent,base,index=0):
        super().__init__(parent)
        self.base = base
        self.setWindowTitle("NVIDIA  ·  Глобальные параметры 3D")
        self.resize(842,629)
        layout = box(self,12,22)
        title = box(row=True)
        layout.addLayout(title)
        title.addWidget(label("Глобальные параметры 3D","heading"),1)
        title.addWidget(button("Открыть панель NVIDIA",lambda:open_panel(self)))
        self.mode = QComboBox()
        self.mode.addItems(MODES)
        self.mode.setCurrentIndex(index)
        layout.addWidget(self.mode)
        self.note = label("","muted")
        self.note.setWordWrap(True)
        layout.addWidget(self.note)
        self.stats = label("","chip")
        layout.addWidget(self.stats)
        self.grid = QTableWidget(0,3)
        self.grid.setHorizontalHeaderLabels(["Настройка NVIDIA","Сейчас","После применения"])
        self.grid.setEditTriggers(QAbstractItemView.NoEditTriggers)
        self.grid.setSelectionBehavior(QAbstractItemView.SelectRows)
        self.grid.setFocusPolicy(Qt.NoFocus)
        self.grid.verticalHeader().hide()
        self.grid.setShowGrid(False)
        self.grid.setAlternatingRowColors(True)
        self.grid.setStyleSheet("""
            QTableWidget {background:#131d17; alternate-background-color:#19251d;
              color:#d5e0d6; border:1px solid #2c4030; selection-background-color:#32452f;}
            QHeaderView::section {background:#243529;color:#dbecd7;padding:8px;
              border:none;font-weight:600;}
            QTableWidget::item {padding:3px;}
            QScrollBar:vertical {background:#15241a;width:12px;}
            QScrollBar::handle:vertical {background:#587454;min-height:30px;border-radius:4px;}
        """)
        header=self.grid.horizontalHeader()
        header.setDefaultAlignment(Qt.AlignLeft|Qt.AlignVCenter)
        header.setSectionResizeMode(0,QHeaderView.Stretch)
        self.grid.setColumnWidth(1,206)
        self.grid.setColumnWidth(2,206)
        layout.addWidget(self.grid,1)
        self.skip = label("","small")
        self.skip.setWordWrap(True)
        layout.addWidget(self.skip)
        actions = box(row=True)
        layout.addLayout(actions)
        self.apply_btn = button("Применить глобально",lambda:self.write(False),style="primary")
        actions.addWidget(self.apply_btn)
        actions.addWidget(button("Вернуть из копии",lambda:self.write(True)))
        actions.addStretch()
        actions.addWidget(button("Обновить",self.refresh))
        self.close_btn = button("Закрыть",self.accept)
        actions.addWidget(self.close_btn)
        self.mode.currentIndexChanged.connect(self.refresh)
        self.refresh()

    def refresh(self):
        performance = self.mode.currentIndex()==1
        self.note.setText("Пресет повторяет доступные через NVAPI параметры положения «Производительность». "
                          "Отметка ползунка в панели NVIDIA может отличаться." if performance else
                          "Настройки из исходного профиля для всех игр. Привязка OpenGL выбирается по локальной видеокарте. "
                          "Программные профили CS2 и PUBG не меняются.")
        self.grid.setRowCount(0)
        self.apply_btn.setEnabled(False)
        self.skip.setText("")
        try:
            self.rows,self.skipped = gpu.inspect(performance)
            changes = gpu.changes(self.rows)
            self.stats.setText(f"Изменится {len(changes)}     ·     Совпадает {len(self.rows)-len(changes)}"
                               f"     ·     Пропущено {len(self.skipped)}")
            self.skip.setText("Пропущено: "+", ".join(self.skipped) if self.skipped else
                              "Глобальные настройки сохраняются после выхода из CS2. Цвет мониторов управляется отдельно.")
            self.grid.setRowCount(len(self.rows))
            for i,r in enumerate(sorted(self.rows,key=lambda r:r.new==r.old)):
                for j,s in enumerate([gpu.REFERENCE[r.key][0],gpu.describe(r.key,r.old.value),
                                      gpu.describe(r.key,r.new.value)]):
                    item=QTableWidgetItem(s)
                    item.setToolTip(f"{s}  ·  0x{r.key:08X}")
                    if r.new!=r.old and j!=1:
                        item.setForeground(QColor("#b7e681"))
                    self.grid.setItem(i,j,item)
            self.grid.scrollToTop()
            self.apply_btn.setEnabled(bool(changes))
            self.apply_btn.setText("Применить глобально" if changes else "Уже применено")
        except Exception as err:
            logging.exception("Проверка NVIDIA")
            self.stats.setText("Глобальные настройки недоступны")
            self.skip.setText(str(err))

    def write(self,undo):
        try:
            rows,skipped = (gpu.restore_plan(self.base),[]) if undo else (self.rows,self.skipped)
            if not gpu.changes(rows):
                QMessageBox.information(self,"NVIDIA","Профиль уже совпадает.")
                return
            if not confirm(self,rows,skipped,undo=undo):
                return
            if playing():
                raise RuntimeError("Закройте CS2 перед записью профиля 3D.")
            copy = gpu.apply(rows,self.base)
            self.refresh()
            QMessageBox.information(self,"NVIDIA",f"Настройки проверены повторным чтением.\nКопия: {copy}")
        except Exception as err:
            logging.exception("Изменение профиля NVIDIA")
            QMessageBox.warning(self,"NVIDIA",str(err))
            self.refresh()
