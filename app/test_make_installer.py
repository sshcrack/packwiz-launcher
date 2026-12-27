"""python3 -m unittest test_make_installer.py — uses out/modpack-installer.exe for the icon tests when it is there."""
import importlib.util
import json
import pathlib
import struct
import unittest

HERE = pathlib.Path(__file__).parent
spec = importlib.util.spec_from_file_location("make_installer", HERE / "make-installer.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

EXE = HERE / "out/modpack-installer.exe"
GOOD = {"name": "Füchse", "packwiz_url": "https://example.com/pack.toml", "memory_mb": 6144}


class Config(unittest.TestCase):
    def make(self, exe=b"MZ program", replace=False, **config):
        return m.make(exe, json.dumps({**GOOD, **config}).encode(), replace=replace)

    def test_appends(self):
        out = self.make()
        length = struct.unpack("<Q", out[-8:])[0]
        self.assertEqual(json.loads(out[-8 - length : -8]), GOOD)
        self.assertEqual(out[: -8 - length], b"MZ program")

    def test_replaces_only_when_told(self):
        out = self.make()
        with self.assertRaises(m.Problem):
            self.make(out)
        self.assertEqual(self.make(out, replace=True, name="B"), self.make(name="B"))

    def test_refuses(self):
        for bad in ({"name": ""}, {"name": 3}, {"packwiz_url": "C:/x"}, {"memory_mb": "4096"}, {"memory_mb": True}, {"theme": "red"}):
            with self.assertRaises(m.Problem, msg=bad):
                self.make(**bad)
        for bad in (b"", b"[]", b"{"):
            with self.assertRaises(m.Problem):
                m.make(b"MZ", bad)
        with self.assertRaises(m.Problem):
            self.make(b"\x7fELF")


@unittest.skipUnless(EXE.exists(), "not built")
class Icon(unittest.TestCase):
    def test_new_icon_and_everything_else_stays(self):
        old = EXE.read_bytes()
        ico = (HERE / "src-tauri/icons/icon.ico").read_bytes()
        one = ico[:4] + b"\1\0" + ico[6:18] + struct.pack("<I", 22) + m.read_icon(ico)[0][1]
        new = m.set_icon(old, one)
        before, after = m.Exe(old).resources(), m.Exe(new).resources()
        self.assertEqual([icon[0] for icon in after[3][1].values()], [m.read_icon(one)[0][1]])
        self.assertEqual(len(after[3]), 1)
        self.assertEqual(after[14].keys(), before[14].keys())
        for kind in before.keys() - {3, 14}:
            self.assertEqual(after[kind], before[kind])
        # Twice is fine as well
        self.assertEqual(m.Exe(m.set_icon(new, one)).resources(), after)

    def test_bad_icons(self):
        for bad in (b"", b"\x89PNG....", b"\0\0\1\0\1\0" + bytes(16)[:4], b"\0\0\1\0\0\0"):
            with self.assertRaises(m.Problem):
                m.read_icon(bad)


if __name__ == "__main__":
    unittest.main()
