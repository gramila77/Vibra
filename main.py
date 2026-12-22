"""Точка входа для исходного кода и автономной сборки."""
import logging
from logging.handlers import RotatingFileHandler
import sys
from PySide6.QtWidgets import QApplication, QMessageBox
from PySide6.QtGui import QIcon
from PySide6.QtCore import QLockFile
from core.config import ASSETS, BASE, FILE, DEFAULTS, location, settings
from ui.main_window import Window, TITLE
from ui.style import QSS


def main():
    test = "--self-test" in sys.argv
    if test:
        import os
        os.environ["QT_QPA_PLATFORM"] = "offscreen"
    app = QApplication(sys.argv)
    app.setApplicationName(TITLE)
    app.setWindowIcon(QIcon(str(ASSETS/"icon.ico")))
    app.setStyle("Fusion")
    app.setStyleSheet(QSS)
    app.setQuitOnLastWindowClosed(False)
    if test:
        # Проверяем упакованные ресурсы без записи конфигурации и обращения к драйверу.
        from PySide6.QtGui import QPixmap
        from core.monitor_watcher import playing
        from core.drs import Setting, C
        window = Window(dict(DEFAULTS),poll=False)
        pixels = window.grab()
        return int(pixels.isNull() or app.windowIcon().pixmap(32,32).isNull()
                   or any(QPixmap(str(ASSETS/name)).isNull() for name in ("shield.png","curves.png"))
                   or C.sizeof(Setting)!=12320 or not isinstance(playing(),bool)
                   or window.lock_slider.isEnabled())
    try:
        BASE.mkdir(exist_ok=True,parents=True)
        lock = QLockFile(str(BASE/"app.lock"))
        lock.setStaleLockTime(0)
        if not lock.tryLock(0):
            QMessageBox.information(None,TITLE,"Приложение уже работает. Откройте его из трея.")
            return 0
        data = settings()
        logs = location(data["logs"])
        logs.mkdir(exist_ok=True,parents=True)
        logging.basicConfig(level=logging.INFO,format="%(asctime)s %(levelname)s %(message)s",
            handlers=[RotatingFileHandler(logs/"app.log",maxBytes=512000,backupCount=3,encoding="utf-8")])
        logging.info("Запуск")
        window = Window(data)
        app.aboutToQuit.connect(window.restore)
        if "--tray" not in sys.argv or not window.tray:
            window.show()
        code = app.exec()
        if window.driver:
            window.driver.close()
        lock.unlock()
        return code
    except Exception as error:
        logging.exception("Ошибка запуска")
        QMessageBox.critical(None,TITLE,f"Ошибка запуска: {error}\nПроверьте настройки в {FILE}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
