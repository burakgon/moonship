#!/usr/bin/env python3
"""Interrupt only the loopback relay between a Debug simulator and its test host.

Run under integration.sh with the UDID of a dedicated booted simulator.
On iPhone Duo, optionally pass a local devicehubctl build to exercise the
hinge. This script opens no public listener and sends no shell input.
"""

import argparse
from contextlib import AsyncExitStack
import asyncio
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import time
import uuid


APP = "com.bgnresearch.moonship.mobile"


class Relay:
    def __init__(self, remote_port):
        self.port = remote_port
        self.clients = set()
        self.order = {}
        self.unavailable_until = 0
        self.refusals = 0
        self.received = 0
        self.muted = set()
        self.accepted = 0
        self.traffic = asyncio.Event()
        self.traffic.set()

    async def forward(self, reader, writer, client):
        try:
            while True:
                block = await reader.read(65536)
                if not block:
                    return
                if writer is client:
                    self.received += len(block)
                await self.traffic.wait()
                if client in self.muted:
                    continue
                writer.write(block)
                await writer.drain()
        except OSError:
            pass
        finally:
            writer.close()

    async def accept(self, reader, writer):
        if time.monotonic() < self.unavailable_until:
            # Model a relay which accepts TCP and closes before SSH is
            # available upstream. Consume the initial banner for a FIN,
            # otherwise the kernel may turn this into a connection reset.
            self.refusals += 1
            try:
                await asyncio.wait_for(reader.read(512), timeout=2)
            except (OSError, asyncio.TimeoutError):
                pass
            finally:
                writer.close()
            return
        self.accepted += 1
        self.clients.add(writer)
        self.order[writer] = self.accepted
        try:
            remote, target = await asyncio.open_connection("127.0.0.1", self.port)
            await asyncio.gather(self.forward(reader, target, writer), self.forward(remote, writer, writer))
        finally:
            writer.close()
            self.clients.discard(writer)
            self.order.pop(writer, None)
            self.muted.discard(writer)

    async def stall(self, duration, port):
        original = set(self.clients)
        if len(original) != 1:
            raise RuntimeError("Expected one healthy connection before delaying all routes")
        self.traffic.clear()
        try:
            await asyncio.sleep(duration)
        finally:
            self.traffic.set()
        await asyncio.wait_for(check_forward(port), timeout=6)
        await asyncio.sleep(0.35)
        if self.clients != original:
            raise RuntimeError("A temporary delay displaced the live connection")

    def live(self):
        return sorted(self.clients - self.muted, key=self.order.__getitem__)

    def interrupt(self, silent, standby, stale):
        live = self.live()
        if len(live) != (2 if standby else 1):
            raise RuntimeError(f"Unexpected number of connections at the relay: {len(live)}")
        # The first socket carries the active Bridge. After each cut, the
        # standby becomes the oldest surviving socket. The app also reports
        # the number of takeovers, so a normal login cannot pass this test.
        client = live[0]
        if stale:
            self.muted.add(live[1])
        if silent:
            # An old route can disappear without FIN or RST. Only new TCP
            # connections can reach the server. The app must notice itself.
            self.muted.add(client)
        else:
            client.transport.abort()


async def activate(sim, bundle):
    # Opening Settings is a reversible way to background the test scene
    # on a dedicated simulator. Do not terminate or edit either process.
    program = await asyncio.create_subprocess_exec(
        "xcrun", "simctl", "launch", sim, bundle, stdout=asyncio.subprocess.PIPE
    )
    text, _ = await program.communicate()
    if program.returncode or not text.strip().startswith((bundle + ": ").encode()):
        raise RuntimeError(f"Could not activate {bundle} on the test simulator")
    return int(text.split()[-1])


async def frame(path, fixture, previous=None, returning=False, outage=0):
    deadline = time.monotonic() + (20 + outage if previous else 30)
    while time.monotonic() < deadline:
        if fixture.returncode is not None:
            raise RuntimeError("Simulator exited before publishing a live frame")
        if path.is_file():
            row = json.loads(path.read_text())
            if previous is None:
                if row["errors"] != 0:
                    raise RuntimeError("Initial session did not connect cleanly")
                return row
            if row["pid"] != previous["pid"] or row["terminal"] != previous["terminal"]:
                raise RuntimeError("Application or selected terminal changed")
            if row["errors"] > previous["errors"]:
                # There is no visible screen to lose in the background.
                if (not returning and row["recovery"] < 0) or row["grid"] < 0 or row["ssh"] < 0:
                    raise RuntimeError("Missing measurement for restored screen")
                return row
        await asyncio.sleep(0.005)
    raise TimeoutError("No fresh frame with input ready")


