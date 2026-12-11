"""Writes Moonship's icon, the Icon Composer package tools/bundle.sh compiles:

   python3 tools/icon.py assets   ->  assets/Moonship.icon/{icon.json,Assets/*.svg}

The Apollo Lunar Module, cut out of a moon in its gibbous phase. The lander is
negative space (a real hole in the moon and in its shade), so every appearance
(light, dark, tinted, clear) shows it in the field's own colour; the gold descent
stage sits over the hole in light and dark and is hidden in tinted.
"""
import json
import math
import os
import shutil
import sys

# ---- geometry (1024 x 1024 canvas, y down) ----------------------------------
MOON_C, MOON_R = (512.0, 504.0), 340.0
LM_T = (512.0, 552.0, 0.78)            # translate x, y, scale of the lander's local units
SHADE_AXIS, SHADE_OFFSET = 40.0, 110.0  # dark side toward the lower right: light from the upper left

# Lander, local units, origin at the descent stage centre. Parts abut, never overlap,
# so an even-odd cut of all of them leaves one clean hole.
TUNNEL = [(-36, -298), (36, -298), (36, -268), (-36, -268)]
CABIN = [(-100, -268), (100, -268), (156, -212), (156, -118), (-156, -118), (-156, -212)]
STAGE = [(-156, -100), (156, -100), (204, -54), (204, 38), (156, 84), (-156, 84), (-204, 38), (-204, -54)]
BELL = [(-56, 84), (56, 84), (82, 146), (-82, 146)]
STRUT_L = [(-204, -24), (-204, 22), (-262, 170), (-304, 170)]
STRUT_R = [(204, -24), (304, 170), (262, 170), (204, 22)]
PAD_X, PAD_TOP, PAD_HALF, PAD_DEPTH = 283, 170, 56, 22


