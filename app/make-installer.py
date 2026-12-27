#!/usr/bin/env python3
"""Makes the installer of one modpack: puts the pack's config, its art and if given its icon into the launcher.

make-installer.py [--replace] <launcher> <config.json> [<icon.ico>] <out>

The launcher is modpack-installer.exe for Windows, modpack-installer-linux for Linux or modpack-installer-macos.zip for the
Mac; the finished installer is of the same kind. Files the config names are looked up beside it.

Runs anywhere with Python 3.9 and nothing else. Files, JSON and the JSON's length as u64 little endian go to the end of the
program, or on the Mac into a file of the application, whose signature is brought up to date.
"""
import argparse
import hashlib
import io
import json
import pathlib
import plistlib
import re
import struct
import sys
import zipfile
from urllib.parse import urlsplit

RT_ICON, RT_GROUP_ICON = 3, 14
TEXTS = ("name", "packwiz_url", "author", "description", "logo_url", "base_pack_url", "theme", "background", "instance_id")
LOOK_FILE, LOOK_FILES, LOOK_COLOURS = ("lettering", "font"), ("pictures", "video"), ("accent", "button", "text", "ground")
LAYOUTS = ("edge", "foot", "center")
ENDINGS = {
    "pictures": (".jpg", ".jpeg", ".png", ".webp"),
    "lettering": (".png", ".webp"),
    "video": (".mp4", ".webm"),
    "font": (".woff2", ".woff", ".ttf", ".otf"),
}
MAX_FILE = 32 * 1024 * 1024  # the installer itself refuses more


class Problem(Exception):
    pass


def is_address(text):
    url = urlsplit(text.strip())
    return url.scheme in ("http", "https") and bool(url.netloc)


def check_look(look):
    """The names of the files the look needs"""
    if not isinstance(look, dict):
        raise Problem("look must be an object.")
    names = []
    for key, value in look.items():
        if key in LOOK_FILES:
            if not isinstance(value, list) or not all(isinstance(name, str) and name for name in value):
                raise Problem(f"look.{key} must be a list of files or addresses.")
        elif key not in LOOK_FILE + LOOK_COLOURS + ("layout", "style", "note"):
            print(f"Note: the installer does not know look.{key} and ignores it.", file=sys.stderr)
            continue
        elif not isinstance(value, str):
            raise Problem(f"look.{key} must be a text.")
        if key in LOOK_COLOURS and value and not re.fullmatch("#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})", value):
            raise Problem(f"look.{key} must be a colour like #73dbb3.")
        if key in ENDINGS:
            for name in value if isinstance(value, list) else [value] if value else []:
                if not is_address(name):
                    if not name.lower().endswith(ENDINGS[key]):
                        raise Problem(f"look.{key}: {name} is not one of {', '.join(ENDINGS[key])}.")
                    names.append(name)
    if look.get("style", "") not in ("", "pixel"):
        raise Problem('look.style can only be "pixel", or left out.')
    if look.get("layout", "edge") not in LAYOUTS:
        raise Problem(f"look.layout must be one of {', '.join(LAYOUTS)}.")
    return list(dict.fromkeys(names))


