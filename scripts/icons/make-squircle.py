"""Turn the square artwork into the macOS app icon: Apple's 824px rounded
square inset 100px on a 1024px canvas, with a faint drop shadow.

The artwork is a full-bleed square with a thin dark border. That border would
show as a line around the Dock and Command-Tab icon, so CROP pixels are cut
from each side first and the remaining art fills the tile.

macOS 26+ re-cuts a legacy icon with its own mask when the tile reads as its
rounded square, so the tile is a plain rounded rectangle (radius 185 on the
824 grid), BLEED px larger than the grid so the system mask lands on solid art.

Needs Pillow. Usage:
  python3 scripts/icons/make-squircle.py scripts/icons/icon-source.png app-icon.png [crop_px]
"""
import sys
from PIL import Image, ImageDraw, ImageFilter

src, dst = sys.argv[1], sys.argv[2]
CROP = int(sys.argv[3]) if len(sys.argv) > 3 else 8
SIZE, GRID_INSET, BLEED = 1024, 100, 4
INSET = GRID_INSET - BLEED
TILE = SIZE - 2 * INSET
RADIUS = 185 * TILE / 824
SS = 4  # supersampling for the mask edge

art = Image.open(src).convert("RGB")
w, h = art.size
art = art.crop((CROP, CROP, w - CROP, h - CROP)).resize((TILE, TILE), Image.LANCZOS)

big = Image.new("L", (TILE * SS, TILE * SS), 0)
ImageDraw.Draw(big).rounded_rectangle(
    (0, 0, TILE * SS - 1, TILE * SS - 1), radius=RADIUS * SS, fill=255
)
mask = big.resize((TILE, TILE), Image.BOX)

tile = art.convert("RGBA")
tile.putalpha(mask)

canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
alpha = Image.new("L", (SIZE, SIZE), 0)
alpha.paste(mask, (INSET, INSET))
shadow = alpha.filter(ImageFilter.GaussianBlur(10)).point(lambda v: int(v * 0.22))
canvas.paste(Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 255)), (0, 6), shadow)
layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
layer.paste(tile, (INSET, INSET))
Image.alpha_composite(canvas, layer).save(dst)
print(f"{src} -> {dst} (cropped {CROP}px per side)")