async def wait_for_phase(path, pid, phase):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if path.is_file() and path.read_text() == f"{pid} {phase}":
            return
        await asyncio.sleep(0.01)
    raise TimeoutError(f"The app did not become {phase}")


async def check_forward(port):
    if not port or not 1024 <= port <= 65535:
        raise RuntimeError("No active loopback port after recovery")
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    try:
        writer.write(b"GET / HTTP/1.0\r\nHost: localhost\r\n\r\n")
        await writer.drain()
        content = await reader.readuntil(b"A day near the shore")
        if not content.startswith(b"HTTP/1.0 200"):
            raise RuntimeError("The test page did not load through the forwarded port")
    finally:
        writer.close()


def quantiles(values):
    ordered = sorted(values)
    p95 = ordered[math.ceil(len(ordered) * .95) - 1]
    return f"p50 {statistics.median(ordered):.1f} ms, p95 {p95:.1f} ms, max {ordered[-1]:.1f} ms"


async def measure_output(seconds, profile, relay, report, initial):
    """Exercise live output and port forwarding on one uninterrupted session."""
    checks, memory = [], []
    baseline = relay.received
    (profile / "start-output").touch()
    start = time.monotonic()
    for tick in range(seconds + 3):
        await asyncio.sleep(max(0, start + tick - time.monotonic()))
        if tick % 3 == 0:
            request = time.monotonic()
            await asyncio.wait_for(check_forward(initial["local"]), timeout=4)
            checks.append((time.monotonic() - request) * 1000)
        if json.loads(report.read_text()) != initial or len(relay.clients) != 1 or relay.accepted != 1:
            raise RuntimeError("The original terminal connection was interrupted")
        rss = await asyncio.to_thread(
            subprocess.check_output, ["ps", "-p", str(initial["pid"]), "-o", "rss="], text=True
        )
        memory.append(int(rss) / 1024)
        if tick % 30 == 0:
            print(f"{tick} s • RSS {memory[-1]:.1f} MiB • encrypted bytes {relay.received - baseline}", flush=True)
    if relay.received - baseline < 1024 * 128:
        raise RuntimeError("Missing output at the loopback relay")
    print(f"One SSH session, no transport errors, {len(checks)} HTTP responses,", quantiles(checks))
    print(f"Simulator peak RSS {max(memory):.1f} MiB")


async def finish_output(profile, receipt, report, current):
    """Require a unique final marker in a fresh draw of the selected live terminal."""
    (profile / "stop-output").touch()
    marker = (profile / "output-marker").read_text()
    proof = f"{current['pid']} {current['terminal']} {marker}"
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        if receipt.is_file() and receipt.read_text() == proof:
            if json.loads(report.read_text()) != current:
                raise RuntimeError("Connection changed while waiting for the final marker")
            await asyncio.wait_for(check_forward(current["local"]), timeout=6)
            print("Produced", (profile / "output-total").read_text())
            print("Verified final output in original terminal and HTTP on the original port")
            return
        await asyncio.sleep(0.01)
    raise TimeoutError("The final output marker was not drawn")


