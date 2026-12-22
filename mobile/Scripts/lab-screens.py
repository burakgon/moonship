#!/usr/bin/env python3
"""What the lab's computer shares: stand-ins its Direct helper draws itself.

    lab-screens.py FOLDER SET

FOLDER is the lab's own (`.moonship-check.*`, where direct-fixture.sh runs the
helper). SET is one of:

    main        a display, three windows, a browser page and a simulator
    many        main with enough windows to scroll
    long        main, and windows with names longer than a narrow list is wide
    viewonly    main, and the pointer and the keyboard are not allowed
    none        nothing at all
    permission  macOS has not allowed screen recording
    gone        main without its first window: closed while it is shown
    resized     main with that window in another shape
    covered     main, and that window takes no input
    broken      main, and that window is listed but not handed over
    wide, tall  one window far wider, or far taller, than any screen

The helper reads the list anew each time it is asked, and while one of them is
shown. It is written in one step, so a half of it is never read. Nothing here
is this Mac's own: no real screen, window or name.
"""

import json
import os
import pathlib
import sys

WINDOW = "window-safari"


def surface(id, kind, name, title, width, height):
    return {"id": id, "kind": kind, "name": name, "title": title, "width": width, "height": height}


def main_set():
    return [
        surface("display-studio", "display", "Studio Display", "", 2560, 1440),
        surface(WINDOW, "window", "Safari", "localhost:5173", 1280, 800),
        surface("window-simulator", "window", "Simulator", "iPhone 17 · iOS 27.2", 456, 972),
        surface("window-xcode", "window", "Xcode", "orbit · row.rs", 1720, 1080),
        surface("page-orbit", "browser", "Moonship", "orbit · Frame times", 1280, 800),
        surface("simulator-phone", "simulator", "iPhone 17", "iOS 27.2", 1206, 2622),
    ]


def shared(name):
    sources = main_set()
    first = next(source for source in sources if source["id"] == WINDOW)
    state, allows = "available", True
    if name == "many":
        titles = ["Notes", "Mail", "Preview", "Figma", "Music", "Maps", "Books", "Numbers", "Keynote", "Pages"]
        sources[4:4] = [
            surface(f"window-{title.lower()}", "window", title, f"{title} · {n}", 900 + n * 40, 700)
            for n, title in enumerate(titles, 1)
        ]
    elif name == "long":
        sources[2:2] = [
            surface("window-code", "window", "Visual Studio Code", "row.rs · orbit", 1512, 982),
            surface("window-slides", "window", "Microsoft PowerPoint", "Frame times.pptx", 2560, 1410),
            surface("window-settings", "window", "System Settings", "Displays", 723, 1018),
            surface("window-chrome", "window", "Google Chrome", "Pull requests · orbit", 1440, 900),
        ]
    elif name == "viewonly":
        allows = False
    elif name == "none":
        sources = []
    elif name == "permission":
        state, sources = "permission", []
    elif name == "gone":
        sources.remove(first)
    elif name == "resized":
        first["width"], first["height"] = 900, 1100
    elif name == "covered":
        # The helper takes no input for an id that ends so; the first is there too.
        sources.insert(1, {**first, "id": WINDOW + "-covered", "title": "Covered"})
    elif name == "broken":
        # And of one that ends so it gives no picture.
        sources.insert(1, {**first, "id": WINDOW + "-broken", "title": "Not handed over"})
    elif name == "wide":
        first["width"], first["height"], first["title"] = 3440, 400, "A very wide window"
    elif name == "tall":
        first["width"], first["height"], first["title"] = 300, 2000, "A very tall window"
    elif name != "main":
        sys.exit(f"lab-screens.py: no set {name}")
    return {"state": state, "allowsInput": allows, "sources": sources}


def write(folder, name):
    folder = pathlib.Path(folder).resolve()
    if not folder.name.startswith(".moonship-check.") or not (folder / "Direct").is_dir():
        sys.exit("lab-screens.py: not the folder of a lab with Moonship Direct")
    ready = folder / "screens.json.new"
    ready.write_text(json.dumps(shared(name), ensure_ascii=False))
    os.replace(ready, folder / "screens.json")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    write(*sys.argv[1:])
