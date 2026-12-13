#!/usr/bin/env python3
"""Measure verified restoration or file transfers over a delayed test link."""

import asyncio
import os
import sys


async def relay(reader, writer, delay):
    # Preserve packet order, without adding the delay again for every chunk.
    queue = asyncio.Queue(maxsize=128)
    clock = asyncio.get_running_loop().time

    async def receive():
        while True:
            data = await reader.read(65536)
            await queue.put((clock() + delay, data))
            if not data:
                return

    incoming = asyncio.create_task(receive())
    try:
        while True:
            deadline, data = await queue.get()
            await asyncio.sleep(max(0, deadline - clock()))
            if not data:
                break
            writer.write(data)
            await writer.drain()
    finally:
        incoming.cancel()
        await asyncio.gather(incoming, return_exceptions=True)
        writer.close()


class LocalDatagrams(asyncio.DatagramProtocol):
    """Apply the same one-way delay to QUIC in our isolated test."""
    def __init__(self, delay, backend):
        self.delay = delay
        self.backend = ("127.0.0.1", backend)
        self.sessions = {}

    @staticmethod
    def send(transport, data, peer=None):
        if not transport.is_closing():
            transport.sendto(data, peer)

    def deliver(self, sender):
        return True

    def connection_made(self, transport):
        self.transport = transport

    def datagram_received(self, data, sender):
        if sender[0] not in ("127.0.0.1", "::1"):
            return
        loop = asyncio.get_running_loop()
        if sender not in self.sessions:
            if len(self.sessions) >= 256:
                return

            class Reply(asyncio.DatagramProtocol):
                def datagram_received(_, packet, source):
                    if source == self.backend and self.deliver(sender):
                        loop.call_later(self.delay, self.send, self.transport, packet, sender)

            pending = loop.create_datagram_endpoint(Reply, local_addr=("127.0.0.1", 0),
                                                    remote_addr=self.backend)
            self.sessions[sender] = asyncio.create_task(pending)
        upstream = self.sessions[sender]
        deadline = loop.time() + self.delay
        def schedule(task):
            if not task.cancelled() and task.exception() is None:
                loop.call_at(deadline, self.send, task.result()[0], data)

        upstream.add_done_callback(schedule)

    def close(self):
        for task in self.sessions.values():
            if task.done() and not task.cancelled() and task.exception() is None:
                task.result()[0].close()
            else:
                task.cancel()
        self.transport.close()


class VideoDatagrams(LocalDatagrams):
    """Controlled loss and an optional one-time outage on test sockets only."""

    def __init__(self, delay, backend, loss):
        super().__init__(delay, backend)
        self.loss = int(loss)
        if self.loss != 0 and self.loss < 10:
            raise ValueError("MS_VIDEO_DROP_EVERY must be zero or at least ten")
        self.block = set()
        self.packets = self.drops = 0

    def datagram_received(self, data, sender):
        if sender not in self.block:
            super().datagram_received(data, sender)

    def deliver(self, sender):
        if sender in self.block:
            return False
        self.packets += 1
        if self.loss and self.packets > 24 and self.packets % self.loss == 0:
            self.drops += 1
            return False
        return True

    async def change_delay(self, home, rtt):
        """Only the temporary relay changes delay. Keep QUIC connections alive."""
        from pathlib import Path
        folder = Path(home)
        if not folder.name.startswith(".moonship-check."):
            raise RuntimeError("Use a disposable video test for delay changes.")
        original = self.delay
        for marker, value in (("video-step", rtt / 2000), ("video-return", original)):
            while not (folder / marker).exists():
                await asyncio.sleep(.005)
            self.delay = value
            print("CHECK video delay", marker, round(value * 2000), "ms", flush=True)

    async def interrupt(self, home):
        from pathlib import Path
        folder = Path(home)
        if not folder.name.startswith(".moonship-check."):
            raise RuntimeError("Only a disposable video test can lose its route.")
        while not (folder / "interrupt-video").exists():
            await asyncio.sleep(.005)
        self.block.update(self.sessions)
        print("CHECK silent loopback paths", len(self.block), flush=True)

    def close(self):
        super().close()
        if self.loss:
            print("CHECK downstream QUIC datagrams", self.packets, "dropped", self.drops, flush=True)


