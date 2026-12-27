#!/usr/bin/env python3
"""Makes the installer of one modpack: puts the pack's config, and if given its icon, into modpack-installer.exe.

make-installer.py [--replace] <modpack-installer.exe> <config.json> [<icon.ico>] <out.exe>

Runs anywhere with Python 3.9 and nothing else. The config goes to the end of the file: JSON, then its length as
u64 little endian. The icon goes into a new resource section, as Windows' own tools would do it.
"""
import argparse
import json
import pathlib
import struct
import sys
from urllib.parse import urlsplit

RT_ICON, RT_GROUP_ICON = 3, 14
TEXTS = ("name", "packwiz_url", "author", "description", "logo_url", "base_pack_url", "theme", "background", "instance_id")


class Problem(Exception):
    pass


def check_config(raw):
    try:
        config = json.loads(raw)
    except ValueError as e:
        raise Problem(f"The config is not valid JSON: {e}")
    if not isinstance(config, dict):
        raise Problem("The config must be a JSON object.")
    for key in config:
        if key not in TEXTS + ("memory_mb",):
            print(f"Note: the installer does not know {key!r} and ignores it.", file=sys.stderr)
    for key in TEXTS:
        if key in config and not isinstance(config[key], str):
            raise Problem(f"{key} must be a text.")
    for key in ("name", "packwiz_url"):
        if not config.get(key, "").strip():
            raise Problem(f"{key} is missing.")
    for key in ("packwiz_url", "logo_url", "base_pack_url"):
        url = urlsplit(config.get(key, "").strip())
        if config.get(key) and (url.scheme not in ("http", "https") or not url.netloc):
            raise Problem(f"{key} must be an http(s) address.")
    if config.get("theme", "dark") not in ("dark", "light", ""):
        raise Problem("theme must be dark or light.")
    memory = config.get("memory_mb", 512)
    if type(memory) is not int or not 512 <= memory <= 1024 * 1024:
        raise Problem("memory_mb must be a whole number, at least 512.")
    return json.dumps(config, ensure_ascii=False, separators=(",", ":")).encode()


def config_start(exe):
    """Where an appended config begins, None without one."""
    if len(exe) < 8:
        return None
    length = struct.unpack("<Q", exe[-8:])[0]
    if not 0 < length <= len(exe) - 8:
        return None
    try:
        found = json.loads(exe[-8 - length : -8])
    except ValueError:
        return None
    return len(exe) - 8 - length if isinstance(found, dict) else None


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


def make(exe, config, icon=None, replace=False):
    config = check_config(config)
    start = config_start(exe)
    if start is not None:
        if not replace:
            raise Problem("This launcher already holds a config. Use the plain modpack-installer.exe, or --replace.")
        exe = exe[:start]
    if exe[:2] != b"MZ":
        raise Problem("The launcher is not a Windows program.")
    if icon is not None:
        exe = set_icon(exe, icon)
    return exe + config + struct.pack("<Q", len(config))


def main():
    parser = argparse.ArgumentParser(description="Makes the installer of one modpack.")
    parser.add_argument("launcher", type=pathlib.Path, help="modpack-installer.exe")
    parser.add_argument("config", type=pathlib.Path, help="config.json")
    parser.add_argument("icon", type=pathlib.Path, nargs="?", help="icon.ico")
    parser.add_argument("out", type=pathlib.Path, help="the finished installer")
    parser.add_argument("--replace", action="store_true", help="replace the config the launcher already holds")
    args = parser.parse_args()
    try:
        icon = args.icon.read_bytes() if args.icon else None
        out = make(args.launcher.read_bytes(), args.config.read_bytes(), icon, args.replace)
        args.out.write_bytes(out)
    except (Problem, OSError) as e:
        sys.exit(str(e))
    print(f"{args.out}: {len(out)} bytes")


if __name__ == "__main__":
    main()
