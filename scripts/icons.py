"""Makes every icon file from crates/mathgui/assets/mathgui.svg: `python3 scripts/icons.py`.

- png/mathgui-SIZE.png, for the window, Windows and Linux;
- png/mathgui-macos-256.png, the Dock icon of a bare binary, with the margins macOS's icons
  have (the tile 824 of 1024);
- mathgui.ico, for Windows, of those PNGs;
- MathGUI.icon/Assets, the layers of the app bundle's icon, an Icon Composer document
  (packaging/macos/bundle.sh compiles it): macOS draws the tile itself, as icon.json says.

Needs rsvg-convert (librsvg). Run it after changing the icon and commit what it writes.
"""

import struct
import subprocess
import xml.etree.ElementTree as ET
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "crates/mathgui/assets"
SOURCE = ASSETS / "mathgui.svg"
SVG = "http://www.w3.org/2000/svg"
SIZES = [16, 24, 32, 48, 64, 128, 256, 512]
ICO_SIZES = [16, 24, 32, 48, 64, 256]


def png(svg, size, path):
    """Draws `svg` (its text) `size` pixels wide and high."""
    command = ["rsvg-convert", "-w", str(size), "-h", str(size), "-o", str(path)]
    subprocess.run(command, input=svg.encode(), check=True)


def ico(path, pngs):
    """Packs `pngs` (size and path) as they are, which Windows Vista and newer read."""
    images = [(size, png.read_bytes()) for size, png in pngs]
    offset = 6 + 16 * len(images)
    entries = b""
    for size, data in images:
        # 256 is written as 0.
        entries += struct.pack(
            "<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset
        )
        offset += len(data)
    header = struct.pack("<HHH", 0, 1, len(images))
    path.write_bytes(header + entries + b"".join(data for _, data in images))


ET.register_namespace("", SVG)
text = SOURCE.read_text()
root = ET.fromstring(text)
names = {size: ASSETS / f"png/mathgui-{size}.png" for size in SIZES}
for size, path in names.items():
    png(text, size, path)
ico(ASSETS / "mathgui.ico", [(size, names[size]) for size in ICO_SIZES])

side = 1024 * 1024 / 824
root.set("viewBox", f"{(1024 - side) / 2} {(1024 - side) / 2} {side} {side}")
png(ET.tostring(root, encoding="unicode"), 256, ASSETS / "png/mathgui-macos-256.png")

for group in root.findall(f"{{{SVG}}}g"):
    if group.get("id") != "tile":
        layer = ET.Element(f"{{{SVG}}}svg", viewBox="0 0 1024 1024")
        layer.append(group)
        written = ET.tostring(layer, encoding="unicode") + "\n"
        (ASSETS / f"MathGUI.icon/Assets/{group.get('id')}.svg").write_text(written)
