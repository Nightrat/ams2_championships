"""Makes 1985_RAM_preview.dds, the RAM-Hart's picture in the game's car picker and in
ams2_career's performance tabs, by recolouring the F1_Season_1986 skinpack's Lotus 98T render.

There is no way to render the car here, so the Lotus's own preview is repainted: its black
bodywork becomes the RAM green with the render's shading kept, the gold Lotus decals go, and
the tyres and the helmet keep their own colours.
The masks are positioned by hand for that render. One picture serves both cars.

    python preview_ram.py "<AMS2>/Vehicles/Textures/CustomLiveries/Overrides/lotus_98t/F1_Season_1986/Previews/1986_Lotus11_preview.dds" <out dir>

Needs Pillow (>= 11.2, for DXT5 writing), numpy and scipy.
"""
import sys
import numpy as np
from scipy import ndimage
from PIL import Image, ImageDraw

SRC, OUT = sys.argv[1], sys.argv[2]
GREEN = np.array([18, 84, 54], float)   # the same deep green as paint_ram.py

im = Image.open(SRC).convert("RGBA")
a = np.asarray(im, float)
rgb, alpha = a[..., :3], a[..., 3]
W, H = im.size
luma = rgb.mean(axis=2)
sat = rgb.max(axis=2) - rgb.min(axis=2)

# What keeps its own colour: the four tyres and the driver's helmet. Positions are the render's, read off the 1986 Lotus preview.
keep = Image.new("L", (W, H), 0)
d = ImageDraw.Draw(keep)
for cx, cy, rx, ry in ((352, 440, 125, 132), (940, 490, 138, 152), (1472, 452, 118, 128), (510, 380, 40, 40)):
    d.ellipse((cx - rx, cy - ry, cx + rx, cy + ry), fill=255)
d.ellipse((700, 300, 830, 400), fill=255)                                                   # helmet
keep = np.asarray(keep) > 0

# Body paint: everything else that is dark and neutral, plus the gold Lotus decals on it.
gold = ndimage.binary_dilation((sat > 20) & (rgb[..., 0] > rgb[..., 2] + 8), iterations=2)
# The nose tip passes in front of the right-front wheel, whose rim is hidden: gold there is decal.
nose = Image.new("L", (W, H), 0)
ImageDraw.Draw(nose).ellipse((1472 - 118, 452 - 128, 1472 + 118, 452 + 128), fill=255)
nose_gold = (np.asarray(nose) > 0) & gold
paint = (~keep & (alpha > 0) & ((luma < 120) & (sat < 30) | gold)) | nose_gold
# Shading from the black paint's own light and dark; a decal takes the paint's mid-tone.
t = np.where(gold, 0.13, luma / 255.0)
tone = GREEN[None, None, :] * np.clip(0.55 + 2.6 * t, 0.4, 1.8)[..., None]
spec = np.clip((t - 0.35) * 1.6, 0, 1)[..., None]           # highlights stay highlights
new = tone * (1 - spec) + 255 * spec
rgb = np.where(paint[..., None], new, rgb).clip(0, 255)
# The rear wing is green like the body; its white Lotus lettering goes to the paint's mid-tone.
wing = Image.new("L", (W, H), 0)
ImageDraw.Draw(wing).polygon([(350, 200), (730, 205), (720, 330), (560, 335), (430, 330), (360, 300)], fill=255)
lettering = (np.asarray(wing) > 0) & (alpha > 0) & (luma > 110)
rgb[lettering] = GREEN * (0.55 + 2.6 * 0.13)

out = Image.fromarray(np.dstack([rgb, alpha]).astype(np.uint8), "RGBA")
out.save(f"{OUT}/1985_RAM_preview.dds", pixel_format="DXT5")
view = Image.new("RGBA", out.size, (40, 40, 48, 255))
view.alpha_composite(out)
view.convert("RGB").resize((W // 2, H // 2)).save(f"{OUT}/1985_RAM_preview_view.png")
print("ok")
