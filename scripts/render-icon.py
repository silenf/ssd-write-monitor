"""Regenerate the app icons with Pillow and resvg-py. Normal builds use the checked-in files."""
from io import BytesIO
from pathlib import Path

from PIL import Image
from resvg_py import svg_to_bytes


directory = Path(__file__).resolve().parents[1] / "assets" / "icon"
png = svg_to_bytes(svg_path=str(directory / "monitor.svg"), width=2048, height=2048)
master = Image.open(BytesIO(png)).convert("RGBA")


def resized(size):
    return master.resize((size, size), Image.Resampling.LANCZOS)


resized(256).save(directory / "monitor.png", optimize=True)
resized(64).save(directory / "tray.png", optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
master.save(directory / "monitor.ico", sizes=[(n, n) for n in sizes])

# Leave space around the artwork so the Dock icon aligns with adjacent apps.
canvas = Image.new("RGBA", (1024, 1024))
canvas.alpha_composite(resized(840), dest=(92, 92))
canvas.save(directory / "monitor.icns")
