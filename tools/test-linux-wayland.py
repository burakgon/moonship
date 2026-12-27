"""Run a real GTK Wayland window in a private virtual KWin session."""
from pathlib import Path
import os
import shutil
import struct
import subprocess as sp
import sys
import tempfile
import time


def run(cli, base):
    env = dict(os.environ, HOME=str(base), SHELL="/bin/sh", XDG_RUNTIME_DIR=str(base / "runtime"),
               XDG_CONFIG_HOME=str(base / "config"), XDG_CACHE_HOME=str(base / "cache"),
               XDG_DATA_HOME=str(base / "data"), XDG_STATE_HOME=str(base / "state"),
               MOONSHIP_SETTINGS=str(base / "settings"), MOONSHIP_RESTORE=str(base / "restore"),
               MOONSHIP_RUNTIME_DIR=str(base / "run"), GDK_BACKEND="wayland", XDG_SESSION_TYPE="wayland")
    for k in ("WAYLAND_DISPLAY", "DISPLAY", "MOONSHIP_TERMINAL", "WAYLAND_SOCKET"):
        env.pop(k, None)
    Path(env["XDG_RUNTIME_DIR"]).mkdir(mode=0o700)
    server = sp.Popen(["kwin_wayland", "--virtual", "--width", "3000", "--height", "1800",
                       "--no-lockscreen", "--no-global-shortcuts", "--no-kactivities",
                       "--socket", "wayland-test"], cwd=base, env=env)
    try:
        for _ in range(150):
            if server.poll() is not None:
                raise RuntimeError("KWin exited before it was ready")
            if (base / "runtime" / "wayland-test").exists():
                break
            time.sleep(.05)
        env["WAYLAND_DISPLAY"] = "wayland-test"

        def ms(*args):
            return sp.check_output([cli, *args], cwd=base, env=env, timeout=10, text=True).strip()

        ms("bridge", "add", "lab", "demo@lab")
        ident = ms("open", "--", "cat")
        ui = sp.Popen([cli, "app", "--control", "--window-input"], cwd=base, env=env,
                      text=True, stdin=sp.PIPE, stdout=sp.PIPE)

        def ask(command):
            print(command, file=ui.stdin, flush=True)
            result = ui.stdout.readline().replace("\\n", "\n")
            assert result.startswith("ok"), (command, result)
            return result

        try:
            for _ in range(100):
                scene = ask("describe")
                if "\nheading local." in scene and "pane " in scene:
                    break
                time.sleep(.05)
            assert "\nheading local." in scene and "pane " in scene, scene
            if shutil.which("kscreen-doctor"):
                # Always operate on our private compositor, never the desktop.
                outputs = sp.check_output(["kscreen-doctor", "-o"], env=env, text=True, timeout=8)
                assert "Virtual-0" in outputs and env["WAYLAND_DISPLAY"] == "wayland-test", outputs
                png = base / "window.png"

                def dimensions():
                    ask(f"frame {png}")
                    return struct.unpack(">II", png.read_bytes()[16:24])

                time.sleep(.4)
                width, height = dimensions()
                for scale in (1.45, 1.75, 2, 1):
                    sp.run(["kscreen-doctor", f"output.Virtual-0.scale.{scale}"], env=env, check=True, timeout=8)
                    for _ in range(36):
                        time.sleep(.08)
                        w, h = dimensions()
                        if abs(w - width * scale) <= 2 and abs(h - height * scale) <= 2:
                            break
                    else:
                        raise AssertionError((scale, width, height, w, h))
                print("Fractional scaling while moving between screen densities passed.")
            ask("commit Wayland")
            ask("computers")
            assert "computers-row lab " in ask("describe")
            png = base / "map.png"
            ask(f"frame {png}")
            assert png.stat().st_size > 4096
            assert "Wayland" in ms("read", ident)
            print("quit", file=ui.stdin, flush=True)
            assert ui.wait(timeout=5) == 0
            print("KWin Wayland window, terminal input, the list and the card of the computers passed.")
        finally:
            if ui.poll() is None:
                ui.terminate()
                ui.wait(timeout=5)
            ms("shutdown")
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except sp.TimeoutExpired:
            server.kill()
            server.wait()


if __name__ == "__main__":
    if len(sys.argv) < 3 or sys.argv[1] != "--private-bus":
        os.execvp("dbus-run-session", ["dbus-run-session", "--", sys.executable,
                                      "-I", sys.argv[0], "--private-bus", *sys.argv[1:]])
    with tempfile.TemporaryDirectory() as directory:
        run(Path(sys.argv[2]).absolute(), Path(directory))
