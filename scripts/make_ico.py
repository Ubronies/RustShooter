"""Builds ui/assets/*.ico from assets/*.png. Small sizes use the bold tray glyph (thin logo lines blur at 16-32 px)."""
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parent.parent
src, out = root / "assets", root / "ui" / "assets"
out.mkdir(parents=True, exist_ok=True)

def tint(img, rgb):
    img = img.convert("RGBA")
    solid = Image.new("RGBA", img.size, rgb + (255,))
    solid.putalpha(img.getchannel("A"))
    return solid

def ico(path, frames):
    # Pillow writes one frame per size; pass the largest and append the rest as resized sources
    frames = sorted(frames, key=lambda f: f.size[0], reverse=True)
    frames[0].save(path, format="ICO", sizes=[f.size for f in frames], append_images=frames[1:])

glyph = Image.open(src / "tray-light.png")
logo = Image.open(src / "icon.png").convert("RGBA")
blue = tint(glyph, (0x2F, 0x6A, 0x91))
small = [blue.resize((s, s), Image.LANCZOS) for s in (16, 24, 32)]
big = [logo.resize((s, s), Image.LANCZOS) for s in (48, 256)]
ico(out / "icon.ico", big + small)
for name in ("tray-dark", "tray-light"):
    g = Image.open(src / f"{name}.png").convert("RGBA")
    ico(out / f"{name}.ico", [g.resize((s, s), Image.LANCZOS) for s in (48, 32, 24, 16)])
logo.resize((256, 256), Image.LANCZOS).save(out / "logo.png")
print("ok")
