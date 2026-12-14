#!/usr/bin/env python3
"""Test a paired QUIC terminal in the dedicated Debug simulator fixture.

Cut only the loopback test path. The selected terminal must resume in the
same app process. Never write to the terminal or inspect its contents.
"""
import argparse
import asyncio
import json
import os
from pathlib import Path
import runpy
import subprocess
import time
import uuid

HERE = Path(__file__).resolve().parent
base = runpy.run_path(str(HERE / "recovery.py"))
LocalDatagrams = runpy.run_path(str(HERE / "latency.py"))["LocalDatagrams"]


class Gate(LocalDatagrams):
    def __init__(self, delay, backend, drop_every=0):
        super().__init__(delay, backend)
        self.silent = set()
        self.block = False
        self.drop_every = drop_every
        self.packets = [0, 0]
        self.drops = [0, 0]
        self.peak = 0
        self.total = 0

    def send(self, transport, data, peer=None):
        # Count each direction independently, including replies. Keep
        # the first handshake deterministic and never inspect the bytes.
        side = int(peer is not None)
        self.packets[side] += 1
        self.peak = max(self.peak, len(data))
        self.total += len(data)
        if self.drop_every and self.packets[side] > 16 and self.packets[side] % self.drop_every == 0:
            self.drops[side] += 1
            return
        super().send(transport, data, peer)

    def datagram_received(self, data, sender):
        if not self.block and sender not in self.silent:
            super().datagram_received(data, sender)

    def interrupt(self):
        # Silence existing streams in both directions and let fresh
        # handshakes use a different path to the same disposable server.
        self.silent.update(self.sessions)
        for session in self.sessions.values():
            if session.done() and not session.cancelled() and session.exception() is None:
                session.result()[0].close()
        self.sessions.clear()


async def load_terminal(args, gate, report, fixture, first, home, receipt):
    """Require a fresh visible frame, even if the link appears healthy."""
    if not first["direct"]:
        raise RuntimeError("Missing Direct terminal")
    await asyncio.wait_for(base["check_forward"](first["local"]), 5)
    (home / "start-output").touch()
    start = time.monotonic()
    try:
        for tick in range(1, args.load + 1):
            await asyncio.sleep(max(0, start + tick - time.monotonic()))
            if fixture.returncode is not None or json.loads(report.read_text()) != first:
                raise RuntimeError("The app, terminal, port or transport changed during output")
            await asyncio.wait_for(base["check_forward"](first["local"]), 5)
        sent = time.monotonic()
        await base["finish_output"](home, receipt, report, first)
        print("Stop to verified draw and HTTP reply", round((time.monotonic() - sent) * 1000), "ms")
        if gate.peak > 1200:
            raise RuntimeError("A datagram exceeded the tunnel budget")
        if args.drop_every and not sum(gate.drops):
            raise RuntimeError("No datagrams were dropped")
    finally:
        print("UDP payload bytes", gate.total, "peak", gate.peak,
              "packets up/down", gate.packets, "dropped", gate.drops, flush=True)


