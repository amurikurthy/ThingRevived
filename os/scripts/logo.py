"""The first picture on screen: our name, turned the way the panel is mounted. 480x800, 16 bit."""
import struct, sys
from PIL import Image, ImageDraw, ImageFont
top, out = sys.argv[1:]
im = Image.new("RGB", (800, 480), (10, 12, 11))
d = ImageDraw.Draw(im)
f = ImageFont.truetype(f"{top}/app/ui/fonts/Inter-Bold.otf", 44)
d.text((400, 240), "ThingRevived", font=f, fill=(255, 180, 84), anchor="mm")
im = im.rotate(-90, expand=True)
px = b"".join(struct.pack("<H", (r >> 3) << 11 | (g >> 2) << 5 | b >> 3) for y in range(799, -1, -1) for r, g, b in [im.getpixel((x, y)) for x in range(480)])
head = struct.pack("<IiiHHIIiiII", 40, 480, 800, 1, 16, 3, len(px), 2835, 2835, 0, 0) + struct.pack("<III", 0xF800, 0x07E0, 0x001F)
open(out, "wb").write(b"BM" + struct.pack("<IHHI", 14 + len(head) + len(px), 0, 0, 14 + len(head)) + head + px)
