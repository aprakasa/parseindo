"""Menggambar ikon untuk Windows, macOS, dan Linux. Pakai: python scripts/buat-ikon.py"""

from pathlib import Path

from PIL import Image, ImageDraw

AKAR = Path(__file__).resolve().parent.parent
S = 1024
img = Image.new("RGBA", (S, S))
d = ImageDraw.Draw(img)
d.rounded_rectangle([32, 32, S - 32, S - 32], 210, fill=(24, 88, 168))
# Kartu identitas: pasfoto dan tiga baris teks.
d.rounded_rectangle([170, 270, S - 170, S - 270], 60, fill="white")
d.ellipse([255, 370, 395, 510], fill=(24, 88, 168))
d.pieslice([225, 530, 425, 790], 180, 360, fill=(24, 88, 168))
for y, x in ((390, 770), (490, 700), (590, 740)):
    d.rounded_rectangle([490, y, x, y + 44], 22, fill=(120, 150, 190))
img.save(AKAR / "packaging/parseindo.icns")
img.resize((512, 512), Image.LANCZOS).save(AKAR / "packaging/parseindo.png", optimize=True)
img.save(AKAR / "crates/app/ikon.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
