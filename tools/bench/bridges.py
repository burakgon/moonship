"""CLI wall time on one LAN, with warm servers, from the caller's point of view.

Use ONLY with disposable profiles. Each named target must already be running
'stty raw -echo; exec cat'. The test writes unique lines and reads them back.
Forward the two peers' private server sockets over an established SSH session.
Set HERDR_SOCKET_PATH and the appropriate isolated HOME / XDG variables.
For T3, link one private environment via localhost on the SSH tunnel first.
No configuration, session creation or shutdown happens here.
"""
import argparse
import json
import math
import os
import random
import secrets
import subprocess
import time


def run(*args):
    return subprocess.check_output(args, stdin=subprocess.DEVNULL, timeout=15)


def cli_probe(listing, send, read):
    def ask():
        if not run(*listing).strip():
            raise RuntimeError("Expected an active workspace")

    def echo():
        marker = secrets.token_hex(5)
        end = time.monotonic() + 8
        run(*send, marker + "\r\n")
        while marker.encode() not in run(*read):
            if time.monotonic() > end:
                raise RuntimeError("Did not see PTY echo")
    return ask, echo


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--rounds", type=int, default=50)
    p.add_argument("--moonship", nargs=3, metavar=("EXE", "BRIDGE", "ID"))
    p.add_argument("--herdr", nargs=2, metavar=("EXE", "PANE"))
    p.add_argument("--rex", nargs=3, metavar=("EXE", "SOCKET", "SESSION"))
    p.add_argument("--t3", metavar="EXE")
    a = p.parse_args()
    probes = {}

    def terminal(name, *args):
        listing, echo = cli_probe(*args)
        probes[name + " list"] = listing
        probes[name + " send and read"] = echo

    if a.moonship:
        exe, bridge, target = a.moonship
        ms = [exe, "--on", bridge]
        terminal("Moonship", ms + ["layout"], ms + ["write", target], ms + ["read", target])
        def ping():
            if b"p50 " not in run(a.moonship[0], "bridge", "ping", bridge, "1"):
                raise RuntimeError("Expected a reply from the remote Core")
        probes["Moonship environment reachability (Core request)"] = ping
    if a.herdr:
        exe, pane = a.herdr
        if not os.environ.get("HERDR_SOCKET_PATH"):
            p.error("set HERDR_SOCKET_PATH to the forwarded private socket")
        terminal("Herdr", [exe, "pane", "list"], [exe, "pane", "send-text", pane],
                 [exe, "pane", "read", "--source", "visible", pane])
    if a.rex:
        exe, sock, session = a.rex
        rex = [exe, "--autostart=false", "-S", "unix://" + os.path.abspath(sock)]
        terminal("Rex", rex + ["ls"], rex + ["send", "-s", session], rex + ["capture", "-s", session])
    if a.t3:
        def reachability():
            links = json.loads(run(a.t3, "environment", "list", "--json"))
            if len(links) != 1 or links[0]["status"] != "reachable":
                raise RuntimeError("Expected one reachable T3 environment")
        probes["T3 Code environment reachability (different operation)"] = reachability

    if not probes or a.rounds < 1:
        p.error("choose at least one CLI and one round")
    samples = {key: [] for key in probes}
    rng = random.Random(17)
    for i in range(a.rounds + 3):
        order = list(probes)
        rng.shuffle(order)
        for key in order:
            start = time.perf_counter_ns()
            probes[key]()
            elapsed = time.perf_counter_ns() - start
            if i >= 3:
                samples[key].append(elapsed)
    for key, elapsed in samples.items():
        ordered = sorted(elapsed)
        print(json.dumps({"operation": key, "rounds": len(ordered),
                          "ms": {str(p): round(ordered[math.ceil(p / 100 * len(ordered)) - 1] / 1e6, 3)
                                 for p in (50, 95, 99)}, "samples_ns": elapsed}))


if __name__ == "__main__":
    main()
