"""Writes src/platform/linux/fuzzy_table.rs from Windows' own folding, on Windows only: each character
of the Basic Multilingual Plane through FAR's fuzzy `normalize` as the program does it on Windows
(platform/windows/text.rs: FoldStringW with MAP_EXPAND_LIGATURES, then MAP_COMPOSITE | MAP_FOLDCZONE |
MAP_FOLDDIGITS, the lone marks of GetStringTypeW's CT_CTYPE3 left out), those that change kept. Run from
the repository's folder, then `cargo fmt`:
    python -B assets/fuzzy/make_table.py src/platform/linux/fuzzy_table.rs
The file is committed; the script is run again only to change it."""

import ctypes
import sys
from ctypes import wintypes

OUT = sys.argv[1] if len(sys.argv) > 1 else None

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.FoldStringW.argtypes = [wintypes.DWORD, ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_int]
k32.FoldStringW.restype = ctypes.c_int
k32.GetStringTypeW.argtypes = [wintypes.DWORD, ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p]
k32.GetStringTypeW.restype = wintypes.BOOL

MAP_FOLDCZONE, MAP_FOLDDIGITS, MAP_COMPOSITE, MAP_EXPAND_LIGATURES = 0x10, 0x80, 0x40, 0x2000
CT_CTYPE3 = 4
C3_NONSPACING, C3_DIACRITIC, C3_VOWELMARK = 0x1, 0x2, 0x4
C3_ALPHA, C3_LEXICAL = 0x8000, 0x400


def fold(units, flags):
    source = (ctypes.c_uint16 * len(units))(*units)
    size = k32.FoldStringW(flags, source, len(units), None, 0)
    if size <= 0:
        return None
    out = (ctypes.c_uint16 * size)()
    written = k32.FoldStringW(flags, source, len(units), out, size)
    return list(out[:written]) if written > 0 else None


def types(units):
    source = (ctypes.c_uint16 * len(units))(*units)
    out = (ctypes.c_uint16 * len(units))()
    return list(out) if k32.GetStringTypeW(CT_CTYPE3, source, len(units), out) else None


def lone_mark(kind):
    return kind & (C3_ALPHA | C3_LEXICAL) == 0 and kind & (C3_NONSPACING | C3_DIACRITIC | C3_VOWELMARK) != 0


def fuzzy(ch):
    """The program's fuzzy_fold of one character, as on Windows."""
    expanded = fold([ord(ch)], MAP_EXPAND_LIGATURES)
    if expanded is None:
        return ch
    folded = fold(expanded + [0], MAP_COMPOSITE | MAP_FOLDCZONE | MAP_FOLDDIGITS)
    if folded is None:
        return ch
    if folded and folded[-1] == 0:
        folded.pop()
    kinds = types(folded) if folded else []
    if kinds is None:
        return ch
    kept = [unit for unit, kind in zip(folded, kinds) if not lone_mark(kind)]
    return bytes(b for unit in kept for b in unit.to_bytes(2, "little")).decode("utf-16-le", "replace")


HANGUL = range(0xAC00, 0xD7A4)
changed = []
for code in range(0x80, 0x10000):
    # Surrogates are no characters; Hangul syllables fold to their canonical decomposition (checked
    # below), which the program computes.
    if 0xD800 <= code <= 0xDFFF or code in HANGUL:
        continue
    ch = chr(code)
    folded = fuzzy(ch)
    if folded != ch:
        changed.append((ch, folded))

import unicodedata

hangul_apart = [chr(code) for code in HANGUL if fuzzy(chr(code)) != unicodedata.normalize("NFD", chr(code))]
if hangul_apart:
    sys.exit(f"{len(hangul_apart)} Hangul syllables fold otherwise than decomposed: the table must hold them")

if OUT is None:
    print(len(changed), "characters change;", sum(len(f) for _, f in changed), "characters they give")
    sys.exit(0)


def literal(text):
    out = []
    for ch in text:
        code = ord(ch)
        if ch in '"\\' or code < 0x20 or 0x7F <= code < 0xA0 or (0x300 <= code < 0x370) or ch.isspace() \
                or not ch.isprintable():
            out.append(f"\\u{{{code:x}}}")
        else:
            out.append(ch)
    return "".join(out)


def chunks(pieces, width=80):
    line, lines = "", []
    for piece in pieces:
        if len(line) + len(piece) > width and line:
            lines.append(line)
            line = ""
        line += piece
    if line:
        lines.append(line)
    return lines


sources = chunks([literal(ch) for ch, _ in changed])
targets = chunks([literal(folded) + "\\0" for _, folded in changed])
with open(OUT, "w", encoding="utf-8", newline="\n") as out:
    out.write("//! FAR's fuzzy folding on Linux (S7.6): generated once from Windows' own (`FoldStringW`, ")
    out.write("`GetStringTypeW`)\n//! by assets/fuzzy/make_table.py, so the search folds as the program does ")
    out.write("on Windows. Data, not\n//! edited by hand.\n\n")
    out.write(f"/// The characters that fold, in order ({len(changed)}).\n")
    out.write("pub(super) const SOURCES: &str = concat!(\n")
    for line in sources:
        out.write(f'    "{line}",\n')
    out.write(");\n\n")
    out.write("/// What each of [`SOURCES`] folds to, in their order, each ended by `\\0` (a lone mark: nothing).\n")
    out.write("pub(super) const TARGETS: &str = concat!(\n")
    for line in targets:
        out.write(f'    "{line}",\n')
    out.write(");\n")
print("wrote", len(changed), "characters,", len(sources) + len(targets), "lines of data")
