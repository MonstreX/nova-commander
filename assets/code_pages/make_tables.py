"""Writes src/platform/linux/code_page_tables.rs (ADR-0031) from Windows' own tables, on Windows only:
MultiByteToWideChar for each byte of the single-byte code pages, GetLocaleInfoEx for each locale's
default OEM and ANSI code pages. Run from the repository's folder, then `cargo fmt`:
    python -B assets/code_pages/make_tables.py src/platform/linux/code_page_tables.rs
The file is committed; the script is run again only to change it."""

import ctypes
import re
import sys
import unicodedata
from ctypes import wintypes
from collections import defaultdict

OUT = sys.argv[1]

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.MultiByteToWideChar.argtypes = [wintypes.UINT, wintypes.DWORD, ctypes.c_char_p, ctypes.c_int,
                                    ctypes.c_wchar_p, ctypes.c_int]
k32.MultiByteToWideChar.restype = ctypes.c_int

PAGES = [
    (437, "OEM - United States"),
    (720, "Arabic - Transparent ASMO"),
    (737, "OEM - Greek (formerly 437G)"),
    (775, "OEM - Baltic"),
    (850, "OEM - Multilingual Latin I"),
    (852, "OEM - Latin II"),
    (855, "OEM - Cyrillic"),
    (857, "OEM - Turkish"),
    (858, "OEM - Multilingual Latin I + Euro"),
    (860, "OEM - Portuguese"),
    (861, "OEM - Icelandic"),
    (862, "OEM - Hebrew"),
    (863, "OEM - Canadian-French"),
    (864, "OEM - Arabic"),
    (865, "OEM - Nordic"),
    (866, "OEM - Russian"),
    (869, "OEM - Modern Greek"),
    (874, "ANSI/OEM - Thai"),
    (1250, "ANSI - Central Europe"),
    (1251, "ANSI - Cyrillic"),
    (1252, "ANSI - Latin I"),
    (1253, "ANSI - Greek"),
    (1254, "ANSI - Turkish"),
    (1255, "ANSI - Hebrew"),
    (1256, "ANSI - Arabic"),
    (1257, "ANSI - Baltic"),
    (1258, "ANSI/OEM - Viet Nam"),
    (10000, "MAC - Roman"),
    (10007, "MAC - Cyrillic"),
    (20866, "Russian - KOI8"),
    (21866, "Ukrainian - KOI8-U"),
    (28591, "ISO 8859-1 Latin I"),
    (28592, "ISO 8859-2 Central Europe"),
    (28593, "ISO 8859-3 Latin 3"),
    (28594, "ISO 8859-4 Baltic"),
    (28595, "ISO 8859-5 Cyrillic"),
    (28596, "ISO 8859-6 Arabic"),
    (28597, "ISO 8859-7 Greek"),
    (28598, "ISO 8859-8 Hebrew: Visual Ordering"),
    (28599, "ISO 8859-9 Turkish"),
    (28603, "ISO 8859-13 Estonian"),
    (28604, "ISO 8859-14 Celtic"),
    (28605, "ISO 8859-15 Latin 9"),
]

WIDTH = 92  # the literal's columns at most, its indent and quotes counted


def decode(page, byte):
    buf = ctypes.create_unicode_buffer(8)
    n = k32.MultiByteToWideChar(page, 0, bytes([byte]), 1, buf, 8)
    if n != 1:
        return None
    return buf[0]


def escaped(ch):
    cat = unicodedata.category(ch)
    if cat[0] in "CMZ" or ch in "\"\\":
        return "\\u{%x}" % ord(ch)
    return ch


def literal_lines(chars, indent):
    lines, cur = [], ""
    for ch in chars:
        piece = escaped(ch)
        if len(indent) + 2 + len(cur) + len(piece) + 1 > WIDTH and cur:
            lines.append(cur)
            cur = ""
        cur += piece
    if cur:
        lines.append(cur)
    return lines


def single_byte():
    out, skipped = [], []
    for page, name in PAGES:
        chars = [decode(page, b) for b in range(256)]
        if any(c is None for c in chars):
            skipped.append((page, "not installed"))
            continue
        if any(ord(chars[b]) != b for b in range(128)):
            skipped.append((page, "low half not ASCII"))
            continue
        out.append((page, name, chars[128:]))
    return out, skipped


LOCALE_IDEFAULTCODEPAGE = 0x0B
LOCALE_IDEFAULTANSICODEPAGE = 0x1004
LOCALE_RETURN_NUMBER = 0x20000000

