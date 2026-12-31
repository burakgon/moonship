"""Has a page of Chromium's drawn on its own ground, in the framework that
tools/chromium.sh puts into the App.

    python3 -I tools/chromium-ground.py "Chromium Embedded Framework"

A page that says no colour of its own has white behind it in every browser,
or #121212 where it follows a dark system. CEF takes that away from each page
in a window of Chrome's kind: it calls ContentsWebView::SetBackgroundVisible
with false as it makes one (ChromeBrowserHostImpl::CreateBrowser), for windows
that let the desktop through. What lies behind shows then, which is the grey of
Chrome's dark toolbar under the page's black words, until the page is loaded
again. No setting of CEF's changes it (chromiumembedded/cef#3891, open since
2025), so that one call says true here: one instruction, before the framework
is signed.

The place is known by what stands around it and by what is called there, and
has to be the only one. Else nothing is changed and the build ends: look for
the two functions in the new CEF (docs/adr/0008-chromium-in-the-app.md).
"""
import struct
import sys

# Instructions of arm64, each with the bits that count: which registers are
# used, how far a call goes and where a field lies are the compiler's.
CALL = (0xFC000000, 0x94000000)
# The browser is made for the view, and the page in front of it is asked for.
BEFORE = [
    (0xFFE0FFFF, 0xAA0003E0),  # mov x0, x_
    (0xFFE0FFFF, 0xAA0003E1),  # mov x1, x_
    CALL,
    (0xFFC0001F, 0xF9400000),  # ldr x0, [x_, #_]
    CALL,
]
FALSE, TRUE = 0x52800001, 0x52800021  # mov w1, #0 and #1
# SetBackgroundVisible keeps what it is told, and paints anew where the view is
# in a window.
CALLED = [
    (0xFFC003FF, 0x39000001),  # strb w1, [x0, #_]
    (0xFFFFFFFF, 0xF9400008),  # ldr x8, [x0]
    (0xFFC003FF, 0xF9400108),  # ldr x8, [x8, #_]
    (0xFFFFFFFF, 0xD63F0100),  # blr x8
    (0xFF00001F, 0xB4000000),  # cbz x0, _
]


def fits(data, at, shape):
    if at < 0 or at + 4 * len(shape) > len(data):
        return False
    words = struct.unpack_from(f"<{len(shape)}I", data, at)
    return all(word & bits == value for word, (bits, value) in zip(words, shape))


def called(data, at):
    """Where the call at this place goes."""
    offset = struct.unpack_from("<I", data, at)[0] & 0x3FFFFFF
    return at + 4 * (offset - (1 << 26) if offset >> 25 else offset)


def places(data):
    told, at = struct.pack("<I", FALSE), -1
    while (at := data.find(told, at + 1)) >= 0:
        if at % 4 == 0 and fits(data, at - 4 * len(BEFORE), BEFORE) and fits(data, at + 4, [CALL]):
            # The function begins with keeping its registers.
            begins = called(data, at + 4)
            if any(fits(data, begins + 4 * skip, CALLED) for skip in range(8)):
                yield at


def main(path):
    with open(path, "r+b") as file:
        data = file.read()
        if data[:8] != struct.pack("<II", 0xFEEDFACF, 0x0100000C):
            sys.exit(f"{path} is no program for Apple silicon alone")
        found = list(places(data))
        if len(found) != 1:
            sys.exit(f"CEF takes a page's ground away at {len(found)} places of {path}, not at one: see tools/chromium-ground.py")
        file.seek(found[0])
        file.write(struct.pack("<I", TRUE))
    print(f"Pages have their own ground (at {found[0]:#x})")


if __name__ == "__main__":
    main(*sys.argv[1:])
