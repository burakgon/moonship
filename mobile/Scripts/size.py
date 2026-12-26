#!/usr/bin/env python3
"""Attribute live symbols in the signed arm64 phone link map.

The linker can inline or merge specializations into other objects. This
is a repeatable attribution of live symbol bytes, not a claim about ZIP
sizes or the difference after deleting a package.
"""

import argparse
from collections import Counter
from pathlib import Path
import re

root = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser()
parser.add_argument("--derived", type=Path, default=root / "target/ios")
derived = parser.parse_args().derived / "Build"
product = derived / "Products/Release-iphoneos/Moonship.app"
folder = derived / "Intermediates.noindex/Moonship.build/Release-iphoneos/Moonship.build"
link = folder / "Moonship-LinkMap-normal-arm64.txt"
names = {}
totals = Counter()


def module(path):
    obj = Path(path).stem
    if "libmoonship_mobile.a(" in path:
        return "Rust engine"
    if "libmoonship_draw.a(" in path:
        return "Diagrams and formulas"
    if "libmoonship_tailnet.a(" in path:
        return "Tailscale network"
    if obj.startswith("Mosh"):
        return "swift-mosh"
    if obj in {"OpenScreensCore", "OpenScreensUI", "RDP"}:
        return "OpenScreens"
    if obj == "rootshellVNC" or obj.startswith("RFB"):
        return "rootshellVNC"
    if obj == "BigInt":
        return "BigInt"
    if obj in {"NIOSSL", "CNIOBoringSSL", "CNIOBoringSSLShims"}:
        return "swift-nio-ssl"
    if obj == "NIOSSH":
        return "swift-nio-ssh"
    if obj == "NIOTransportServices":
        return "swift-nio-transport-services"
    if obj in {"DequeModule", "InternalCollectionsUtilities", "SpanPreview", "OrderedCollections"}:
        return "swift-collections"
    if obj in {"Atomics", "_AtomicsShims"}:
        return "swift-atomics"
    if obj in {"SystemPackage", "CSystem"}:
        return "swift-system"
    if obj in {"Crypto", "CryptoExtras"}:
        return "swift-crypto"
    if obj == "SwiftASN1":
        return "swift-asn1"
    if obj.startswith(("NIO", "CNIO", "_NIO")):
        return "swift-nio"
    if obj in {"MoonshipBridge", "MoonshipLink"}:
        return obj
    if "Moonship.build/Objects-normal" in path:
        return "Moonship iOS"
    return "System and linker"


with link.open(encoding="utf-8", errors="replace") as stream:
    for line in stream:
        if line.startswith("# Dead Stripped"):
            break
        if match := re.match(r"^\[\s*(\d+)\] (.+)", line):
            names[int(match[1])] = module(match[2])
        if match := re.match(r"^0x[\da-fA-F]+\s+0x([\da-fA-F]+)\s+\[\s*(\d+)\]", line):
            totals[names[int(match[2])]] += int(match[1], 16)
if not totals["Moonship iOS"] or not totals["swift-nio"]:
    raise SystemExit("No live symbols found in the phone link map")

for name, size in totals.most_common():
    print(f"{name:<34}{size:>11,} bytes")
external = sum(v for k, v in totals.items() if k.startswith("swift-") or k in {"OpenScreens", "rootshellVNC", "BigInt"})
print(f"{'All packages from Git':<34}{external:>11,} bytes")
print(f"{'Signed iOS executable':<34}{(product/'Moonship').stat().st_size:>11,} bytes")
print(f"{'Bundle files, extensions included':<34}{sum(p.stat().st_size for p in product.rglob('*') if p.is_file()):>11,} bytes")
