import argparse
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


def make_subset(source, license_source, project):
    font = TTFont(source)
    notice = font["name"].getDebugName(0)
    visible_codepoints = set()
    for lead in range(0xA1, 0xF8):
        for trail in range(0xA1, 0xFF):
            try:
                visible_codepoints.add(ord(bytes([lead, trail]).decode("gb2312")))
            except UnicodeDecodeError:
                continue
    ui_text = "".join(file.read_text(encoding="utf-8") for file in (project / "src").rglob("*.rs"))
    required_han = {ord(char) for char in ui_text if "\u3400" <= char <= "\u9fff"}
    visible_codepoints.update(required_han)
    missing = required_han - set(font.getBestCmap())
    if missing:
        raise ValueError(f"Missing interface glyphs: {''.join(map(chr, sorted(missing)))}")
    options = subset.Options()
    options.name_IDs = ["*"]
    sub = subset.Subsetter(options=options)
    sub.populate(unicodes=visible_codepoints)
    sub.subset(font)
    family = "ImageJ UI Chinese"
    names = {1: family, 3: "ImageJUIChinese-1", 4: family, 6: "ImageJUIChinese", 16: family, 21: family}
    for record in list(font["name"].names):
        if record.nameID in names:
            font["name"].setName(names[record.nameID], record.nameID, record.platformID, record.platEncID, record.langID)
    if "CFF " in font:
        cff = font["CFF "].cff
        cff.topDictIndex[0].FamilyName = family
        cff.topDictIndex[0].FullName = family
        cff.fontNames[0] = names[6]
    assets = project / "assets"
    assets.mkdir(exist_ok=True)
    font.save(assets / "ImageJ-UI-Chinese.otf")
    terms = license_source.read_text(encoding="utf-8")
    (assets / "OFL-Noto-CJK.txt").write_text(f"{notice}\n\n{terms}", encoding="utf-8")
    print(f"Embedded Chinese font: {len(font.getBestCmap())} glyphs; {len(required_han)} interface ideographs checked.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("font", type=Path)
    parser.add_argument("license", type=Path)
    args = parser.parse_args()
    make_subset(args.font, args.license, Path(__file__).resolve().parent.parent)
