"""Draw fliwheel's app icon: a click wheel on a graphite tile. Writes app-icon.png (1024 px)."""
from PIL import Image, ImageDraw

S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
# Tile with a soft top-to-bottom gradient.
tile = Image.new("RGBA", (S, S))
td = ImageDraw.Draw(tile)
for y in range(S):
    t = y / S
    c = (int(46 - 22 * t), int(50 - 24 * t), int(57 - 26 * t), 255)
    td.line([(0, y), (S, y)], fill=c)
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([40, 40, S - 40, S - 40], radius=210, fill=255)
img.paste(tile, (0, 0), mask)
# Wheel.
cx = cy = S // 2
R, r = 330, 118
d.ellipse([cx - R - 6, cy - R + 10, cx + R + 6, cy + R + 22], fill=(0, 0, 0, 90))
d.ellipse([cx - R, cy - R, cx + R, cy + R], fill=(240, 241, 243, 255))
d.ellipse([cx - r - 8, cy - r - 8, cx + r + 8, cy + r + 8], fill=(205, 208, 212, 255))
d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(232, 37, 26, 255))
# The four button marks.
g = (150, 154, 160, 255)
d.rounded_rectangle([cx - 70, cy - 268, cx + 70, cy - 240], radius=14, fill=g)
d.polygon([(cx - 6, cy + 238), (cx - 6, cy + 282), (cx + 30, cy + 260)], fill=g)
d.polygon([(cx - 262, cy), (cx - 230, cy - 22), (cx - 230, cy + 22)], fill=g)
d.polygon([(cx + 262, cy), (cx + 230, cy - 22), (cx + 230, cy + 22)], fill=g)
img.save("app-icon.png")
print("ok")