ENUM = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.LPWSTR, wintypes.DWORD, wintypes.LPARAM)
k32.EnumSystemLocalesEx.argtypes = [ENUM, wintypes.DWORD, wintypes.LPARAM, ctypes.c_void_p]
k32.GetLocaleInfoEx.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, ctypes.c_void_p, ctypes.c_int]


def locale_number(name, kind):
    value = wintypes.DWORD(0)
    n = k32.GetLocaleInfoEx(name, kind | LOCALE_RETURN_NUMBER, ctypes.byref(value), 2)
    return value.value if n else 0


def locales():
    names = []

    @ENUM
    def take(name, flags, param):
        names.append(name)
        return True

    k32.EnumSystemLocalesEx(take, 0x1, 0, None)  # LOCALE_WINDOWS
    pairs = {}
    for name in names:
        m = re.fullmatch(r"([a-z]{2,3})-([A-Z]{2})", name)
        if not m:
            continue
        oem = locale_number(name, LOCALE_IDEFAULTCODEPAGE)
        ansi = locale_number(name, LOCALE_IDEFAULTANSICODEPAGE)
        if oem in (0, 1, 65001) or ansi in (0, 65001):
            continue
        pairs[f"{m.group(1)}_{m.group(2)}"] = (oem, ansi)
    return pairs


def grouped(pairs):
    """A language's pair where most of its regions share it; the regions that differ by their own."""
    by_language = defaultdict(list)
    for locale, pair in pairs.items():
        by_language[locale.split("_")[0]].append((locale, pair))
    groups = defaultdict(list)
    for language, regional in sorted(by_language.items()):
        counts = defaultdict(int)
        for _, pair in regional:
            counts[pair] += 1
        common = max(sorted(counts), key=lambda pair: counts[pair])
        groups[common].append(language)
        for locale, pair in sorted(regional):
            if pair != common:
                groups[pair].append(locale)
    return groups


def names_lines(names, indent):
    lines, cur = [], ""
    for name in names:
        piece = f"\"{name}\", "
        if len(indent) + len(cur) + len(piece) > 100 and cur:
            lines.append(cur.rstrip())
            cur = ""
        cur += piece
    if cur:
        lines.append(cur.rstrip())
    return lines


def main():
    pages, skipped = single_byte()
    pairs = locales()
    groups = grouped(pairs)
    w = []
    w.append("//! The code pages' data Linux has no tables of (ADR-0031): generated once from Windows' own tables")
    w.append("//! (`MultiByteToWideChar` for each byte, `GetLocaleInfoEx`'s default OEM and ANSI code pages of each")
    w.append("//! locale), so the port decodes as the program does on Windows. Data, not edited by hand.")
    w.append("")
    w.append("/// A single-byte code page: its number, its name and its characters for the bytes 0x80 to 0xFF")
    w.append("/// (0x00 to 0x7F are ASCII's in each).")
    w.append("pub(super) struct SingleBytePage {")
    w.append("    pub id: u32,")
    w.append("    pub name: &'static str,")
    w.append("    pub high: &'static str,")
    w.append("}")
    w.append("")
    w.append(f"pub(super) const SINGLE_BYTE_PAGES: [SingleBytePage; {len(pages)}] = [")
    for page, name, high in pages:
        w.append("    SingleBytePage {")
        w.append(f"        id: {page},")
        w.append(f"        name: \"{name}\",")
        lines = literal_lines(high, " " * 12)
        if len(lines) == 1:
            w.append(f"        high: \"{lines[0]}\",")
        else:
            w.append("        high: concat!(")
            for line in lines:
                w.append(f"            \"{line}\",")
            w.append("        ),")
        w.append("    },")
    w.append("];")
    w.append("")
    w.append("/// Windows' default (OEM, ANSI) code pages of a locale: by its language (\"ru\"), and by its language")
    w.append("/// and region (\"en_GB\") where the region's differ from the language's.")
    w.append(f"pub(super) const LOCALE_PAGES: [(u32, u32, &[&str]); {len(groups)}] = [")
    for (oem, ansi), names in sorted(groups.items()):
        w.append("    (")
        w.append(f"        {oem},")
        w.append(f"        {ansi},")
        w.append("        &[")
        for line in names_lines(names, " " * 12):
            w.append(" " * 12 + line)
        w.append("        ],")
        w.append("    ),")
    w.append("];")
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(w) + "\n")
    print("pages", len(pages), "skipped", skipped)
    print("locales", len(pairs), "groups", len(groups), "lines", len(w))
    for pair, names in sorted(groups.items()):
        print(pair, len(names), names[:12])


main()