async def run(args):
    sim = str(uuid.UUID(args.simulator)).upper()
    remote_port = int(os.environ["MS_TEST_PORT"])
    profile = Path(os.environ["MS_TEST_DIR"])
    if not profile.name.startswith(".moonship-check.") or not (profile / "configuration").is_file():
        raise RuntimeError("Use integration.sh to start the temporary computer")
    container = subprocess.check_output(
        ["xcrun", "simctl", "get_app_container", sim, APP, "data"], text=True
    ).strip()
    directory = Path(container, "tmp")
    if (directory / "TestHost.json").exists():
        raise RuntimeError("This simulator already has a running test fixture")
    report = directory / "MoonshipRecovery.json"
    report.unlink(missing_ok=True)
    receipt = directory / "MoonshipOutput"
    receipt.unlink(missing_ok=True)
    phase = directory / "MoonshipPhase"
    phase.unlink(missing_ok=True)
    relay = Relay(remote_port)
    alternate_attempts = 0

    async def silent_alternate(reader, writer):
        # The alternate route has TCP but never starts SSH. The verified
        # primary must remain usable even when this address stops responding.
        nonlocal alternate_attempts
        alternate_attempts += 1
        try:
            await asyncio.wait_for(reader.read(4096), timeout=5)
            await asyncio.wait_for(reader.read(1), timeout=12)
        except (OSError, asyncio.TimeoutError):
            pass
        finally:
            writer.close()

    async with AsyncExitStack() as listeners:
        listener = await listeners.enter_async_context(await asyncio.start_server(relay.accept, "127.0.0.1", 0))
        port = listener.sockets[0].getsockname()[1]
        if args.fallback_standby:
            await listeners.enter_async_context(await asyncio.start_server(silent_alternate, "::1", port))
        env = dict(os.environ, MS_TEST_PORT=str(port), MS_TEST_RECOVERY="1", MS_TEST_MODE="Moonship")
        env["MS_TEST_LOAD"] = ""
        if args.stream or args.load:
            marker = uuid.uuid4().hex[:10]
            (profile / "output-marker").write_text(marker)
            env["SIMCTL_CHILD_MS_TEST_OUTPUT_MARKER"] = marker
            env["MS_TEST_LOAD"] = str(args.load or 3600)
        env["MS_TEST_FORWARD"] = "1" if args.forward else "0"
        env["MS_TEST_STANDBY"] = "1" if args.standby else "0"
        env["SIMCTL_CHILD_MS_TEST_OFFLINE_ALTERNATE"] = "1" if args.fallback_standby else "0"
        fixture = await asyncio.create_subprocess_exec(
            "mobile/Scripts/simulator.sh", sim, env=env, stdin=asyncio.subprocess.PIPE
        )
        hinge = None
        rows = []
        try:
            previous = await frame(report, fixture)
            print("First frame", previous, flush=True)
            if args.forward:
                await asyncio.wait_for(check_forward(previous.get("local")), timeout=6)
            if args.load:
                await measure_output(args.load, profile, relay, report, previous)
                await finish_output(profile, receipt, report, previous)
                return
            if args.stream:
                (profile / "start-output").touch()
            if args.hinge_tool:
                angles = ["0:0.53:0.70", "180:0.55:0.86"] * math.ceil(args.count / 2)
                hinge = await asyncio.create_subprocess_exec(
                    args.hinge_tool, sim, "hinge", "timeline", *angles, stdout=asyncio.subprocess.DEVNULL
                )
            for number in range(1, args.count + 1):
                await asyncio.sleep(args.interval)
                start = time.monotonic()
                if args.stall:
                    await relay.stall(args.stall, previous["local"])
                    if json.loads(report.read_text()) != previous:
                        raise RuntimeError("The session changed during a recoverable delay")
                    print(f"pause {number} • original session active", flush=True)
                    continue
                active = relay.live()
                if args.standby and len(active) != 2:
                    raise RuntimeError("Active and standby connections must be open. Check --interval.")
                if args.replace_standby:
                    # Drop only the idle socket. The visible terminal and
                    # its HTTP listener must stay usable throughout.
                    active[1].transport.abort()
                    deadline = time.monotonic() + 12
                    while time.monotonic() < deadline:
                        await asyncio.sleep(.20)
                        now = relay.live()
                        if not now or now[0] != active[0] or json.loads(report.read_text()) != previous:
                            raise RuntimeError("Replenishing a standby interrupted the active terminal")
                        await asyncio.wait_for(check_forward(previous["local"]), timeout=4)
                        if len(now) == 2 and now[1] != active[1]:
                            await asyncio.sleep(args.interval)
                            break
                    else:
                        raise RuntimeError("Lost standby was not replaced")
                    print(f"replacement {number} • primary preserved", flush=True)
                    start = time.monotonic()
                if args.outage:
                    relay.unavailable_until = time.monotonic() + args.outage
                    relay.refusals = 0
                    relay.interrupt(False, False, False)
                    if args.background:
                        # Hide the app during its retry delay, not before the original failure.
                        while relay.refusals < 2 and time.monotonic() < relay.unavailable_until:
                            await asyncio.sleep(.01)
                        if relay.refusals < 2:
                            raise RuntimeError("Retry never reached the temporary relay")
                if args.background:
                    await wait_for_phase(phase, previous["pid"], "active")
                    await activate(sim, "com.apple.Preferences")
                    await wait_for_phase(phase, previous["pid"], "background")
                    if args.standby:
                        deadline = time.monotonic() + 2
                        while relay.live() != active[:1] and time.monotonic() < deadline:
                            await asyncio.sleep(.01)
                        if relay.live() != active[:1]:
                            raise RuntimeError("Background did not retire only the standby")
                if not args.intact and not args.outage:
                    relay.interrupt(args.silent, args.standby and not args.background, args.stale_standby)
                if args.background:
                    if args.outage:
                        # Give any connection in flight at the handoff time to arrive.
                        await asyncio.sleep(.1)
                        if time.monotonic() >= relay.unavailable_until:
                            raise RuntimeError("Service returned before the background check")
                        attempts = relay.refusals, relay.accepted
                    await asyncio.sleep(args.background)
                    if args.outage and attempts != (relay.refusals, relay.accepted):
                        raise RuntimeError("A new login attempt started while the app was hidden")
                    if json.loads(report.read_text())["errors"] != previous["errors"]:
                        raise RuntimeError("A hidden frame was reported as interactive")
                    start = time.monotonic()
                    active_pid = await activate(sim, APP)
                    if active_pid != previous["pid"]:
                        raise RuntimeError(
                            f"The app was relaunched instead of resumed ({previous['pid']} → {active_pid})"
                        )
                    await wait_for_phase(phase, active_pid, "active")
                if args.intact:
                    await asyncio.sleep(0.9)
                    await asyncio.wait_for(check_forward(previous["local"]), timeout=6)
                    if (json.loads(report.read_text()) != previous or relay.live()[:1] != active[:1]
                            or not args.standby and relay.accepted != 1):
                        raise RuntimeError("A healthy return replaced the primary connection")
                    print(f"resume {number} • original session active", flush=True)
                    continue
                current = await frame(report, fixture, previous, returning=bool(args.background), outage=args.outage)
                # Keep the original record comparable to the simulator file.
                # Wall-clock and relay observations are harness-only fields.
                previous_frame = current.copy()
                current["observed"] = round((time.monotonic() - start) * 1000, 2)
                expected = number if args.standby and not args.stale_standby and not args.background else 0
                if current.get("standby", 0) != expected:
                    raise RuntimeError(f"Expected {expected} standby switches, got {current.get('standby')}")
                if args.outage:
                    if relay.refusals < 1 or time.monotonic() < relay.unavailable_until:
                        raise RuntimeError("Expected at least one refused attempt while the server was unavailable")
                    reachable = max(start, relay.unavailable_until)
                    current["after"] = round((time.monotonic() - reachable) * 1000, 2)
                    current["refusals"] = relay.refusals
                elif current["errors"] != number:
                    raise RuntimeError("One interruption caused more than one transport failure")
                if args.expire_port:
                    if current.get("local") != 0:
                        raise RuntimeError("A forward survived its two-minute grace period")
                    try:
                        _, probe = await asyncio.wait_for(asyncio.open_connection("127.0.0.1", previous["local"]), 2)
                    except ConnectionRefusedError:
                        print("Previous listener closed and original terminal restored")
                    else:
                        probe.close()
                        await probe.wait_closed()
                        raise RuntimeError("The expired loopback port still accepted a connection")
                elif args.forward:
                    if current.get("local") != previous["local"]:
                        raise RuntimeError("Local port changed across a drop")
                    await asyncio.wait_for(check_forward(current["local"]), timeout=6)
                print(f"cut {number}", json.dumps(current), flush=True)
                rows.append(current)
                previous = previous_frame
            if hinge:
                if await asyncio.wait_for(hinge.wait(), timeout=30 + args.count * 1.5) != 0:
                    raise RuntimeError("The hinge timeline did not finish")
                print(f"Hinge transitions {len(angles)}")
            if args.stream:
                await finish_output(profile, receipt, report, previous)
            if args.stall:
                print(f"Survived {args.count} pauses of {args.stall} seconds, "
                      f"{relay.accepted - 1} secondary connections, 0 switches")
                return
            if args.intact:
                label = "primary preserved, standby retired" if args.standby else "0 new connections"
                print(f"Healthy returns {args.count}/{args.count}, {label}")
                return
            print(f"Frames {len(rows)}/{args.count}, transport errors {previous['errors']}")
            if args.fallback_standby:
                if alternate_attempts < args.count:
                    raise RuntimeError("Did not exercise the silent alternate")
                print(f"Silent alternate attempts {alternate_attempts}")
            if args.standby:
                print(f"Verified standby switches {previous['standby']}")
            if args.background:
                print("Observed times include foreground activation and exclude time away.")
            if args.outage:
                if args.background:
                    print(f"Hidden through {len(rows)} outages without a new login attempt")
                else:
                    print(f"After {args.outage} s outage", quantiles([item["after"] for item in rows]))
            for field in ("ssh", "sidebar", "grid", "recovery", "observed"):
                if field == "recovery" and args.background:
                    continue
                print(field, quantiles([item[field] for item in rows]))
        finally:
            if hinge and hinge.returncode is None:
                hinge.terminate()
                await hinge.wait()
            if fixture.returncode is None:
                subprocess.run(["xcrun", "simctl", "terminate", sim, APP], check=False)
                fixture.stdin.write(b"\n")
                fixture.stdin.close()
                await fixture.wait()
            for writer in list(relay.clients):
                writer.close()
            report.unlink(missing_ok=True)
            phase.unlink(missing_ok=True)
            receipt.unlink(missing_ok=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("simulator")
    parser.add_argument("--count", type=int, default=10)
    parser.add_argument("--interval", type=float, default=1.3)
    parser.add_argument("--hinge-tool", type=Path)
    parser.add_argument("--background", type=float, default=0,
                        help="interrupt behind Settings, wait this many seconds and time a foreground resume")
    parser.add_argument("--intact", action="store_true", help="verify healthy foreground resumes without a cut")
    parser.add_argument("--forward", action="store_true", help="verify an HTTP response at the same local port after each recovery")
    parser.add_argument("--stall", type=float, default=0, help="pause and resume all traffic without a cut, in seconds")
    parser.add_argument("--silent", action="store_true", help="drop all traffic for the old socket without signalling EOF")
    parser.add_argument("--outage", type=float, default=0,
                        help="close all new connections before SSH for this many seconds")
    parser.add_argument("--expire-port", action="store_true",
                        help="interrupt once for 130 seconds and verify that the original listener closes")
    parser.add_argument("--standby", action="store_true", help="exercise a second verified Bridge")
    parser.add_argument("--stale-standby", action="store_true",
                        help="silently lose the standby and cut the primary, requiring a new login")
    parser.add_argument("--fallback-standby", action="store_true",
                        help="make the alternate address silent during standby setup")
    parser.add_argument("--replace-standby", action="store_true",
                        help="lose the idle connection first, wait for its replacement, then cut the primary")
    parser.add_argument("--stream", action="store_true",
                        help="keep producing terminal output through interruptions and verify the last line")
    parser.add_argument("--load", type=int, default=0, metavar="SECONDS",
                        help="stream test output and request a web page every three seconds without interrupting SSH")
    options = parser.parse_args()
    if options.stream:
        options.forward = True
    if options.load:
        if (options.stream or not 30 <= options.load <= 3600 or options.background or options.outage or options.stall
                or options.silent or options.standby or options.fallback_standby or options.replace_standby
                or options.stale_standby or options.hinge_tool):
            parser.error("Use --load for 30 to 3600 seconds on its own")
        options.forward = True
    if options.fallback_standby or options.replace_standby:
        if options.stale_standby or options.background:
            parser.error("Use standby preparation tests without --stale-standby or --background")
        options.standby = options.forward = True
    if options.stale_standby:
        if options.silent or options.background:
            parser.error("Use --stale-standby without --silent or --background")
        options.standby = True
    if options.expire_port:
        if (options.outage or options.background or options.stall or options.standby or options.silent
                or options.load or options.stream or options.hinge_tool or options.intact):
            parser.error("Use --expire-port on its own")
        options.count, options.outage, options.forward = 1, 130, True
    elif options.outage:
        if options.stall or options.standby or options.silent or options.intact or not 0.4 <= options.outage <= 105:
            parser.error("Use --outage with 0.4 to 105 seconds and no other failure mode")
        if options.background and not 3 <= options.outage <= options.background:
            parser.error("To hide during a retry, use an outage of at least 3 seconds within the background wait")
    if options.standby and options.stall:
        parser.error("Use --standby without --stall")
    if options.background and (options.stall or not 0.1 <= options.background <= 60):
        parser.error("Use --background with a wait from 0.1 to 60 seconds without --stall")
    if options.intact:
        if not options.background or options.silent:
            parser.error("Use --intact with --background and without --silent")
        options.forward = True
    if options.stall:
        if options.silent or not 0.05 <= options.stall <= 1.8:
            parser.error("Use --stall with a duration from 0.05 to 1.8 seconds and no --silent")
        options.forward = True
    if not 1 <= options.count <= 1000 or not .05 <= options.interval <= 60:
        parser.error("Use 1 to 1000 cuts and an interval between 0.05 and 60 seconds")
    asyncio.run(run(options))
