"""Тесты DRS без изменения системного профиля."""
from pathlib import Path
import tempfile
import unittest

from core import global_profile as g
from core.drs import State


class Driver:
    def __init__(self):
        self.data = {k:State(v,True) for k,(_,v) in g.REFERENCE.items()}
        self.data[g.GPU] = State("id,local",True)
        self.cards = ["autosel","id,local"]
        self.saves = 0
        self.fail = False

    def __enter__(self):
        self.staged = self.data.copy()
        return self

    def __exit__(self,*args):
        self.staged = None

    def read(self,key):
        return self.staged.get(key)

    def options(self,key):
        return None, self.cards if key==g.GPU else ["none"]

    def write(self,key,state):
        self.staged[key] = state

    def commit(self):
        self.saves += 1
        self.data = self.staged.copy()
        if self.fail:
            self.fail = False
            raise RuntimeError("Ошибка после сохранения")


class GlobalTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.driver = Driver()
        self.factory = lambda:self.driver

    def test_exact(self):
        rows,skipped = g.inspect(False,self.factory)
        self.assertEqual(len(rows),52)
        self.assertEqual(skipped,[])
        self.assertFalse(g.apply(rows,self.folder,self.factory))
        self.assertEqual(self.driver.saves,0)

    def test_save_undo(self):
        original = self.driver.data.copy()
        rows,_ = g.inspect(True,self.factory)
        self.assertEqual(len(g.changes(rows)),3)
        path = g.apply(rows,self.folder,self.factory)
        self.assertNotIn("id,local",path.read_text())
        self.assertFalse(g.changes(g.inspect(True,self.factory)[0]))
        undo = g.restore_plan(self.folder,self.factory)
        g.apply(undo,self.folder,self.factory)
        self.assertEqual(self.driver.data,original)
        self.assertEqual(self.driver.saves,2)

    def test_inherited(self):
        self.driver.data[0x1057EB71] = State(5,False)
        g.apply(g.inspect(False,self.factory)[0],self.folder,self.factory)
        g.apply(g.restore_plan(self.folder,self.factory),self.folder,self.factory)
        self.assertEqual(self.driver.data[0x1057EB71],State(5,False))

    def test_unavailable(self):
        self.driver.cards.append("id,second")
        self.driver.data.pop(0x10835002)
        rows,skipped = g.inspect(False,self.factory)
        self.assertEqual(len(skipped),2)
        self.assertFalse(any(r.key==g.GPU for r in rows))

    def test_drift(self):
        rows,_ = g.inspect(True,self.factory)
        self.driver.data[0x00CE2691] = State(0,True)
        with self.assertRaises(RuntimeError):
            g.apply(rows,self.folder,self.factory)
        self.assertEqual(self.driver.saves,0)
        self.assertFalse(list((self.folder/"NVIDIA").glob("*.json")))

    def test_failed_save(self):
        self.driver.fail = True
        old = self.driver.data.copy()
        with self.assertRaises(RuntimeError):
            g.apply(g.inspect(True,self.factory)[0],self.folder,self.factory)
        self.assertEqual(self.driver.data,old)

    def test_undo_conflict(self):
        g.apply(g.inspect(True,self.factory)[0],self.folder,self.factory)
        self.driver.data[0x00CE2691] = State(10,True)
        with self.assertRaises(RuntimeError):
            g.restore_plan(self.folder,self.factory)
