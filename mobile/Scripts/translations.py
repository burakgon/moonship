#!/usr/bin/env python3
"""Check keys emitted by Swift against the Turkish resources actually shipped."""

from collections import defaultdict
import json
from pathlib import Path
import plistlib
import re
import sys


def keys(directory, sources=None):
    tables = defaultdict(set)
    for path in directory.glob("Objects-normal/*/*.stringsdata"):
        if sources is not None and path.stem not in sources:
            continue
        extracted = json.loads(path.read_bytes())
        for table, entries in extracted.get("tables", {}).items():
            tables[table].update(entry["key"] for entry in entries if entry.get("key"))
    if not tables["Localizable"]:
        raise SystemExit(f"No extracted keys in {directory}. Build with SWIFT_EMIT_LOC_STRINGS=YES.")
    return tables


def fields(text):
    return re.findall(r"%[-+ #0-9.]*[hlLztj]*[diuoxXfFeEgGaAcCsSp@%]|\$\{[^}]*\}", text)


def check(bundle, tables):
    with (bundle / "Info.plist").open("rb") as stream:
        descriptions = {k for k in plistlib.load(stream) if k.endswith("UsageDescription")}
    if descriptions:
        tables["InfoPlist"].update(descriptions)
    for table, required in sorted(tables.items()):
        file = bundle / "tr.lproj" / (table + ".strings")
        with file.open("rb") as stream:
            entries = plistlib.load(stream)
        missing = required.difference(entries)
        if missing:
            raise SystemExit(f"Missing in {file}: {sorted(missing)!r}")
        for key, value in entries.items():
            if not value.strip() or fields(key) != fields(value):
                raise SystemExit(f"Check translation in {file}: {key!r}")
        print(f"Turkish • {bundle.name} {table} • {len(required)} Swift and bundle keys, {len(entries)} translations")


def main(app):
    build = app.parents[2] / "Intermediates.noindex"
    phone = app.parent.name
    watch = phone.replace("iphoneos", "watchos").replace("iphonesimulator", "watchsimulator")
    products = build / "Moonship.build"
    tables = keys(products / phone / "Moonship.build")
    bridge = keys(build / "MoonshipBridge.build" / phone / "MoonshipBridge-t.build")
    for table, entries in bridge.items():
        tables[table].update(entries)
    # Only the session and its controls are embedded. The standalone
    # OpenScreens library, onboarding and application settings stay outside
    # this app. Check against keys emitted by the pinned Swift targets.
    screens = build / "OpenScreensKit.build" / phone
    for directory, sources in [
        (screens / "OpenScreensUI-t.build", """
            ConnectionSettingsForm ExternalDisplay+iOS FileBrowser FileBrowserView
            FileTransferOverlay KeyboardInput+iOS LaptopDeck+iOS RemoteSession SessionControls
            SessionScreen+iOS SessionStatusOverlay SessionView TrackpadDeck+iOS TrackpadSurface+iOS
            TypeTextSheet
        """),
        (screens / "OpenScreensCore-t.build", """
            AppSettings Computer ConnectionSettings DevicePosture KnownHostsStore RDPMessages
            RemoteKeys SFTPClient SFTPPacket SFTPTransfer SFTPTypes SSHChannelStream SSHClient
            SSHError SSHHandshakeHandler SSHKeyExchangeGate SecretStorage SwipeGesture WakeOnLAN
        """),
        (build / "rootshellVNC.build" / phone / "rootshellVNC-t.build", """
            ConnectionStatusOverlay RemoteCommand RemoteInteractionView RemoteMenuShortcut
            RemoteScreenView RemoteTouchGestures VNCConfiguration VNCError VNCFileTransferViews
            VNCFileTransfers VNCSession
        """),
    ]:
        for table, entries in keys(directory, set(sources.split())).items():
            tables[table].update(entries)
    check(app, tables)
    check(app / "PlugIns/MoonshipLive.appex", keys(products / phone / "MoonshipLive.build"))
    check(app / "Watch/MoonshipWatch.app", keys(products / watch / "MoonshipWatch.build"))


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