def check_config(raw, folder=None):
    """What is appended: the files the config names, the config, its length."""
    try:
        config = json.loads(raw)
    except ValueError as e:
        raise Problem(f"The config is not valid JSON: {e}")
    if not isinstance(config, dict):
        raise Problem("The config must be a JSON object.")
    for key in config:
        if key not in TEXTS + ("memory_mb", "look"):
            print(f"Note: the installer does not know {key!r} and ignores it.", file=sys.stderr)
    for key in TEXTS:
        if key in config and not isinstance(config[key], str):
            raise Problem(f"{key} must be a text.")
    for key in ("name", "packwiz_url"):
        if not config.get(key, "").strip():
            raise Problem(f"{key} is missing.")
    for key in ("packwiz_url", "logo_url", "base_pack_url"):
        if config.get(key) and not is_address(config[key]):
            raise Problem(f"{key} must be an http(s) address.")
    if config.get("theme", "dark") not in ("dark", "light", ""):
        raise Problem("theme must be dark or light.")
    memory = config.get("memory_mb", 512)
    if type(memory) is not int or not 512 <= memory <= 1024 * 1024:
        raise Problem("memory_mb must be a whole number, at least 512.")
    config.pop("files", None)
    contents = []
    for name in check_look(config["look"]) if "look" in config else []:
        try:
            contents.append((folder or pathlib.Path()).joinpath(name).read_bytes())
        except OSError as e:
            raise Problem(f"{name} cannot be read: {e.strerror}")
        if len(contents[-1]) > MAX_FILE:
            raise Problem(f"{name} is larger than {MAX_FILE // 1024 // 1024} MB.")
        config.setdefault("files", []).append([name, len(contents[-1])])
    text = json.dumps(config, ensure_ascii=False, separators=(",", ":")).encode()
    return b"".join(contents) + text + struct.pack("<Q", len(text))


def config_start(exe):
    """Where the appended config, or its first file, begins; None without one."""
    if len(exe) < 8:
        return None
    length = struct.unpack("<Q", exe[-8:])[0]
    if not 0 < length <= len(exe) - 8:
        return None
    try:
        found = json.loads(exe[-8 - length : -8])
    except ValueError:
        return None
    if not isinstance(found, dict):
        return None
    return len(exe) - 8 - length - sum(size for _, size in found.get("files", []))


def align(n, to):
    return (n + to - 1) // to * to


def read_icon(ico):
    """The pictures of an ico file as (entry without its last field, data)."""
    if len(ico) < 6 or ico[:4] != b"\0\0\1\0":
        raise Problem("The icon is not an .ico file.")
    pictures = []
    for i in range(struct.unpack_from("<H", ico, 4)[0]):
        entry = ico[6 + i * 16 : 22 + i * 16]
        if len(entry) < 16:
            raise Problem("The icon file is damaged.")
        size, start = struct.unpack_from("<II", entry, 8)
        if start + size > len(ico):
            raise Problem("The icon file is damaged.")
        pictures.append((entry[:12], ico[start : start + size]))
    if not pictures:
        raise Problem("The icon file is empty.")
    return pictures


