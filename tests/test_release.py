"""Проверки восстановления, перезапуска, автозагрузки и отказов оборудования."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch, MagicMock

from PySide6.QtWidgets import QApplication
from core import config, profiles
from ui.main_window import Window
from test_controller import A, B, Fake


class ReleaseTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication(["tests","-platform","offscreen"])

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.file = self.root / "config.json"
        for name,value in (("core.config.FILE",self.file),("ui.main_window.FILE",self.file),
                           ("ui.main_window.playing",lambda: False),("ui.main_window.startup",lambda:False)):
            p = patch(name,value)
            p.start()
            self.addCleanup(p.stop)

    def window(self,**kwargs):
        w = Window(dict(config.DEFAULTS,**kwargs),False)
        w.driver = Fake()
        self.addCleanup(w.deleteLater)
        return w

    def test_detached_secondary(self):
        w = self.window(return_pending=True)
        w.driver.values[A] = 100
        read = w.driver.read
        def disconnected(screen):
            if screen == B:
                raise RuntimeError("Display removed")
            return read(screen)
        w.driver.read = disconnected
        w.tick()
        self.assertEqual(w.driver.writes,[(A,60)])
        self.assertFalse(w.data["return_pending"])

    def test_manual_exit_and_recovery(self):
        w = self.window(auto=False)
        w.tick()
        w.manual(True)
        self.assertTrue(config.settings()["return_pending"])
        w.restore()
        self.assertFalse(config.settings()["return_pending"])
        self.assertEqual(w.driver.values,{A:60,B:80})
        w = self.window(auto=False,return_pending=True)
        w.driver.values[A] = 100
        w.tick()
        self.assertEqual(w.driver.values[A],60)

    def test_disabled_auto(self):
        w = self.window(auto=False)
        w.driver.values[A] = 72
        w.tick()
        self.assertFalse(w.driver.writes)
        w.auto.click()
        self.assertEqual(w.driver.writes,[(A,60)])
        self.assertTrue(config.settings()["auto"])

    def test_locked_config(self):
        w = self.window()
        w.tick()
        with patch.object(w,"persist",side_effect=PermissionError("read-only")):
            w.game_slider.setValue(88)
            self.assertEqual(w.game_slider.value(),100)
            w.manual(True)
            self.assertFalse(w.driver.writes)

    def test_settings_validation(self):
        config.save(self.file,{"locked_last":"bad"})
        self.assertIsNone(config.settings()["locked_last"])
        for bad in ({"cs2":True},{"desktop":-1},{"aoc_port":1<<32},{"auto":1},[]):
            config.save(self.file,bad)
            with self.assertRaises(ValueError):
                config.settings()

    def test_startup(self):
        with patch.object(config,"winreg",MagicMock()) as reg:
            config.startup(True)
            call = reg.SetValueEx.call_args.args
            self.assertTrue(call[-1].endswith(" --tray"))
            reg.QueryValueEx.return_value = (call[-1],reg.REG_SZ)
            self.assertTrue(config.startup())
            config.startup(False)
            self.assertEqual(reg.DeleteValue.call_args.args[-1],call[1])

    def test_bad_autoexec_block(self):
        path = self.root / "autoexec.cfg"
        profiles.autoexec(path,self.root,lambda:False)
        changed = path.read_bytes().replace(b"fps_max 0",b"fps_max 250")
        path.write_bytes(changed)
        with self.assertRaises(ValueError):
            profiles.autoexec(path,self.root,lambda:False)
        self.assertEqual(path.read_bytes(),changed)

    def test_failed_second_file_preserves_last_good_backup(self):
        v,m = profiles.VIDEO,profiles.MACHINE
        (self.root/v).write_bytes(b"one")
        (self.root/m).write_bytes(b"changed by game")
        profiles.commit(self.root,{v:(b"one",b"two")},self.root,lambda:False)
        with self.assertRaises(RuntimeError):
            profiles.commit(self.root,{v:(b"two",b"three"),m:(b"unexpected",b"four")},self.root,lambda:False)
        self.assertEqual((self.root/v).read_bytes(),b"two")
        self.assertEqual((self.root/m).read_bytes(),b"changed by game")
        self.assertEqual(profiles.undo_plan(self.root,self.root),{v:(b"two",b"one")})

    def test_reference_presets(self):
        for i in (0,1):
            for name,fields in profiles.profile(i,True).items():
                content = b"\r\n".join(f'"{k}"\t"{v}"'.encode() for k,v in fields.items())
                (self.root/name).write_bytes(content)
            self.assertEqual(profiles.plan(self.root,i,True),({},[]))
            delta,missing = profiles.plan(self.root,1-i,False)
            self.assertFalse(missing)
            self.assertEqual(len(delta),2)
            width = profiles.PRESETS[i][1]
            self.assertIn(f'"setting.defaultres"\t"{width}"'.encode(),delta[profiles.VIDEO][1])

    def test_damaged_backup(self):
        name = profiles.VIDEO
        path = self.root/name
        path.write_bytes(b"old")
        backup = profiles.commit(self.root,{name:(b"old",b"new")},self.root,lambda:False)
        (backup/name).write_bytes(b"corrupt")
        with self.assertRaises(ValueError):
            profiles.undo_plan(self.root,self.root)
        self.assertEqual(path.read_bytes(),b"new")

    def test_legacy_backup(self):
        name = profiles.VIDEO
        backup = profiles.backups(self.root,self.root)/"20261001"
        config.save(backup/"files.json",[name])
        (backup/name).write_bytes(b"old")
        (self.root/name).write_bytes(b"new")
        self.assertEqual(profiles.undo_plan(self.root,self.root),{name:(b"new",b"old")})
