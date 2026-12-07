"""Paints the 1985 RAM-Hart (Skoal Bandit) liveries, 1985_RAM9.dds and 1985_RAM10.dds, on the
Lotus 98T's body-texture layout.

The 98T has no paint template, so the layout comes from the F1_Season_1986 skinpack's own Lotus:
its decals and pinstripes are removed (paint is flat; bare carbon keeps its weave, refilled from
whole weave periods away), and the RAM is painted over it from period photographs:

- deep green all over, wings included;
- white around the cockpit and down the body sides, ending in a diagonal lime stripe, with
  "SKOAL" in green on the white;
- the sidepods carry a white "SKOAL" over a boxed "BANDIT";
- the number is black on white: a roundel on the nose and beside the cockpit;
- "RIZLA+" on the nose sides, "radar" on the nose, "Newsweek" on the rear wing.

Where each thing goes is read off the Lotus's own decals: its "John Player Special" strips are
the body sides (front at the top of the sheet, the cockpit beside the driver's name, the inner
edge uppermost on the car), the "DeLonghi" panels the sidepods, the "elf / 11" trapezoid the nose.
Lettering uses Windows fonts as stand-ins for the sponsors' own.

    python paint_ram.py "<AMS2>/Vehicles/Textures/CustomLiveries/Overrides/lotus_98t/F1_Season_1986/1986_Lotus11.dds" <out dir>

Needs Pillow (>= 11.2, for DXT1 writing), numpy and scipy, and the Windows fonts Arial Black,
Arial Bold, Arial Italic and Georgia Bold.
"""
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage

SRC = sys.argv[1]   # 1986_Lotus11.dds
OUT = sys.argv[2]   # output folder
FONTS = "C:/Windows/Fonts/"

GREEN = (18, 84, 54)        # the RAM's deep green, read off the photographs
WHITE = (242, 242, 236)
LIME = (168, 200, 62)       # the stripe edging the white
BLACK = (18, 18, 18)
RED = (200, 32, 38)

src = np.asarray(Image.open(SRC).convert("RGB"), float)
luma = src.mean(axis=2)
sat = src.max(axis=2) - src.min(axis=2)
# Gold and the coloured logos are saturated; the few white ones are bright. The carbon weave is
# neutral grey and never as bright, so it is left alone.
decal = (sat > 12) | (luma > 110)
decal = ndimage.binary_dilation(decal, iterations=2)

# Paint is perfectly flat; carbon is not. Local variance tells them apart.
_, (iy, ix) = ndimage.distance_transform_edt(decal, return_indices=True)
cl = src[iy, ix].mean(axis=2)
mean = ndimage.uniform_filter(cl, 15)
sd = np.sqrt((ndimage.uniform_filter(cl * cl, 15) - mean * mean).clip(0))
carbon = ndimage.binary_opening(ndimage.binary_closing(sd > 3, iterations=6), iterations=4)
carbon = ndimage.binary_fill_holes(carbon)
# The wings are painted green on the RAM; only the parts that are carbon on any car (the dark
# panels top left of the sheet) stay bare.
yy, xx = np.mgrid[0:src.shape[0], 0:src.shape[1]]
carbon &= (xx < 1300) & (yy < 820)
# A logo on carbon is filled with weave copied from a whole number of periods away (the weave
# repeats every 4 px both ways), so no ghost of the logo is left in the pattern.
hole = ndimage.binary_dilation(decal, iterations=3) & carbon
good = carbon & ~hole
weave = src.copy()
left = hole.copy()
for k in range(1, 300):
    for dy, dx in ((0, 4 * k), (0, -4 * k), (4 * k, 0), (-4 * k, 0)):
        take = left & np.roll(good, (dy, dx), axis=(0, 1))
        weave[take] = np.roll(src, (dy, dx), axis=(0, 1))[take]
        left &= ~take
    if not left.any():
        break
base = np.where(carbon[..., None], weave, np.array(GREEN, float)[None, None, :])
base = base.clip(0, 255).astype(np.uint8)


def text_img(text, font, size, fill, pad=4):
    f = ImageFont.truetype(FONTS + font, size)
    l, t, r, b = f.getbbox(text)
    im = Image.new("RGBA", (r - l + 2 * pad, b - t + 2 * pad), (0, 0, 0, 0))
    ImageDraw.Draw(im).text((pad - l, pad - t), text, font=f, fill=fill)
    return im


def boxed(im, colour, border):
    """`im` inside a rectangle outline, as the BANDIT lettering is."""
    g = border * 3
    out = Image.new("RGBA", (im.width + 2 * g, im.height + 2 * g), (0, 0, 0, 0))
    ImageDraw.Draw(out).rectangle((0, 0, out.width - 1, out.height - 1), outline=colour, width=border)
    out.alpha_composite(im, (g, g))
    return out


