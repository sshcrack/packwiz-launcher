"""python3 -m unittest test_make_installer.py — uses out/modpack-installer.exe for the icon tests when it is there."""
import importlib.util
import json
import pathlib
import plistlib
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

HERE = pathlib.Path(__file__).parent
spec = importlib.util.spec_from_file_location("make_installer", HERE / "make-installer.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

EXE = HERE / "out/modpack-installer.exe"
MAC = HERE / "out/modpack-installer-macos.zip"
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
            self.make(b"#!/bin/sh")
        for bad in ("x", {"pictures": "a.jpg"}, {"pictures": ["a.gif"]}, {"accent": "red"}, {"layout": "x"}, {"font": 1}, {"pictures": ["missing.jpg"]}):
            with self.assertRaises(m.Problem, msg=bad):
                self.make(look=bad)

    def test_art_comes_along(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = pathlib.Path(folder)
            (folder / "a.jpg").write_bytes(b"AAA")
            (folder / "b.png").write_bytes(b"BB")
            look = {"pictures": ["a.jpg", "https://example.com/c.jpg", "a.jpg"], "lettering": "b.png", "accent": "#fff"}
            config = json.dumps({**GOOD, "look": look}).encode()
            for program in (b"MZ program", b"\x7fELF program"):
                out = m.make(program, config, folder=folder)
                self.assertTrue(out.startswith(program + b"AAABB{"))
                self.assertIn(b'"files":[["a.jpg",3],["b.png",2]]', out)
                self.assertEqual(m.make(out, config, replace=True, folder=folder), out)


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


@unittest.skipUnless(MAC.exists(), "not built")
class Mac(unittest.TestCase):
    def test_signature_fits(self):
        ico = (HERE / "src-tauri/icons/icon.ico").read_bytes()
        config = json.dumps({**GOOD, "name": "A/B: Füchse"}).encode()
        out = m.make(MAC.read_bytes(), config, ico)
        self.assertEqual(m.make(out, config, ico, replace=True), out)
        with self.assertRaises(m.Problem):
            m.make(out, config)
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder, "a.zip")
            path.write_bytes(out)
            with zipfile.ZipFile(path) as archive:
                info = plistlib.loads(archive.read("A_B_ Füchse Installer.app/Contents/Info.plist"))
                self.assertEqual(info["CFBundleName"], "A/B: Füchse Installer")
            if sys.platform == "darwin":
                subprocess.run(["ditto", "-x", "-k", path, folder], check=True)
                app = next(pathlib.Path(folder).glob("*.app"))
                subprocess.run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", app], check=True)
                with open(app / "Contents/Resources/pack", "ab") as pack:
                    pack.write(b"x")
                self.assertNotEqual(subprocess.run(["codesign", "--verify", app], capture_output=True).returncode, 0)


if __name__ == "__main__":
    unittest.main()
