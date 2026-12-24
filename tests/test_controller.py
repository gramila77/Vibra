"""Тесты используют временные файлы и фиктивный драйвер."""
import ctypes as C
from dataclasses import replace
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch, Mock

from core import profiles, monitor_watcher as processes
from core.config import DEFAULTS, save, load
from core.nvidia_controller import Nvidia, Screen, resolve, Level, eligible

A = Screen("MONITOR#ABC1234#001", "DISPLAY2", "ABC1234", True, 512)
B = Screen("MONITOR#XYZ9876#002", "DISPLAY1", "XYZ9876", False, 8192)


class Fake:
    def __init__(self):
        self.values = {A:60,B:80}
        self.writes = []

    def screens(self):
        return [B,A]

    def read(self,s):
        return Level(0,self.values[s],0,100,50)

    def set(self,s,v):
        self.writes.append((s,v))
        self.values[s] = v


class Tests(unittest.TestCase):
    def test_process_name(self):
        def lookup(name):
            def step(h,p):
                p._obj.name = name
                return 1
            def end(h,p):
                C.set_last_error(18)
                return 0
            with patch.multiple(processes,snapshot=lambda *args:1,first=step,advance=end,close=lambda h:1):
                return processes.playing()
        self.assertTrue(lookup("CS2.EXE"))
        self.assertFalse(lookup("cs2.exe.bak"))
        self.assertFalse(lookup("mycs2.exe"))

    def test_identity(self):
        self.assertEqual(resolve([B,A],DEFAULTS),A)
        self.assertIsNone(resolve([B,A],dict(DEFAULTS,aoc_port=B.port)))
        self.assertIsNone(resolve([replace(A,primary=False)],DEFAULTS))
        self.assertIsNone(resolve([A],dict(DEFAULTS,aoc_id="old")))
        self.assertIsNone(resolve([A,A],DEFAULTS))

    def test_driver_lock(self):
        for screen in [B,replace(B,port=0),replace(A,key=B.key)]:
            self.assertFalse(eligible(screen))
            with self.assertRaises(RuntimeError):
                Nvidia.set(None,screen,100)

    def test_scale(self):
        l = Level(0,20,-100,100,0)
        self.assertEqual((l.percent,l.at(60),l.at(0),l.at(100)),(60,20,-100,100))
        with self.assertRaises(ValueError):
            l.at(101)

    def test_auto(self):
        w = processes.Watcher()
        n = Fake()
        for state in [False,True,True,False,False]:
            w.sync(n,A,w.choose(state,True),DEFAULTS,lambda v:None)
        self.assertEqual(n.writes,[(A,100),(A,60)])
        self.assertEqual(n.values[B],80)

    def test_manual(self):
        w = processes.Watcher()
        self.assertIsNone(w.choose(False,False))
        w.manual = True
        self.assertTrue(w.choose(False,False))
        self.assertIsNone(w.choose(True,False))
        self.assertTrue(w.choose(True,True))
        w.manual = False
        self.assertFalse(w.choose(True,True))
        self.assertFalse(w.choose(False,True))
        self.assertTrue(w.choose(True,True))

    def test_failed_journal(self):
        n = Fake()
        with self.assertRaises(OSError):
            processes.Watcher().sync(n,A,True,DEFAULTS,Mock(side_effect=OSError()))
        self.assertFalse(n.writes)

    def test_ui(self):
        from PySide6.QtWidgets import QApplication
        from ui.main_window import Window
        app = QApplication.instance() or QApplication(["test","-platform","offscreen"])
        with tempfile.TemporaryDirectory() as d, patch("ui.main_window.FILE",Path(d)/"config.json"), \
                patch("ui.main_window.playing") as state:
            state.return_value = False
            ui = Window(dict(DEFAULTS),False)
            ui.driver = Fake()
            ui.tick()
            self.assertFalse(ui.lock_slider.isEnabled())
            self.assertEqual(ui.lock_slider.value(),80)
            ui.apply.click()
            self.assertEqual(ui.driver.values[A],100)
            ui.reset.click()
            self.assertEqual(ui.driver.values[A],60)
            state.return_value = True
            ui.tick()
            self.assertEqual(ui.driver.values[A],100)
            self.assertIn("профиль применён",ui.status.text())
            ui.desk_slider.setValue(64)
            state.return_value = False
            ui.tick()
            self.assertEqual(ui.driver.values,{A:64,B:80})
            self.assertEqual(load(Path(d)/"config.json",{})["desktop"],64)
            ui.deleteLater()

    def test_profile(self):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            video = folder/profiles.VIDEO
            machine = folder/profiles.MACHINE
            old = b'"setting.r_low_latency" "0"\r\n"setting.custom" "88"\r\n'
            video.write_bytes(old)
            machine.write_bytes(b'\t"fps_max"\t"400"\r\n')
            changes,missing = profiles.plan(folder,0,False)
            self.assertIn("setting.shaderquality",missing)
            with self.assertRaises(ValueError):
                profiles.commit(folder,changes,folder,lambda:True)
            profiles.commit(folder,changes,folder,lambda:False)
            self.assertEqual(video.read_bytes(),old.replace(b'"0"',b'"2"'))
            profiles.commit(folder,profiles.undo_plan(folder,folder),folder,lambda:False)
            self.assertEqual(video.read_bytes(),old)
            self.assertEqual(machine.read_bytes(),b'\t"fps_max"\t"400"\r\n')

    def test_autoexec(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d)/"autoexec.cfg"
            path.write_bytes(b'echo existing')
            for i in range(2):
                profiles.autoexec(path,Path(d),lambda:False)
            self.assertEqual(path.read_bytes().count(b"fps_max 0"),1)
            self.assertEqual(next((Path(d)/"autoexec").glob("*.cfg")).read_bytes(),b'echo existing')
