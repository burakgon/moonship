"""Writes Moonship's icon, the Icon Composer package tools/bundle.sh compiles:

   python3 tools/icon.py assets   ->  assets/Moonship.icon/{icon.json,Assets/*.svg}

A moon with a ship in orbit round it. The ring's far side passes behind the
moon and its near side in front; the ship is a warm light on the near side.
Every layer is a plain vector shape: the system lays its glass, light and
shadow over them. The field is the brand's ink in light and the system's own
dark field in dark, as Apple's apps do.
"""
import json
import math
import os
import shutil
import sys

# ---- geometry (1024 x 1024 canvas, y down) ----------------------------------
C = (512.0, 512.0)
MOON_R = 252.0
RING_RX, RING_RY, RING_TILT = 424.0, 126.0, math.radians(-20)
RING_W = 34.0
SHIP_T = 0.76 * math.pi          # where on the near side the ship is
SHIP_R, GLOW_R = 26.0, 128.0
LIGHT = (-0.55, -0.62)           # the light comes from the upper left
CRATERS = [(-0.38, -0.22, 0.21), (0.30, 0.16, 0.25), (0.14, -0.54, 0.10), (-0.20, 0.50, 0.11), (0.58, -0.26, 0.07)]


def num(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


def ring_point(t):
    x, y = RING_RX * math.cos(t), RING_RY * math.sin(t)
    c, s = math.cos(RING_TILT), math.sin(RING_TILT)
    return (C[0] + x * c - y * s, C[1] + x * s + y * c)


def ring_d(a, b, steps=180):
    pts = [ring_point(a + (b - a) * i / steps) for i in range(steps + 1)]
    return "M" + " L".join(f"{num(x)} {num(y)}" for x, y in pts)


def near_arc():
    """The near side's arc over the moon, and a little past its edge."""
    inside = [t for t in (math.pi * i / 720 for i in range(721)) if math.dist(ring_point(t), C) < MOON_R]
    return min(inside) - 0.06, SHIP_T


def circle_d(c, r):
    x, y = c
    return f"M{num(x - r)} {num(y)} A{num(r)} {num(r)} 0 1 0 {num(x + r)} {num(y)} A{num(r)} {num(r)} 0 1 0 {num(x - r)} {num(y)} Z"


def svg(body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">{body}</svg>\n'


def stroke(d, w):
    return f'<path d="{d}" fill="none" stroke="#000" stroke-width="{num(w)}" stroke-linecap="round" stroke-linejoin="round"/>'


def fill(d, rule="nonzero"):
    return f'<path d="{d}" fill="#000" fill-rule="{rule}"/>'


def build_assets():
    # The dark side: the moon less a disc moved toward the light.
    lit = (C[0] + LIGHT[0] * MOON_R * 0.30, C[1] + LIGHT[1] * MOON_R * 0.30)
    craters = "".join(fill(circle_d((C[0] + dx * MOON_R, C[1] + dy * MOON_R), r * MOON_R)) for dx, dy, r in CRATERS)
    ship = ring_point(SHIP_T)
    glow = (f'<defs><radialGradient id="g" cx="{num(ship[0])}" cy="{num(ship[1])}" r="{num(GLOW_R)}" gradientUnits="userSpaceOnUse">'
            '<stop offset="0" stop-color="#FFE7A8" stop-opacity="0.9"/><stop offset="0.28" stop-color="#FFB347" stop-opacity="0.38"/>'
            '<stop offset="1" stop-color="#FF8A3D" stop-opacity="0"/></radialGradient></defs>'
            f'<circle cx="{num(ship[0])}" cy="{num(ship[1])}" r="{num(GLOW_R)}" fill="url(#g)"/>')
    return {
        "ring-far.svg": svg(stroke(ring_d(0, 2 * math.pi, 360), RING_W)),
        "moon.svg": svg(fill(circle_d(C, MOON_R))),
        "craters.svg": svg(f'<clipPath id="m"><path d="{circle_d(C, MOON_R)}"/></clipPath><g clip-path="url(#m)">{craters}</g>'),
        "shade.svg": svg(f'<clipPath id="m"><path d="{circle_d(C, MOON_R)}"/></clipPath>'
                         f'<path clip-path="url(#m)" fill="#000" fill-rule="evenodd" d="{circle_d(C, MOON_R)} {circle_d(lit, MOON_R * 1.02)}"/>'),
        "ring-near.svg": svg(stroke(ring_d(*near_arc()), RING_W).replace('stroke-linecap="round"', 'stroke-linecap="butt"')),
        "glow.svg": svg(glow),
        "ship.svg": svg(fill(circle_d(ship, SHIP_R))),
    }


# ---- colours, per appearance -------------------------------------------------
def srgb(h, a=1.0):
    r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    return f"srgb:{r:.5f},{g:.5f},{b:.5f},{a:.5f}"


def gray(v, a=1.0):
    return f"gray:{v:.5f},{a:.5f}"


def gradient(top, bottom):
    return {"linear-gradient": [top, bottom], "orientation": {"start": {"x": 0.5, "y": 0}, "stop": {"x": 0.5, "y": 1}}}


def specialized(key, light, dark, tinted):
    out = [{"value": light}]
    if dark is not None:
        out.append({"appearance": "dark", "value": dark})
    if tinted is not None:
        out.append({"appearance": "tinted", "value": tinted})
    return {f"{key}-specializations": out}


def layer(name, fill_=None, opacity=None, glass=True):
    d = {"image-name": f"{name}.svg", "name": name, "glass": glass}
    if fill_:
        d.update(specialized("fill", *fill_))
    if opacity:
        d.update(specialized("opacity", *opacity))
    return d


def group(name, layers, shadow, specular=True):
    return {"layers": layers, "name": name, "shadow": {"kind": "neutral" if shadow else "none", "opacity": shadow},
            "specular": specular, "translucency": {"enabled": False, "value": 0.5}}


def icon():
    white = {"solid": srgb("FFFFFF")}
    ring_near = ({"solid": srgb("FFFFFF")}, {"solid": srgb("D3DEFF")}, {"solid": gray(1.0)})
    ring_far = ring_near
    return {
        "fill": {"automatic-gradient": srgb("4F7DFF")},
        "groups": [
            group("Ship", [layer("ship", ({"solid": srgb("FFF6DC")}, {"solid": srgb("FFF6DC")}, {"solid": gray(1.0)})),
                           layer("glow", None, (1.0, 1.0, 0.0), glass=False)], 0),
            group("Near side", [layer("ring-near", ring_near)], 0.35, specular=False),
            group("Moon", [
                layer("craters", ({"solid": srgb("8FA3EE")}, {"solid": srgb("7F92D9")}, {"solid": gray(0.5)}), (0.3, 0.32, 0.3), glass=False),
                layer("shade", ({"solid": srgb("2B46BE")}, {"solid": srgb("1E2A6E")}, {"solid": gray(0.3)}), (0.32, 0.62, 0.4), glass=False),
                layer("moon", ({"linear-gradient": [srgb("FFFFFF"), srgb("DCE3FF")], "orientation": {"start": {"x": 0.3, "y": 0.2}, "stop": {"x": 0.75, "y": 0.9}}},
                               {"linear-gradient": [srgb("F4F6FF"), srgb("B8C5F2")], "orientation": {"start": {"x": 0.3, "y": 0.2}, "stop": {"x": 0.75, "y": 0.9}}},
                               {"solid": gray(1.0)})),
            ], 0.5),
            group("Far side", [layer("ring-far", ring_far)], 0.2, specular=False),
        ],
        "supported-platforms": {"squares": ["macOS"]},
    }


def main(out_dir):
    pkg = os.path.join(out_dir, "Moonship.icon")
    shutil.rmtree(pkg, ignore_errors=True)
    os.makedirs(os.path.join(pkg, "Assets"))
    for name, body in build_assets().items():
        with open(os.path.join(pkg, "Assets", name), "w") as fh:
            fh.write(body)
    with open(os.path.join(pkg, "icon.json"), "w") as fh:
        json.dump(icon(), fh, indent=2)
        fh.write("\n")


if __name__ == "__main__":
    main(sys.argv[1])