async def compare_transports(env, delay):
    import socket
    loop = asyncio.get_running_loop()
    video = "--video" in sys.argv
    pending = []
    step = env.get("MS_VIDEO_STEP_RTT") if video else None
    if step is not None and not 0 <= int(step) <= 300:
        raise ValueError("MS_VIDEO_STEP_RTT must be between 0 and 300 ms")
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reservation:
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
        transport, link = await loop.create_datagram_endpoint(
            lambda: VideoDatagrams(delay, port, env.get("MS_VIDEO_DROP_EVERY", "0")) if video
            else LocalDatagrams(delay, port), local_addr=("127.0.0.1", 0))
    try:
        if video and env.get("MS_VIDEO_INTERRUPT") == "1":
            pending.append(asyncio.create_task(link.interrupt(env["MS_TEST_DIR"])))
        if step is not None:
            pending.append(asyncio.create_task(link.change_delay(env["MS_TEST_DIR"], int(step))))
        if video:
            env["MS_DIRECT_FIXTURE"] = env["MS_TEST_DIR"]
        env["MS_DIRECT_LISTEN"] = str(port)
        env["MS_DIRECT_RELAY"] = str(transport.get_extra_info("sockname")[1])
        env["MS_TEST_PORT"] = env["MS_TEST_RELAY"]
        process = await asyncio.create_subprocess_exec(
            "swift", "test", "--package-path", "mobile/Host", "--disable-automatic-resolution",
            "--filter", "measureEncryptedCapture" if video else "compareBothTransportsOnTheSameTerminal", env=env)
        return await process.wait()
    finally:
        for task in pending:
            if not task.done():
                task.cancel()
        link.close()
        for task in pending:
            try:
                await task
            except asyncio.CancelledError:
                pass


async def main():
    rtt = int(sys.argv[1]) if len(sys.argv) > 1 else 80
    if not 0 <= rtt <= 300:
        raise SystemExit("Pass a round-trip delay between 0 and 300 ms.")
    recovery = sys.argv[2:3] == ["--recovery"] and len(sys.argv) >= 4
    if not recovery and sys.argv[2:] not in ([], ["--files"], ["--direct"], ["--video"]):
        raise SystemExit("Use latency.py RTT_MS [--files | --direct | --video | --recovery SIMULATOR [OPTIONS...]]")
    test = "delayedFileTransfer" if "--files" in sys.argv else "delayedRestore"
    port = int(os.environ["MS_TEST_PORT"])
    delay = rtt / 2000

    async def accept(reader, writer):
        try:
            remote, target = await asyncio.open_connection("127.0.0.1", port)
            await asyncio.gather(relay(reader, target, delay), relay(remote, writer, delay))
        except (OSError, asyncio.IncompleteReadError):
            pass
        finally:
            writer.close()

    async with await asyncio.start_server(accept, "127.0.0.1", 0) as server:
        env = dict(os.environ, MS_TEST_RELAY=str(server.sockets[0].getsockname()[1]),
                   MS_TEST_LATENCY=str(rtt))
        if "--direct" in sys.argv or "--video" in sys.argv:
            return await compare_transports(env, delay)
        if recovery:
            # Keep recovery.py at the client end of the link so an abrupt
            # cut interrupts the socket now, with the same delay on redial.
            env["MS_TEST_PORT"] = env["MS_TEST_RELAY"]
            command = [sys.executable, "-I", "mobile/Scripts/recovery.py", *sys.argv[3:]]
            print(f"Adding {rtt} ms round trip to the temporary SSH server", flush=True)
        else:
            command = ["swift", "test", "--package-path", "mobile/Bridge", "--filter", test]
        proc = await asyncio.create_subprocess_exec(*command, env=env)
        return await proc.wait()


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))
