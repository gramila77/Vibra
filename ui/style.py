"""Общие элементы интерфейса и палитра."""
from PySide6.QtCore import Qt, QSize, QRectF, QPointF, QVariantAnimation, QEasingCurve
from PySide6.QtGui import QPainter, QPainterPath, QColor, QPen, QPixmap, QIcon
from PySide6.QtWidgets import (QFrame, QLabel, QPushButton, QAbstractButton,
                                 QHBoxLayout, QVBoxLayout)
from core.config import ASSETS

QSS = """
QWidget { color: #eef4ed; font: 14px "Segoe UI"; }
QMainWindow,QDialog, QMenu, QMessageBox {background: #0e1411;}
QToolTip {color:#eef4ed;background:#25342a;border:1px solid #495d4e;padding:5px;}
QFrame#card {background: #17211b; border: 1px solid #2a3a30; border-radius:17px;}
QFrame#locked {background:#171d1b;border:1px solid #28312e;border-radius:17px;}
QLabel#title {font-size:23px; font-weight:700;}
QLabel#heading {font-size:20px; font-weight:700;}
QLabel#name {font-size:17px; font-weight:600;}
QLabel#small {font-size:13px;color:#a6b5ab;}
QLabel#muted {color:#a5b1aa;}
QLabel#lime {font-size:17px;font-weight:600;color:#abe274;}
QLabel#value {font-size:17px;font-weight:600;color:#a4afa8;}
QLabel#chip {font-size:13px;font-weight:600;color:#b1e287;background:#263f2a;border-radius:10px;padding:4px 10px;}
QLabel#notice {color:#f4c278; font-size:13px;}
QPushButton, QComboBox {background:#202c25; color:#e4ede7; border:1px solid #34453a;
 border-radius:10px; padding: 8px 14px; min-height:20px; font-weight:600;}
QPushButton#tab {background:#151f19;color:#afc3b4;border-color:#26372c;}
QPushButton#tab:checked {background:#2b452e;color:#b9ed87;border-color:#598449;}
QPushButton#tab:hover {border-color:#9bca74;}
QPushButton:hover, QComboBox:hover {background:#2b3b31; border-color:#4b6552;}
QPushButton:pressed {background:#19261e;}
QPushButton#primary {background:#99cf63; color:#10200c; border-color:#99cf63;}
QPushButton#primary:hover {background:#afdf7f;}
QPushButton#primary:pressed {background:#81b74e;}
QPushButton#square {padding:8px; min-width:21px;}
QPushButton:disabled,QPushButton#primary:disabled {background:#202a24; color:#718076; border-color:#2b372f;}
QPushButton:focus, QComboBox:focus {border:1px solid #a6db79;}
QSlider { min-height:24px; }
QSlider::groove:horizontal { height:6px; border-radius:3px; background:#34453a;}
QSlider::sub-page:horizontal {background:#91c85f; border-radius:3px;}
QSlider::handle:horizontal {width:16px; height:16px;margin:-6px 0; border-radius:9px;
 background:#bcf28a; border:1px solid #e0ffba;}
QSlider::handle:horizontal:hover,QSlider::handle:horizontal:focus {background:white;}
QSlider::groove:horizontal:disabled {background:#2c3531;}
QSlider::sub-page:horizontal:disabled,QSlider::handle:horizontal:disabled {background:#65736b;border-color:#78857e;}
QMenu, QComboBox QAbstractItemView {background:#1b2820; color:#eef6eb; selection-background-color:#355137; padding:5px;}
QMenu::item {padding:8px 30px 8px 10px;}
QMenu::item:selected {background:#355137;}
QCheckBox {spacing:9px;}
QCheckBox::indicator {width:18px;height:18px;}
QComboBox {min-width:160px;}
"""

def label(text, style=""):
    w = QLabel(text)
    w.setTextFormat(Qt.PlainText)
    w.setObjectName(style)
    return w


def box(parent=None, gap=10, margin=0, row=False):
    b = QHBoxLayout(parent) if row else QVBoxLayout(parent)
    b.setContentsMargins(margin, margin, margin, margin)
    b.setSpacing(gap)
    return b


