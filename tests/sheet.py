"""Puts the test pictures on one sheet each, six at a time, to look over."""
import glob, sys
from PIL import Image
f = sorted(glob.glob(sys.argv[1] + "/*.png"))
for k in range(0, len(f), 6):
    s = Image.new("RGB", (1620, 1460), "#555")
    for i, p in enumerate(f[k:k + 6]): s.paste(Image.open(p), ((i % 2) * 810 + 5, (i // 2) * 486 + 3))
    s.save(f"{sys.argv[2]}/sheet{k // 6}.png")