class Exe:
    """The few parts of a 64 bit Windows program that matter for its resources."""

    def __init__(self, data):
        self.data = bytearray(data)
        if data[:2] != b"MZ" or len(data) < 64:
            raise Problem("The launcher is not a Windows program.")
        pe = struct.unpack_from("<I", data, 60)[0]
        self.count_at, self.optional = pe + 6, pe + 24
        if data[pe : pe + 4] != b"PE\0\0" or self.u16(self.optional) != 0x20B:
            raise Problem("The launcher is not a 64 bit Windows program.")
        self.section_align, self.file_align = self.u32(self.optional + 32), self.u32(self.optional + 36)
        self.table = self.optional + self.u16(pe + 20)
        self.resource_dir = self.optional + 112 + 2 * 8
        if self.u32(self.optional + 112 + 4 * 8):
            raise Problem("The launcher is signed; changing its icon would break the signature.")
        # (virtual size, virtual address, raw size, raw address)
        self.sections = [struct.unpack_from("<4I", data, self.table + i * 40 + 8) for i in range(self.u16(self.count_at))]

    def u16(self, at):
        return struct.unpack_from("<H", self.data, at)[0]

    def u32(self, at):
        return struct.unpack_from("<I", self.data, at)[0]

    def put32(self, at, value):
        struct.pack_into("<I", self.data, at, value)

    def offset(self, address):
        for virtual_size, virtual, raw_size, raw in self.sections:
            if virtual <= address < virtual + max(virtual_size, raw_size):
                return raw + address - virtual
        raise Problem("The resources of the launcher are damaged.")

    def resources(self):
        """Tree of dicts: type → name → language → (data, code page). Names are ints or str."""
        root = self.offset(self.u32(self.resource_dir))

        def read(at, depth):
            tree = {}
            for i in range(self.u16(at + 12) + self.u16(at + 14)):
                name, child = struct.unpack_from("<II", self.data, at + 16 + i * 8)
                if name >> 31:
                    text = root + (name & 0x7FFFFFFF)
                    name = self.data[text + 2 : text + 2 + self.u16(text) * 2].decode("utf-16-le")
                if child >> 31 and depth < 3:
                    tree[name] = read(root + (child & 0x7FFFFFFF), depth + 1)
                else:
                    address, size, page = struct.unpack_from("<3I", self.data, root + child)
                    start = self.offset(address)
                    tree[name] = (bytes(self.data[start : start + size]), page)
            return tree

        return read(root, 0) if self.u32(self.resource_dir) else {}

    def add_resources(self, tree):
        """Writes the tree as a new last section. The old one stays as unused bytes."""
        header = self.table + len(self.sections) * 40
        room = min(self.u32(self.optional + 60), min(raw for _, _, _, raw in self.sections if raw))
        if header + 40 > room or any(self.data[header : header + 40]):
            raise Problem("The launcher has no room for another section.")
        address = align(max(virtual + max(size, raw_size) for size, virtual, raw_size, _ in self.sections), self.section_align)
        content = pack_resources(tree, address)
        self.data += bytes(align(len(self.data), self.file_align) - len(self.data))
        start, raw_size = len(self.data), align(len(content), self.file_align)
        self.data += content + bytes(raw_size - len(content))
        self.data[header : header + 40] = struct.pack("<8s6I2HI", b".rsrc2", len(content), address, raw_size, start, 0, 0, 0, 0, 0x40000040)
        struct.pack_into("<H", self.data, self.count_at, len(self.sections) + 1)
        self.put32(self.resource_dir, address)
        self.put32(self.resource_dir + 4, len(content))
        self.put32(self.optional + 8, self.u32(self.optional + 8) + raw_size)
        self.put32(self.optional + 56, align(address + len(content), self.section_align))
        self.put32(self.optional + 64, 0)  # checksum: only drivers need one