def place(canvas, text, font, box, fill, rot=0, box_border=0):
    """Draws `text` fitted into box (x0, y0, x1, y1), rotated by `rot` degrees (PIL sense:
    positive = anticlockwise)."""
    x0, y0, x1, y1 = box
    bw, bh = x1 - x0, y1 - y0
    for size in range(400, 6, -2):
        im = text_img(text, font, size, fill)
        if box_border:
            im = boxed(im, fill, max(2, size // box_border))
        r = im.rotate(rot, expand=True)
        if r.width <= bw and r.height <= bh:
            break
    canvas.paste(r, (x0 + (bw - r.width) // 2, y0 + (bh - r.height) // 2), r)


def roundel(canvas, number, centre, radius, rot):
    """A black number on a white disc."""
    cx, cy = centre
    ImageDraw.Draw(canvas).ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=WHITE)
    s = int(radius * 1.25)
    place(canvas, number, "ariblk.ttf", (cx - s // 2, cy - s // 2, cx + s // 2, cy + s // 2), BLACK, rot)


def white_side(draw, inner, outer):
    """The white over the body side beside the cockpit, ending in a diagonal lime stripe.

    The strip runs the car's length down the sheet; its inner edge is the top of the side. At the
    front of the cockpit the white covers the whole side, and the boundary climbs diagonally
    towards the rear, where only the top edge is white — the run of the stripe in the photographs.
    """
    front, rear = 860, 1330
    diag_front, diag_rear = 1000, rear     # where the boundary meets the outer / inner edge
    poly = [(inner, front), (outer, front), (outer, diag_front), (inner, diag_rear)]
    draw.polygon(poly, fill=WHITE)
    # The lime stripe just outside the white, along the diagonal.
    draw.polygon([(outer, diag_front), (inner, diag_rear), (inner, diag_rear + 34),
                  (outer, diag_front + 34)], fill=LIME)
    draw.polygon(poly, fill=WHITE)   # white over the stripe's top edge, so the stripe is clean


def livery(number, driver):
    canvas = Image.fromarray(base.copy(), "RGB")
    d = ImageDraw.Draw(canvas)
    # Body sides (the long strips) and the cockpit surround between them.
    white_side(d, inner=660, outer=420)
    white_side(d, inner=860, outer=1100)
    d.rectangle((660, 860, 860, 1330), fill=WHITE)
    num = str(number)

    # "SKOAL" in green on the white, along each body side.
    # Kept near the top edge, where the white reaches furthest back before the diagonal.
    place(canvas, "SKOAL", "ariblk.ttf", (545, 985, 655, 1160), GREEN, rot=-90)
    place(canvas, "SKOAL", "ariblk.ttf", (865, 985, 975, 1160), GREEN, rot=90)
    # The number, black on the white beside the cockpit's front, and a roundel on the nose.
    place(canvas, num, "ariblk.ttf", (480, 868, 640, 975), BLACK, rot=-90)
    place(canvas, num, "ariblk.ttf", (880, 868, 1040, 975), BLACK, rot=90)
    roundel(canvas, num, (760, 712), 58, rot=180)
    # Driver name on the cockpit surround.
    place(canvas, driver, "ariali.ttf", (662, 1000, 712, 1215), GREEN, rot=-90)
    place(canvas, driver, "ariali.ttf", (808, 1000, 858, 1215), GREEN, rot=90)
    # Nose: "radar" on top, "RIZLA+" down each side.
    place(canvas, "radar", "arialbd.ttf", (690, 560, 830, 640), WHITE, rot=180)
    place(canvas, "RIZLA+", "arialbd.ttf", (480, 420, 570, 800), WHITE, rot=-90)
    place(canvas, "RIZLA+", "arialbd.ttf", (950, 420, 1040, 800), WHITE, rot=90)
    # Engine cover sides, behind the white: the engine.
    place(canvas, "HART", "ariblk.ttf", (480, 1420, 560, 1680), WHITE, rot=-90)
    place(canvas, "HART", "ariblk.ttf", (960, 1420, 1040, 1680), WHITE, rot=90)
    # Sidepods: a big white SKOAL over a boxed BANDIT.
    place(canvas, "SKOAL", "ariblk.ttf", (95, 830, 200, 1330), WHITE, rot=-90)
    place(canvas, "BANDIT", "ariblk.ttf", (30, 860, 100, 1300), WHITE, rot=-90, box_border=14)
    place(canvas, "SKOAL", "ariblk.ttf", (1320, 830, 1425, 1330), WHITE, rot=90)
    place(canvas, "BANDIT", "ariblk.ttf", (1420, 860, 1490, 1300), WHITE, rot=90, box_border=14)
    # Rear wing upper surface and the front wing.
    place(canvas, "Newsweek", "georgiab.ttf", (1560, 1230, 2010, 1420), WHITE)
    place(canvas, "SKOAL BANDIT", "ariblk.ttf", (1560, 1450, 2010, 1540), WHITE)
    place(canvas, "SKOAL BANDIT", "ariblk.ttf", (1560, 1720, 2020, 1800), WHITE)
    # Rear wing endplates (upside down on the sheet, like the Lotus's Goodyear lettering), with
    # the red sponsor roundels the photographs show on them.
    for x0 in (1340, 1740):
        place(canvas, "SKOAL", "ariblk.ttf", (x0, 230, x0 + 260, 330), WHITE, rot=180)
        for cx in (x0 + 70, x0 + 190):
            ImageDraw.Draw(canvas).ellipse((cx - 34, 120 - 34, cx + 34, 120 + 34), fill=RED)
    return canvas


for number, driver in ((9, "Manfred Winkelhock"), (10, "Philippe Alliot")):
    im = livery(number, driver)
    im.resize((1024, 1024)).save(f"{OUT}/1985_RAM{number}_view.png")
    im.convert("RGBA").save(f"{OUT}/1985_RAM{number}.dds", pixel_format="DXT1")
    print("wrote", number)