def symbol(kind, color="#b4c6b8", size=20):
    pix = QPixmap(size*3, size*3)
    pix.fill(Qt.transparent)
    p = QPainter(pix)
    p.setRenderHint(QPainter.Antialiasing)
    p.scale(size*3/24, size*3/24)
    p.setPen(QPen(QColor(color), 1.8, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    line = lambda a,b,c,d: p.drawLine(QPointF(a,b),QPointF(c,d))
    if kind == "monitor":
        p.drawRoundedRect(QRectF(2,3.5,20,13.5),2,2)
        line(12,17,12,21)
        line(8,21,16,21)
    elif kind == "lock":
        p.drawRoundedRect(QRectF(4.5,10,15,11),2,2)
        p.drawArc(QRectF(8,3,8,9),0,180*16)
        line(8,7.5,8,10)
        line(16,7.5,16,10)
        line(12,14,12,17)
    elif kind == "tune":
        for y,x in [(5,8),(12,16),(19,10)]:
            line(2,y,x-2.5,y)
            p.drawEllipse(QPointF(x,y),2.3,2.3)
            line(x+2.5,y,22,y)
    elif kind == "aim":
        p.drawEllipse(QPointF(12,12),8,8)
        for i,j in [(1,0),(-1,0),(0,1),(0,-1)]:
            line(12+i*6,12+j*6,12+i*11,12+j*11)
        p.drawPoint(12,12)
    elif kind == "back":
        p.drawArc(QRectF(4,4,16,16), -135*16, 286*16)
        line(3,3,3,9)
        line(3,9,9,9)
    elif kind == "windows":
        for x in (3,13):
            for y in (3,13):
                p.fillRect(x,y,8,8,QColor(color))
    elif kind == "more":
        for x in (4,12,20):
            p.drawEllipse(QPointF(x,12),1,1)
    p.end()
    pix.setDevicePixelRatio(3)
    return pix


def button(text, fn, kind="", style=""):
    w = QPushButton(text)
    w.setObjectName(style)
    w.setCursor(Qt.PointingHandCursor)
    if kind:
        w.setIcon(QIcon(symbol(kind,"#11230b" if style=="primary" else "#cad8ce")))
        w.setIconSize(QSize(19,19))
    w.clicked.connect(lambda: fn())
    return w


class Switch(QAbstractButton):
    def __init__(self, name, checked, big=False):
        super().__init__()
        self.setAccessibleName(name)
        self.setCheckable(True)
        self.setChecked(checked)
        self.position = float(checked)
        self.motion = QVariantAnimation(self,duration=165)
        self.motion.setEasingCurve(QEasingCurve.OutCubic)
        self.motion.valueChanged.connect(self.move_knob)
        self.toggled.connect(self.slide)
        self.setFixedSize(66,38) if big else self.setFixedSize(46,27)
        self.setCursor(Qt.PointingHandCursor)

    def slide(self,on):
        self.motion.stop()
        self.motion.setStartValue(self.position)
        self.motion.setEndValue(float(on))
        self.motion.start()

    def move_knob(self,x):
        self.position = x
        self.update()

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        r = self.height()/2
        p.setPen(QPen(QColor("#eefbe3"),1) if self.hasFocus() else Qt.NoPen)
        p.setBrush(QColor("#a1d86a" if self.isChecked() else "#44534a"))
        p.drawRoundedRect(QRectF(self.rect()).adjusted(1,1,-1,-1),r-1,r-1)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#152510" if self.isChecked() else "#dae4de"))
        p.drawEllipse(QPointF(r+(self.width()-2*r)*self.position,r),r-5,r-5)
        p.end()


class Hero(QFrame):
    def __init__(self):
        super().__init__()
        self.pic = QPixmap(str(ASSETS/"curves.png"))
        self.setMinimumHeight(106)

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing)
        painter.setRenderHint(QPainter.SmoothPixmapTransform)
        path = QPainterPath()
        path.addRoundedRect(QRectF(self.rect()).adjusted(.5,.5,-.5,-.5),17,17)
        painter.setClipPath(path)
        painter.drawPixmap(self.rect(),self.pic)
        painter.setPen(QColor("#39563c"))
        painter.drawPath(path)
        painter.end()
