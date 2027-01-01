#!/usr/bin/env python3
"""Subset self-hosted SIL OFL 1.1 fonts for DeskPaw's landing page.

Generates compact WOFF2 files in `site/public/fonts/`:
  - rubik-black.woff2         (Rubik 900, Latin display)
  - rubik-bold.woff2          (Rubik 700, Latin UI / buttons)
  - rubik-medium.woff2        (Rubik 500, Latin body)
  - jetbrains-mono-bold.woff2 (JetBrains Mono 700, catalog indices)
  - shs-sc-heavy.woff2        (Source Han Sans SC Heavy 900, Chinese display subset)
  - noto-sc-bold.woff2        (Noto Sans CJK SC Bold 700, Chinese UI/buttons subset)
  - noto-sc-regular.woff2     (Noto Sans CJK SC Regular 400, Chinese body subset)

Chinese subsets are automatically derived from all characters used in
`site/src/data.ts` and `site/index.html` (plus digits & CJK punctuation).
"""

from __future__ import annotations

import argparse
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.subset import Subsetter, Options


ROOT = Path(__file__).resolve().parents[1]
OUT_DIR = ROOT / "public" / "fonts"


def collect_site_chars() -> str:
    sources = [ROOT / "src" / "data.ts", ROOT / "index.html"]
    chars: set[str] = set()
    for path in sources:
        if path.exists():
            chars.update(path.read_text(encoding="utf-8"))
    # Include ASCII printable + digits + common CJK punctuation & arrows used in UI.
    for cp in range(0x20, 0x7F):
        chars.add(chr(cp))
    chars.update("—–·…“”‘’「」『』（）【】《》、，。：；？！↓↑←→")
    return "".join(sorted(chars))


def subset_to_woff2(
    src: Path,
    dst: Path,
    text: str,
    *,
    wght: int | None = None,
    font_number: int = -1,
    only_non_ascii: bool = False,
) -> None:
    if font_number >= 0:
        font = TTFont(src, fontNumber=font_number)
    else:
        font = TTFont(src)
    if wght is not None and "fvar" in font:
        font = instantiateVariableFont(font, {"wght": wght}, inplace=True)
    if only_non_ascii:
        text = "".join(ch for ch in text if ord(ch) > 0x7F)
    options = Options()
    options.flavor = "woff2"
    options.layout_features = ["kern", "liga", "tnum"]
    options.desubroutinize = False
    options.hinting = False
    subsetter = Subsetter(options=options)
    subsetter.populate(text=text)
    subsetter.subset(font)
    dst.parent.mkdir(parents=True, exist_ok=True)
    font.save(dst)
    size_kb = dst.stat().st_size / 1024
    print(f"  wrote {dst.relative_to(ROOT)} ({size_kb:.1f} KB, {len(font.getGlyphOrder())} glyphs)")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--src-dir", type=Path, default=Path("/tmp/font-src"))
    parser.add_argument("--noto-bold-ttc", type=Path, default=Path("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"))
    parser.add_argument("--noto-reg-ttc", type=Path, default=Path("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"))
    args = parser.parse_args()

    all_text = collect_site_chars()
    cjk_only = "".join(ch for ch in all_text if ord(ch) > 0x7F)
    latin_text = "".join(chr(cp) for cp in range(0x20, 0x7F)) + "—–·…“”‘’↓↑←→"
    mono_text = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz/·-.:%+()[]↓↑ "

    print(f"Subsetting fonts ({len(cjk_only)} unique non-ASCII chars from site copy)...")
    subset_to_woff2(args.src_dir / "Rubik-VF.ttf", OUT_DIR / "rubik-black.woff2", latin_text, wght=900)
    subset_to_woff2(args.src_dir / "Rubik-VF.ttf", OUT_DIR / "rubik-bold.woff2", latin_text, wght=700)
    subset_to_woff2(args.src_dir / "Rubik-VF.ttf", OUT_DIR / "rubik-medium.woff2", latin_text, wght=500)
    subset_to_woff2(args.src_dir / "JetBrainsMono-VF.ttf", OUT_DIR / "jetbrains-mono-bold.woff2", mono_text, wght=700)

    # Chinese display (weight 900 Heavy) + UI bold (700) + body regular (400).
    # Face index 2 in NotoSansCJK-*.ttc is Noto Sans CJK SC (Simplified Chinese).
    subset_to_woff2(args.src_dir / "SourceHanSansSC-Heavy.otf", OUT_DIR / "shs-sc-heavy.woff2", all_text, only_non_ascii=True)
    subset_to_woff2(args.noto_bold_ttc, OUT_DIR / "noto-sc-bold.woff2", all_text, font_number=2, only_non_ascii=True)
    subset_to_woff2(args.noto_reg_ttc, OUT_DIR / "noto-sc-regular.woff2", all_text, font_number=2, only_non_ascii=True)

    # Copy OFL license texts alongside the bundled fonts.
    for name in ["OFL-Rubik.txt", "OFL-JetBrainsMono.txt", "OFL-SourceHanSans.txt"]:
        src_lic = args.src_dir / name
        if src_lic.exists():
            (OUT_DIR / name).write_bytes(src_lic.read_bytes())


if __name__ == "__main__":
    main()