async def check_routes(args, gates, report, fixture, first):
    """Switch only the disposable loopback endpoints. The SSH preview stays live."""
    previous = first
    samples, usable = [], []
    via_ssh = 0
    if bool(first["direct"]) == args.restore:
        raise RuntimeError("Unexpected initial path")
    checks = 0

    async def preview():
        nonlocal checks
        await asyncio.wait_for(base["check_forward"](first["local"]), timeout=5)
        checks += 1

    def current():
        row = json.loads(report.read_text())
        if fixture.returncode is not None or row["pid"] != first["pid"] or row["terminal"] != first["terminal"]:
            raise RuntimeError("The app or the selected terminal changed during upgrade")
        if row["local"] != first["local"]:
            raise RuntimeError("Lost the original preview during fallback")
        if row["grid"] < 0 or row["ssh"] < 0:
            raise RuntimeError("Missing an interactive terminal")
        if row["errors"] > previous["errors"] + int(not args.restore):
            raise RuntimeError("Changing transport interrupted the fallback")
        return row

    await preview()
    for index in range(args.count):
        await asyncio.sleep((args.hold if args.hold is not None else 750) / 1000)
        before, after = gates if index % 2 == 0 else reversed(gates)
        if not args.restore and not before.sessions:
            raise RuntimeError("The selected path was not in use")
        cut = time.monotonic()
        before.block = True
        before.interrupt()
        first_draw = None
        if args.outage:
            # The simulator reports only a new interactive draw of the
            # selected pane. A live preview cannot stand in for a terminal.
            until = cut + args.outage
            while time.monotonic() < until:
                row = current()
                if row["errors"] > previous["errors"]:
                    if row["direct"] or row["recovery"] < 0:
                        raise RuntimeError("Expected a verified SSH screen with both UDP paths blocked")
                    if first_draw is None:
                        first_draw = time.monotonic()
                        via_ssh += 1
                await preview()
                await asyncio.sleep(min(.05, max(0, until - time.monotonic())))
        after.block = False
        start = time.monotonic() if args.outage else cut
        if args.restore or args.outage:
            while time.monotonic() - start < (35 if args.outage else 14):
                row = current()
                if args.restore or row["errors"] > previous["errors"]:
                    if args.outage and first_draw is None:
                        first_draw = time.monotonic()
                        via_ssh += int(not row["direct"])
                    if row["direct"]:
                        break
                await preview()
                await asyncio.sleep(.05)
            else:
                raise TimeoutError("Direct did not return after UDP was restored")
        else:
            row = await base["frame"](report, fixture, previous)
        samples.append((time.monotonic() - start) * 1000)
        if args.outage:
            usable.append((first_draw - cut) * 1000)
        if not after.sessions or not row["direct"] or row["local"] != first["local"]:
            raise RuntimeError(f"Change {index + 1}: path={bool(after.sessions)} direct={row['direct']} "
                               f"same preview={row['local'] == first['local']}")
        await preview()
        previous = row
    print("Verified the same terminal and HTTP origin • responses", checks, "• path changes", len(samples))
    if usable:
        print("Cut to first interactive draw", base["quantiles"](usable), "via SSH", via_ssh)
    label = "UDP restored to Direct ready" if args.outage else "Direct ready"
    print(label, base["quantiles"](samples))
    return previous


async def stale_tools(args, relay, gate, report, fixture, first):
    """Drop just the authenticated preview login. QUIC stays live."""
    if not first["direct"] or len(gate.sessions) != 1:
        raise RuntimeError("Expected a verified Direct terminal")
    await asyncio.wait_for(base["check_forward"](first["local"]), 5)
    async def parallel_requests():
        # Open three different sockets before reading any response. A
        # caller retry must not hide an error on any of the originals.
        await asyncio.wait_for(asyncio.gather(*(
            base["check_forward"](first["local"]) for _ in range(3)
        )), 6)

    samples = []
    original = set(gate.sessions)
    healthy = relay.live()
    accepted = relay.accepted
    relay.traffic.clear()
    try:
        waiting = asyncio.create_task(parallel_requests())
        await asyncio.sleep(.85)
    finally:
        relay.traffic.set()
    await waiting
    await asyncio.sleep(.5)
    if relay.live() != healthy or relay.accepted != accepted:
        raise RuntimeError("A slow but healthy SSH connection was displaced")
    print("Retained login through an 850 ms pause with 3 pending HTTP requests")
    for _ in range(args.count):
        await asyncio.sleep(.25)
        connections = relay.accepted
        relay.interrupt(True, False, False)
        start = time.monotonic()
        await parallel_requests()
        samples.append((time.monotonic() - start) * 1000)
        if relay.accepted != connections + 1 or len(relay.live()) != 1:
            raise RuntimeError("Expected exactly one new login for tools")
        if fixture.returncode is not None or json.loads(report.read_text()) != first or set(gate.sessions) != original:
            raise RuntimeError("Replacing the silent preview affected the Direct terminal")
    print("First 3 HTTP requests after a silent login", base["quantiles"](samples), "changes", len(samples))