def pack_resources(tree, address):
    def order(tree):
        # Windows searches by halves: names first, then numbers, each sorted
        return sorted(tree.items(), key=lambda item: (isinstance(item[0], int), item[0]))

    tables, strings, leaves = [], {}, []

    def collect(tree):
        tables.append(tree)
        for name, child in order(tree):
            if isinstance(name, str):
                strings.setdefault(name, None)
            collect(child) if isinstance(child, dict) else leaves.append(child)

    collect(tree)
    at, table_at = 0, {}
    for table in tables:
        table_at[id(table)] = at
        at += 16 + 8 * len(table)
    leaf_at = {}
    for leaf in leaves:
        leaf_at[id(leaf)] = at
        at += 16
    for name in strings:
        strings[name] = at
        at += 2 + len(name.encode("utf-16-le"))
    data_at = {}
    for leaf in leaves:
        at = align(at, 8)
        data_at[id(leaf)] = at
        at += len(leaf[0])

    out = bytearray(at)
    for table in tables:
        start, named = table_at[id(table)], sum(isinstance(name, str) for name in table)
        struct.pack_into("<HH", out, start + 12, named, len(table) - named)
        for i, (name, child) in enumerate(order(table)):
            name = strings[name] | 1 << 31 if isinstance(name, str) else name
            child = table_at[id(child)] | 1 << 31 if isinstance(child, dict) else leaf_at[id(child)]
            struct.pack_into("<II", out, start + 16 + i * 8, name, child)
    for name, start in strings.items():
        text = name.encode("utf-16-le")
        out[start : start + 2 + len(text)] = struct.pack("<H", len(text) // 2) + text
    for leaf in leaves:
        struct.pack_into("<4I", out, leaf_at[id(leaf)], address + data_at[id(leaf)], len(leaf[0]), leaf[1], 0)
        out[data_at[id(leaf)] : data_at[id(leaf)] + len(leaf[0])] = leaf[0]
    return bytes(out)


def set_icon(data, ico):
    exe, pictures = Exe(data), read_icon(ico)
    tree = exe.resources()
    groups = tree.get(RT_GROUP_ICON) or {32512: {1033: None}}
    language = next(iter(next(iter(groups.values()))))
    group = struct.pack("<3H", 0, 1, len(pictures))
    for number, (entry, _) in enumerate(pictures, 1):
        group += entry + struct.pack("<H", number)
    tree[RT_ICON] = {number: {language: (picture, 0)} for number, (_, picture) in enumerate(pictures, 1)}
    tree[RT_GROUP_ICON] = {name: {language: (group, 0)} for name in groups}
    exe.add_resources(tree)
    return bytes(exe.data)


class App:
    """A zipped application for the Mac with an ad hoc signature, which anybody may renew: it says that nothing is
    damaged, not who made it. Resources/pack holds what other systems have at the end of the program."""

    def __init__(self, data):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            self.entries = [(info, archive.read(info)) for info in archive.infolist()]
        self.names = {info.filename.split("/", 1)[1]: i for i, (info, _) in enumerate(self.entries) if ".app/" in info.filename}
        if "Contents/_CodeSignature/CodeResources" not in self.names:
            raise Problem("The launcher is not a signed application for the Mac.")
        self.seal = plistlib.loads(self["Contents/_CodeSignature/CodeResources"])
        self.info = plistlib.loads(self["Contents/Info.plist"])

    def __contains__(self, name):
        return name in self.names

    def __getitem__(self, name):
        return self.entries[self.names[name]][1]

    def __setitem__(self, name, data):
        if name not in self.names:
            like = self.entries[self.names["Contents/Info.plist"]][0]
            info = zipfile.ZipInfo(like.filename.split("/")[0] + "/" + name, like.date_time)
            info.external_attr, info.create_system = like.external_attr, like.create_system
            self.names[name] = len(self.entries)
            self.entries.append((info, b""))
        self.entries[self.names[name]] = self.entries[self.names[name]][0], data

    def set_resource(self, name, data):
        self["Contents/Resources/" + name] = data
        self.seal["files"]["Resources/" + name] = hashlib.sha1(data).digest()
        self.seal["files2"]["Resources/" + name] = {"hash2": hashlib.sha256(data).digest()}

    def finish(self, title):
        self.info["CFBundleName"] = self.info["CFBundleDisplayName"] = title
        self["Contents/Info.plist"] = plistlib.dumps(self.info)
        self["Contents/_CodeSignature/CodeResources"] = plistlib.dumps(self.seal)
        program = "Contents/MacOS/" + self.info["CFBundleExecutable"]
        self[program] = sign(self[program], {1: self["Contents/Info.plist"], 3: self["Contents/_CodeSignature/CodeResources"]})
        folder = "".join("_" if c in '/:\\' or ord(c) < 32 else c for c in title) + ".app/"
        out = io.BytesIO()
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as archive:
            for info, data in self.entries:
                new = zipfile.ZipInfo(folder + info.filename.split("/", 1)[1] if ".app/" in info.filename else info.filename, info.date_time)
                new.external_attr, new.create_system, new.compress_type = info.external_attr, info.create_system, zipfile.ZIP_DEFLATED
                archive.writestr(new, data)
        return out.getvalue()


def sign(program, sealed):
    """Puts the hashes of Info.plist (1) and CodeResources (3) into the signature of each processor's program."""
    data = bytearray(program)
    starts = [0]
    if data[:4] == b"\xca\xfe\xba\xbe":
        starts = [struct.unpack_from(">I", data, 16 + i * 20)[0] for i in range(struct.unpack_from(">I", data, 4)[0])]
    for start in starts:
        if data[start : start + 4] != b"\xcf\xfa\xed\xfe":
            raise Problem("The launcher is not a 64 bit program for the Mac.")
        at, signature = start + 32, None
        for _ in range(struct.unpack_from("<I", data, start + 16)[0]):
            command, size = struct.unpack_from("<II", data, at)
            if command == 0x1D:
                signature = start + struct.unpack_from("<I", data, at + 8)[0]
            at += size
        if signature is None:
            raise Problem("The launcher is not signed. Sign it first: codesign -s -")
        for i in range(struct.unpack_from(">I", data, signature + 8)[0]):
            blob = signature + struct.unpack_from(">I", data, signature + 16 + i * 8)[0]
            magic, length = struct.unpack_from(">II", data, blob)
            if magic == 0xFADE0B01 and length > 8:
                raise Problem("The launcher is signed with a certificate. Use the plain one and sign the finished installer.")
            if magic != 0xFADE0C02:
                continue
            hashes, _, special = struct.unpack_from(">3I", data, blob + 16)
            size, kind = data[blob + 36], data[blob + 37]
            for slot, content in sealed.items():
                if kind not in (1, 2) or special < slot:
                    raise Problem("The signature of the launcher is of an unknown kind.")
                place = blob + hashes - slot * size
                data[place : place + size] = (hashlib.sha1 if kind == 1 else hashlib.sha256)(content).digest()
    return bytes(data)


def pngs(ico):
    """Size and data of the pngs in an ico file"""
    return [(entry[0] or 256, data) for entry, data in read_icon(ico) if data[:4] == b"\x89PNG"]


def icns(pictures):
    kinds = {16: b"icp4", 32: b"icp5", 64: b"icp6", 128: b"ic07", 256: b"ic08"}
    body = b"".join(kinds[size] + struct.pack(">I", len(data) + 8) + data for size, data in pictures if size in kinds)
    if not body:
        raise Problem("For the Mac the icon must hold a png of 256 pixels.")
    return b"icns" + struct.pack(">I", len(body) + 8) + body


TWICE = "This launcher already holds a config. Use the plain one, or --replace."


def make(launcher, config, icon=None, replace=False, folder=None):
    pack = check_config(config, folder)
    if launcher[:2] == b"PK":
        app = App(launcher)
        if "Contents/Resources/pack" in app and not replace:
            raise Problem(TWICE)
        app.set_resource("pack", pack)
        if icon is not None:
            app.set_resource("icon.icns", icns(pngs(icon)))
        return app.finish(json.loads(config)["name"].strip() + " Installer")
    start = config_start(launcher)
    if start is not None:
        if not replace:
            raise Problem(TWICE)
        launcher = launcher[:start]
    if launcher[:4] == b"\x7fELF":
        if icon is not None:
            print("Note: a Linux program has no icon of its own; it is left out.", file=sys.stderr)
    elif launcher[:2] != b"MZ":
        raise Problem("The launcher is neither for Windows nor for Linux nor for the Mac.")
    elif icon is not None:
        launcher = set_icon(launcher, icon)
    return launcher + pack


def main():
    parser = argparse.ArgumentParser(description="Makes the installer of one modpack.")
    parser.add_argument("launcher", type=pathlib.Path, help="modpack-installer.exe, modpack-installer-linux or modpack-installer-macos.zip")
    parser.add_argument("config", type=pathlib.Path, help="config.json")
    parser.add_argument("icon", type=pathlib.Path, nargs="?", help="icon.ico")
    parser.add_argument("out", type=pathlib.Path, help="the finished installer")
    parser.add_argument("--replace", action="store_true", help="replace the config the launcher already holds")
    args = parser.parse_args()
    try:
        icon = args.icon.read_bytes() if args.icon else None
        out = make(args.launcher.read_bytes(), args.config.read_bytes(), icon, args.replace, args.config.parent)
        args.out.write_bytes(out)
        if out[:4] == b"\x7fELF":
            args.out.chmod(0o755)
    except (Problem, OSError, zipfile.BadZipFile) as e:
        sys.exit(str(e))
    print(f"{args.out}: {len(out)} bytes")


if __name__ == "__main__":
    main()