def num(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


def P(p):
    return (LM_T[0] + p[0] * LM_T[2], LM_T[1] + p[1] * LM_T[2])


def poly_d(pts):
    return "M " + " L ".join(f"{num(x)} {num(y)}" for x, y in pts) + " Z"


def pad_d(cx):
    a, b = P((cx - PAD_HALF, PAD_TOP)), P((cx + PAD_HALF, PAD_TOP))
    rx, ry = PAD_HALF * LM_T[2], PAD_DEPTH * LM_T[2]
    return (f"M {num(a[0])} {num(a[1])} L {num(b[0])} {num(b[1])} "
            f"A {num(rx)} {num(ry)} 0 0 1 {num(a[0])} {num(a[1])} Z")


def pad_poly(cx, n=48):
    pts = [(cx - PAD_HALF, PAD_TOP), (cx + PAD_HALF, PAD_TOP)]
    pts += [(cx + PAD_HALF * math.cos(math.pi * i / n), PAD_TOP + PAD_DEPTH * math.sin(math.pi * i / n))
            for i in range(1, n)]
    return [P(p) for p in pts]


def lander_parts():
    """(exact path, polygon for clipping) per part."""
    out = [(poly_d([P(p) for p in q]), [P(p) for p in q])
           for q in (TUNNEL, CABIN, STAGE, BELL, STRUT_L, STRUT_R)]
    out += [(pad_d(-PAD_X), pad_poly(-PAD_X)), (pad_d(PAD_X), pad_poly(PAD_X))]
    return out


def circle_d(c, r):
    x, y = c
    return (f"M {num(x + r)} {num(y)} A {num(r)} {num(r)} 0 1 1 {num(x - r)} {num(y)} "
            f"A {num(r)} {num(r)} 0 1 1 {num(x + r)} {num(y)} Z")


def arc(r, a, b, m):
    cross = (m[0] - a[0]) * (b[1] - m[1]) - (m[1] - a[1]) * (b[0] - m[0])
    return f"A {num(r)} {num(r)} 0 0 {1 if cross > 0 else 0} {num(b[0])} {num(b[1])}"


def shade_d(lit_c):
    """The moon's disc minus the lit disc (same radius): the dark side, a lune."""
    (x1, y1), (x2, y2), r = MOON_C, lit_c, MOON_R
    dx, dy = x2 - x1, y2 - y1
    d = math.hypot(dx, dy)
    h = math.sqrt(r * r - d * d / 4)
    mx, my = (x1 + x2) / 2, (y1 + y2) / 2
    p1 = (mx + h * dy / d, my - h * dx / d)
    p2 = (mx - h * dy / d, my + h * dx / d)
    ax, ay = -dx / d, -dy / d                      # from the lit centre toward the dark limb
    outer = (x1 + r * ax, y1 + r * ay)             # the moon's limb, midway along the dark side
    inner = (x2 + r * ax, y2 + r * ay)             # the terminator, midway
    # each arc below 180 degrees: split at the midpoints
    def mid(c, a, b):
        ang = math.atan2((a[1] + b[1]) / 2 - c[1], (a[0] + b[0]) / 2 - c[0])
        return (c[0] + r * math.cos(ang), c[1] + r * math.sin(ang))
    s = f"M {num(p1[0])} {num(p1[1])} "
    s += arc(r, p1, outer, mid(MOON_C, p1, outer)) + " " + arc(r, outer, p2, mid(MOON_C, outer, p2)) + " "
    s += arc(r, p2, inner, mid(lit_c, p2, inner)) + " " + arc(r, inner, p1, mid(lit_c, inner, p1)) + " Z"
    return s


def clip(subject, clipper):
    """Sutherland-Hodgman against a convex polygon wound clockwise on screen."""
    def inside(p, a, b):
        return (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0

    def hit(p, q, a, b):
        den = (p[0] - q[0]) * (a[1] - b[1]) - (p[1] - q[1]) * (a[0] - b[0])
        u = ((p[0] - a[0]) * (a[1] - b[1]) - (p[1] - a[1]) * (a[0] - b[0])) / den
        return (p[0] + u * (q[0] - p[0]), p[1] + u * (q[1] - p[1]))

    out = subject
    for i in range(len(clipper)):
        a, b = clipper[i], clipper[(i + 1) % len(clipper)]
        inp, out = out, []
        if not inp:
            break
        s = inp[-1]
        for e in inp:
            if inside(e, a, b):
                if not inside(s, a, b):
                    out.append(hit(s, e, a, b))
                out.append(e)
            elif inside(s, a, b):
                out.append(hit(s, e, a, b))
            s = e
    return out


def outset(pts, d):
    """Convex polygon, wound clockwise on screen, pushed out by d."""
    n = len(pts)
    lines = []
    for i in range(n):
        (x1, y1), (x2, y2) = pts[i], pts[(i + 1) % n]
        L = math.hypot(x2 - x1, y2 - y1)
        nx, ny = (y2 - y1) / L, -(x2 - x1) / L      # outward for clockwise-on-screen winding
        lines.append(((x1 + nx * d, y1 + ny * d), (x2 + nx * d, y2 + ny * d)))
    out = []
    for i in range(n):
        (p1, p2), (p3, p4) = lines[i - 1], lines[i]
        den = (p1[0] - p2[0]) * (p3[1] - p4[1]) - (p1[1] - p2[1]) * (p3[0] - p4[0])
        u = ((p1[0] - p3[0]) * (p3[1] - p4[1]) - (p1[1] - p3[1]) * (p3[0] - p4[0])) / den
        out.append((p1[0] + u * (p2[0] - p1[0]), p1[1] + u * (p2[1] - p1[1])))
    return out


def area(pts):
    return abs(sum(pts[i][0] * pts[i - 1][1] - pts[i - 1][0] * pts[i][1] for i in range(len(pts)))) / 2


def svg(d):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">\n'
            f'  <path fill="#FFFFFF" fill-rule="evenodd" d="{d}"/>\n</svg>\n')


def build_assets():
    parts = lander_parts()
    hole = " ".join(d for d, _ in parts)
    a = math.radians(SHADE_AXIS)
    lit_c = (MOON_C[0] - SHADE_OFFSET * math.cos(a), MOON_C[1] - SHADE_OFFSET * math.sin(a))
    lit_poly = [(lit_c[0] + MOON_R * math.cos(2 * math.pi * i / 360),
                 lit_c[1] + MOON_R * math.sin(2 * math.pi * i / 360)) for i in range(360)]
    # Shade minus lander = shade XOR part XOR (part within the lit disc), for each part
    # that reaches into the shade; parts wholly on the lit side cancel and are left out.
    shade = shade_d(lit_c)
    for d, pts in parts:
        lit_part = clip(pts, lit_poly)
        if len(lit_part) >= 3 and abs(area(lit_part) - area(pts)) < 0.01:
            continue
        shade += " " + d
        if len(lit_part) >= 3 and area(lit_part) > 0.01:
            shade += " " + poly_d(lit_part)
    # The gold overlay is the stage outset a little, so no sliver of the hole's
    # edge shows around it.
    stage = poly_d(outset([P(p) for p in STAGE], 1.5))
    return {
        "moon.svg": svg(circle_d(MOON_C, MOON_R) + " " + hole),
        "shade.svg": svg(shade),
        "stage.svg": svg(stage),
    }


# ---- document -----------------------------------------------------------------
def srgb(h, a=1.0):
    h = h.lstrip("#")
    r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    return f"srgb:{r:.5f},{g:.5f},{b:.5f},{a:.5f}"


def gray(v, a=1.0):
    return f"gray:{v:.5f},{a:.5f}"


def gradient(top, bottom):
    return {"linear-gradient": [srgb(top), srgb(bottom)],
            "orientation": {"start": {"x": 0.5, "y": 0}, "stop": {"x": 0.5, "y": 1}}}


def per_appearance(light, dark, tinted):
    return [{"value": light}, {"appearance": "dark", "value": dark},
            {"appearance": "tinted", "value": tinted}]


GOLD = "#f4b63f"

DOC = {
    "fill-specializations": [
        {"value": gradient("#4f7dff", "#233ab0")},               # ink #4f7dff at the top, deepening
        {"appearance": "dark", "value": gradient("#141933", "#000000")},  # toward OLED black
    ],
    "groups": [
        {
            "name": "Descent stage",
            "layers": [{
                "name": "Stage",
                "image-name": "stage.svg",
                "glass": True,
                "fill-specializations": per_appearance({"solid": srgb(GOLD)}, {"solid": srgb(GOLD)},
                                                       {"solid": gray(0.6)}),
                "hidden-specializations": [{"value": False}, {"appearance": "tinted", "value": True}],
            }],
            "shadow": {"kind": "none", "opacity": 0},
            "specular": True,
            "translucency": {"enabled": False, "value": 0.5},
        },
        {
            "name": "Moon",
            "layers": [
                {
                    "name": "Dark side",
                    "image-name": "shade.svg",
                    "glass": False,
                    "fill-specializations": per_appearance({"solid": srgb("#22368f")},
                                                           {"solid": srgb("#2a3a80")},
                                                           {"solid": gray(0.35)}),
                    "opacity-specializations": per_appearance(0.3, 0.5, 0.35),
                },
                {
                    "name": "Moon",
                    "image-name": "moon.svg",
                    "glass": True,
                    "fill-specializations": per_appearance({"solid": srgb("#f3f6ff")},
                                                           {"solid": srgb("#e9eeff")},
                                                           {"solid": gray(1.0)}),
                },
            ],
            "shadow": {"kind": "neutral", "opacity": 0.45},
            "specular": True,
            "translucency": {"enabled": False, "value": 0.5},
        },
    ],
    "supported-platforms": {"squares": ["macOS"]},
}


def main(out_dir):
    pkg = os.path.join(out_dir, "Moonship.icon")
    if os.path.exists(pkg):
        shutil.rmtree(pkg)
    os.makedirs(os.path.join(pkg, "Assets"))
    for name, text in build_assets().items():
        with open(os.path.join(pkg, "Assets", name), "w") as fh:
            fh.write(text)
    with open(os.path.join(pkg, "icon.json"), "w") as fh:
        fh.write(json.dumps(DOC, indent=2, sort_keys=True, separators=(",", " : ")) + "\n")
    print(pkg)


if __name__ == "__main__":
    main(sys.argv[1])