async def stale_login(args, relay, gates, report, fixture, first):
    """The old TCP socket looks established after the network changes."""
    if not first["direct"]:
        raise RuntimeError("The first verified screen must use Direct")
    previous = first
    verified, previews, direct = [], [], []
    await asyncio.wait_for(base["check_forward"](first["local"]), 5)
    for index in range(args.count):
        before, after = gates if index % 2 == 0 else reversed(gates)
        await asyncio.sleep((args.hold if args.hold is not None else 750) / 1000)
        if not before.sessions or len(relay.live()) != 1:
            raise RuntimeError("Expected one active SSH connection and the selected UDP route")
        original = relay.accepted
        cut = time.monotonic()
        relay.interrupt(True, False, False)
        before.block = True
        before.interrupt()
        restored = None
        live = None
        while time.monotonic() - cut < args.outage + 30:
            now = time.monotonic()
            if restored is None and now - cut >= args.outage:
                restored = now
                after.block = False
            row = json.loads(report.read_text())
            if fixture.returncode is not None or row["pid"] != first["pid"] or row["terminal"] != first["terminal"]:
                raise RuntimeError("The app or the selected terminal changed")
            if row["errors"] > previous["errors"]:
                if row["grid"] < 0 or row["ssh"] < 0 or row["recovery"] < 0:
                    raise RuntimeError("Expected a new interactive draw")
                if live is None:
                    live = now
                    verified.append((now - cut) * 1000)
                    print("Interactive draw", round(verified[-1]), "ms", "Direct" if row["direct"] else "SSH", flush=True)
                if len(previews) == index and relay.live():
                    try:
                        await asyncio.wait_for(base["check_forward"](first["local"]), timeout=2)
                    except (asyncio.TimeoutError, OSError, asyncio.IncompleteReadError):
                        pass
                    else:
                        previews.append((time.monotonic() - cut) * 1000)
                        print("Preview verified", round(previews[-1]), "ms", flush=True)
                if row["direct"] and restored is not None and len(direct) == index:
                    direct.append((now - restored) * 1000)
                if row["direct"] and len(previews) > index and after.sessions:
                    break
            await asyncio.sleep(.025)
        else:
            raise TimeoutError(f"Cut {index+1} failed, draws {len(verified)}, previews {len(previews)}, "
                               f"Direct returns {len(direct)}, new logins {relay.accepted-original}")
        if len(relay.live()) != 1 or relay.accepted != original + 1:
            raise RuntimeError(f"Unexpected extra login during handoff: {relay.accepted-original}")
        if row["errors"] != previous["errors"] + 1:
            raise RuntimeError(f"More than one interruption per change: {row['errors']-previous['errors']}")
        previous = row
    print("Cut to first interactive draw", base["quantiles"](verified))
    print("Cut to same HTTP origin", base["quantiles"](previews))
    print("UDP restored to Direct ready", base["quantiles"](direct))
    return previous


async def picture(path, pid, expected, timeout=12):
    start = time.monotonic()
    while time.monotonic() - start < timeout:
        if path.is_file():
            row = json.loads(path.read_text())
            if row["pid"] != pid or row["control"] or row["opens"] > expected:
                raise RuntimeError("Unexpected process, control or extra capture")
            if row["opens"] == expected:
                return row
        await asyncio.sleep(.005)
    raise TimeoutError(f"Missing completed GPU render for capture {expected}")


async def video_cuts(args, gate, report, pid):
    first = await picture(report, pid, 1)
    print("First completed draw", args.video, first["first"], "ms", flush=True)
    if "picture" in first:
        print("Opening ms • renderer, channel, header, decode, attach, draw",
              *(first.get(name, "-") for name in ("renderer", "path", "header", "picture", "attached", "first")), flush=True)
    observed = []
    for index in range(args.count):
        await asyncio.sleep((args.hold if args.hold is not None else 350) / 1000)
        if not gate.sessions or json.loads(report.read_text())["opens"] != index + 1:
            raise RuntimeError("Unexpected capture change before interruption")
        start = time.monotonic()
        gate.interrupt()
        if args.outage:
            gate.block = True
            await asyncio.sleep(args.outage)
            gate.block = False
            start = time.monotonic()
        row = await picture(report, pid, index + 2, timeout=20)
        elapsed = (time.monotonic() - start) * 1000
        observed.append(elapsed)
        print(f"{index + 1} cuts • new view-only frame {elapsed:.1f} ms • capture {row['first']} ms", flush=True)
    label = "Network available to first new draw" if args.outage else "Video recovery through renderer"
    print(label, base["quantiles"](observed))


async def run(args):
    sim = str(uuid.UUID(args.simulator)).upper()
    app = base["APP"]
    home = Path(os.environ["MS_TEST_DIR"])
    if not home.name.startswith(".moonship-check.") or os.environ.get("MS_DIRECT_FIXTURE") != str(home):
        raise RuntimeError("Run integration.sh direct-fixture.sh before this test.")
    settings = json.loads((home / "Direct" / "settings.json").read_text())
    if settings["addresses"] != ["127.0.0.1"]:
        raise RuntimeError("Only a disposable loopback helper may be interrupted.")
    area = Path(subprocess.check_output(
        ["xcrun", "simctl", "get_app_container", sim, app, "data"], text=True
    ).strip(), "tmp")
    if (area / "TestHost.json").exists():
        raise RuntimeError("A different test is already running on this simulator.")
    report = area / "MoonshipRecovery.json"
    phase = area / "MoonshipPhase"
    video = area / "MoonshipVideo.json"
    if args.video:
        video.unlink(missing_ok=True)
    report.unlink(missing_ok=True)
    phase.unlink(missing_ok=True)
    loop = asyncio.get_running_loop()
    switching = args.switch or args.restore
    initial_delay = .002 if switching else args.delay / 2000
    transport, gate = await loop.create_datagram_endpoint(
        lambda: Gate(initial_delay, settings["port"], args.drop_every), local_addr=("127.0.0.1", 0))
    gate.block = args.block or args.restore
    mode = "auto" if args.fallback or args.block or args.forward else "only"
    env = dict(os.environ, MS_TEST_RECOVERY="1", MS_TEST_MODE="Moonship",
               MS_TEST_FORWARD="1" if args.forward else "0",
               SIMCTL_CHILD_MS_RELAY_DIRECT=str(transport.get_extra_info("sockname")[1]),
               SIMCTL_CHILD_MS_RELAY_MODE=mode)
    if args.video:
        env["SIMCTL_CHILD_MS_TEST_WINDOW"] = args.video
        env["SIMCTL_CHILD_MS_WINDOW_DELAY"] = str(args.selection_delay)
    receipt = area / "MoonshipOutput"
    if args.stream:
        receipt.unlink(missing_ok=True)
        marker = uuid.uuid4().hex[:10]
        (home / "output-marker").write_text(marker)
        env["SIMCTL_CHILD_MS_TEST_OUTPUT_MARKER"] = marker
        env["MS_TEST_LOAD"] = "3600"
    other = fixture = listener = None
    try:
        if args.stale_login or args.stale_tools:
            relay = base["Relay"](int(env["MS_TEST_PORT"]))
            listener = await asyncio.start_server(relay.accept, "127.0.0.1", 0)
            env["MS_TEST_PORT"] = str(listener.sockets[0].getsockname()[1])
        if switching:
            port = transport.get_extra_info("sockname")[1]
            _, other = await loop.create_datagram_endpoint(
                lambda: Gate(args.delay / 2000, settings["port"]), local_addr=("::1", port))
            other.block = True
            env["SIMCTL_CHILD_MS_TEST_OFFLINE_ALTERNATE"] = "1"
        fixture = await asyncio.create_subprocess_exec(
            "mobile/Scripts/simulator.sh", sim, env=env, stdin=asyncio.subprocess.PIPE)
        frame = base["frame"]
        first = await frame(report, fixture)
        print("First verified grid", first, flush=True)
        if args.stale_tools:
            if args.stream:
                (home / "start-output").touch()
            await stale_tools(args, relay, gate, report, fixture, first)
            if args.stream:
                await base["finish_output"](home, receipt, report, first)
            return
        if args.load:
            await load_terminal(args, gate, report, fixture, first, home, receipt)
            return
        if switching:
            if args.stream:
                (home / "start-output").touch()
            if args.stale_login:
                row = await stale_login(args, relay, (gate, other), report, fixture, first)
            else:
                row = await check_routes(args, (gate, other), report, fixture, first)
            if args.stream:
                await base["finish_output"](home, receipt, report, row)
            return
        if bool(first["direct"]) == args.block:
            raise RuntimeError("Unexpected initial transport")
        if args.video:
            await video_cuts(args, gate, video, first["pid"])
            return
        if args.forward:
            await asyncio.wait_for(base["check_forward"](first.get("local")), 5)
        if args.block:
            print("Verified SSH fallback with UDP blocked before pairing")
            return
        previous = first
        results = []
        for index in range(args.count):
            await asyncio.sleep(.12 + args.delay / 1000)
            if not gate.sessions:
                raise RuntimeError("There is no active QUIC path")
            if args.background:
                await base["activate"](sim, "com.apple.Preferences")
                await base["wait_for_phase"](phase, first["pid"], "background")
            if args.fallback:
                gate.block = True
            start = time.monotonic()
            if args.restart_listener:
                # Restart only this fixture's localhost QUIC listener.
                # The independent TCP preview must not need a new login.
                # With an outage, let the listener's close reach the app
                # but prevent a new QUIC handshake until the fallback ran.
                gate.block = bool(args.outage)
                settings["directory"] = not settings.get("directory", False)
                temporary = home / "Direct" / "exercise-reset.tmp"
                temporary.write_text(json.dumps(settings))
                temporary.chmod(0o600)
                temporary.replace(home / "Direct" / "settings.json")
            else:
                gate.interrupt()
            if args.background:
                await asyncio.sleep(args.background)
                start = time.monotonic()
                await base["activate"](sim, app)
            current = await frame(report, fixture, previous, returning=bool(args.background))
            if args.restart_listener and args.outage:
                if current["direct"] or current["local"] != first["local"]:
                    raise RuntimeError("Missing SSH fallback or its original preview")
                while time.monotonic() - start < args.outage:
                    await asyncio.wait_for(base["check_forward"](first["local"]), 5)
                    await asyncio.sleep(.1)
                gate.block = False
                start = time.monotonic()
                while time.monotonic() - start < 35:
                    row = json.loads(report.read_text())
                    if row["pid"] != first["pid"] or row["terminal"] != first["terminal"]:
                        raise RuntimeError("App or selection changed after fallback")
                    if row["local"] != first["local"] or row["errors"] != current["errors"]:
                        raise RuntimeError("Reopening Direct interrupted the fallback")
                    if row["direct"]:
                        current = row
                        break
                    await asyncio.wait_for(base["check_forward"](first["local"]), 5)
                    await asyncio.sleep(.05)
            if bool(current["direct"]) == args.fallback:
                raise RuntimeError("Unexpected restored transport")
            current["observed"] = (time.monotonic()-start)*1000
            if args.forward:
                if first["local"] != current.get("local"):
                    raise RuntimeError("Lost the original WebKit origin")
                await asyncio.wait_for(base["check_forward"](current["local"]), 5)
            results.append(current)
            previous = current
            if index == 0 or (index+1) % 10 == 0:
                print(f"{index+1} cuts • verified grid after {current['observed']:.1f} ms", flush=True)
        print("Original terminal, same app process, verified input ready", len(results))
        if args.forward:
            print("HTTP response verified on the same origin before and after each cut")
        for metric in ["ssh", "sidebar", "grid", "observed"]:
            print(metric if metric != "ssh" else "authenticated",
                  base["quantiles"]([row[metric] for row in results]))
    finally:
        if fixture is not None and fixture.returncode is None:
            subprocess.run(["xcrun", "simctl", "terminate", sim, app], check=False)
            fixture.stdin.write(b"\n")
            fixture.stdin.close()
            await fixture.wait()
        if listener is not None:
            listener.close()
            await listener.wait_closed()
            for writer in tuple(relay.clients):
                writer.close()
        gate.close()
        if other is not None:
            other.close()
        if args.stream:
            receipt.unlink(missing_ok=True)
        report.unlink(missing_ok=True)
        phase.unlink(missing_ok=True)
        if args.video:
            video.unlink(missing_ok=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("simulator")
    parser.add_argument("--count", type=int, default=10)
    parser.add_argument("--delay", type=int, default=0)
    parser.add_argument("--background", type=int, default=0)
    parser.add_argument("--forward", action="store_true", help="verify a WebKit origin kept on the same SSH session")
    parser.add_argument("--selection-delay", type=int, default=0, help="ms to wait before choosing a test window")
    parser.add_argument("--outage", type=float, default=0, help="seconds to block UDP while testing a video, path change or listener restart")
    parser.add_argument("--hold", type=int, help="ms before each cut on --video (350) or --switch (750)")
    parser.add_argument("--stream", action="store_true", help="keep terminal output running across address changes")
    mode = parser.add_mutually_exclusive_group()
    parser.add_argument("--drop-every", type=int, default=0, help="drop every Nth datagram during --load")
    mode.add_argument("--load", type=int, default=0, help="seconds of synthetic terminal output over one Direct path")
    mode.add_argument("--video", choices=["sample-web", "sample-sim", "sample-mac"])
    mode.add_argument("--restart-listener", action="store_true",
                      help="restart the fixture listener and require the original HTTP preview")
    mode.add_argument("--fallback", action="store_true")
    mode.add_argument("--block", action="store_true")
    mode.add_argument("--restore", action="store_true", help="restore QUIC on the second address after SSH fallback")
    mode.add_argument("--switch", action="store_true", help="alternate a fast local and a delayed second address")
    parser.add_argument("--stale-login", action="store_true",
                        help="silence the old SSH socket as well as UDP on each address change")
    mode.add_argument("--stale-tools", action="store_true",
                      help="keep the Direct terminal live while the original preview socket is silent")
    options = parser.parse_args()
    if options.stale_tools:
        if options.background:
            parser.error("Use --stale-tools with a visible workspace")
        options.forward = True
    if options.stale_login and not options.switch:
        parser.error("Use --stale-login with --switch")
    if not (1 <= options.count <= 200 and 0 <= options.delay <= 300 and 0 <= options.background <= 180):
        parser.error("Bad repeat count or timing")
    if not 0 <= options.selection_delay <= 3000 or (options.selection_delay and not options.video):
        parser.error("A selection delay needs --video and a duration between 0 and 3000 ms")
    if not 0 <= options.outage <= 120 or (options.outage and not (
            options.video or options.switch or options.restart_listener)):
        parser.error("Use --video, --switch or --restart-listener with an outage up to 120 seconds")
    if options.hold is not None and (not (options.video or options.switch) or not 100 <= options.hold <= 60000):
        parser.error("Use --video or --switch with --hold between 100 and 60000 ms")
    if options.video and (options.forward or options.background):
        parser.error("Use --video alone")
    if options.stream and not (options.restore or options.switch or options.stale_tools):
        parser.error("Use --stream with --restore, --switch or --stale-tools")
    if options.drop_every and (not options.load or not 10 <= options.drop_every <= 1000):
        parser.error("Use --drop-every with --load and an interval from 10 to 1000")
    if options.load:
        if not 20 <= options.load <= 3600 or options.background:
            parser.error("Use --load for 20 to 3600 seconds with a visible workspace")
        options.stream = options.forward = True
    if options.restart_listener:
        if options.background:
            parser.error("Restart the listener with a visible workspace")
        options.forward = True
    if options.restore or options.switch:
        if options.background:
            parser.error("Use the address changes with a visible workspace")
        options.forward = True
    if options.fallback or options.restore:
        options.count = 1
    asyncio.run(run(options))
