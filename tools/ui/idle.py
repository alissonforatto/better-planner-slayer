#!/usr/bin/env python3
"""Measure focused idle or active typing resource usage on a private Linux X display."""

import argparse
from contextlib import ExitStack
import ctypes
from datetime import datetime
from zoneinfo import ZoneInfo
import json
import os
from pathlib import Path
import select
import subprocess
import tempfile
import time


TITLE = "Measure idle CPU after typing a new task"


def wait_for(check, description, timeout=15):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = check()
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError(f"Timed out waiting for {description}")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def process_clock(pid):
    # Use the kernel's process clock so short-lived threads and sub-tick CPU time count.
    clock_id = ctypes.c_int()
    error = ctypes.CDLL(None).clock_getcpuclockid(pid, ctypes.byref(clock_id))
    if error:
        raise OSError(error, os.strerror(error))
    return clock_id.value


def benchmark(executable, duration, settle, backend, typing, items):
    with tempfile.TemporaryDirectory(prefix="planner-idle-") as directory:
        root = Path(directory)
        home = root / "home"
        plans = root / "plans"
        home.mkdir()
        plans.mkdir()
        (plans / ".plannerslayer.json").write_text(
            json.dumps({"user": "Benchmark", "repo": "", "provider": "none"})
        )
        if items:
            cases = Path(__file__).resolve().parents[2] / "crates/core/tests/golden/cases.json"
            plan = json.loads(json.loads(cases.read_text())["strong"]["saved"])
            day = datetime.now(ZoneInfo("America/Sao_Paulo")).date().isoformat()
            plan["date"] = day
            plan["items"] = [dict(plan["items"][0], title=f"Report {i}") for i in range(items)]
            plan["review"]["items"] = []
            (plans / f"{day}.json").write_text(json.dumps(plan))
        env = os.environ.copy()
        for key in list(env):
            if key.startswith("XDG_") or key in {
                "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DBUS_SESSION_BUS_ADDRESS", "XAUTHORITY",
                "LD_LIBRARY_PATH", "GPUI_KIT_DRIVER",
            }:
                env.pop(key)
        env.update(HOME=str(home), PLANS_DIR=str(plans))

        with ExitStack() as stack:
            def launch(*command, **options):
                process = subprocess.Popen(command, env=env, **options)
                stack.callback(stop, process)
                return process

            def weston(backend_module, renderer, width, height):
                env["XDG_RUNTIME_DIR"] = str(root)
                launch("weston", f"--backend={backend_module}", f"--width={width}", f"--height={height}",
                       f"--renderer={renderer}", "--shell=kiosk-shell.so", "--socket=wayland-test",
                       "--no-config", "--idle-time=0")
                wait_for(lambda: (root / "wayland-test").exists(), "Weston")
                env["WAYLAND_DISPLAY"] = "wayland-test"

            if backend == "xwayland":
                env.pop("DISPLAY", None)
                weston("headless-backend.so", "gl", 1600, 1000)
                server = ["Xwayland", "-geometry", "1600x1000"]
            else:
                server = ["Xvfb", "-screen", "0", "1600x1000x24"]

            read_fd, write_fd = os.pipe()
            with os.fdopen(read_fd) as display:
                try:
                    launch(*server, "-displayfd", str(write_fd), "-nolisten", "tcp", pass_fds=(write_fd,))
                finally:
                    os.close(write_fd)
                if not select.select([display], [], [], 15)[0]:
                    raise RuntimeError(f"Timed out starting {server[0]}")
                number = display.readline().strip()
                if not number.isdecimal():
                    raise RuntimeError(f"{server[0]} failed to allocate a display")
                env["DISPLAY"] = f":{number}"

            # Xwayland needs the Wayland socket, but its clients must use the private X display.
            env.pop("WAYLAND_DISPLAY", None)
            if backend == "wayland":
                weston("x11-backend.so", "pixman", 1280, 860)

            env["PLANNERSLAYER_LOG_GPU"] = "1"
            app = launch(executable)
            return measure(app, env, plans, duration, settle, backend == "wayland", typing)


def measure(app, env, plans, duration, settle, wayland, typing):
    def xdotool(*args, check=True):
        return subprocess.run(
            ["xdotool", *args], env=env, check=check, timeout=5,
            capture_output=True, text=True,
        ).stdout.strip()

    def alive():
        if app.poll() is not None:
            raise RuntimeError(f"Application exited with status {app.returncode}")

    def window():
        alive()
        selector = ("--class", "Weston") if wayland else ("--name", "PLANNERSLAYER")
        windows = xdotool("search", "--onlyvisible", *selector, check=False)
        return next(iter(windows.splitlines()), None)

    def persisted(title):
        alive()
        return any(
            item.get("title") == title
            for plan in plans.glob("????-??-??.json")
            for item in json.loads(plan.read_text())["items"]
        )

    window_id = wait_for(window, "the application window")
    xdotool("windowfocus", "--sync", window_id)
    if wayland:
        time.sleep(4)  # The compositor window exists before the client maps.
    xdotool("key", "ctrl+n")
    time.sleep(0.5)
    xdotool("type", "--delay", "30", TITLE)
    wait_for(lambda: persisted(TITLE), "the typed task to be saved")
    time.sleep(settle)

    def check_focus():
        alive()
        if xdotool("getwindowfocus") != window_id:
            raise RuntimeError("Application lost keyboard focus")

    check_focus()
    def main_thread_ns():
        return int(Path(f"/proc/{app.pid}/schedstat").read_text().split()[0])

    clock = process_clock(app.pid)
    main_start = main_thread_ns() if typing else 0
    start = time.monotonic()
    before = time.clock_gettime_ns(clock)
    extra = ""
    memory = []
    if typing:
        extra = " organize report revisions and verify delivery" * 2
        for i, char in enumerate(extra):
            time.sleep(max(0, start + i / 8 - time.monotonic()))
            xdotool("key", "space" if char == " " else char)
            if i % 4 == 0:
                lines = Path(f"/proc/{app.pid}/smaps_rollup").read_text().splitlines()
                memory.append({line.split(":")[0]: int(line.split()[1]) for line in lines
                               if line.startswith(("Rss:", "Pss:"))})
        time.sleep(max(0, start + len(extra) / 8 - time.monotonic()))
    else:
        time.sleep(duration)
    cpu = time.clock_gettime_ns(clock) - before
    elapsed = time.monotonic() - start
    if typing:
        print(f"Main thread CPU: {(main_thread_ns() - main_start) / 1e7 / elapsed:.3f}% of one core")
    check_focus()
    if typing:
        wait_for(lambda: persisted(TITLE + extra), "all typed characters to be saved")
        for key in ("Rss", "Pss"):
            mean = sum(sample[key] for sample in memory) / len(memory) / 1024
            print(f"Mean {key.upper()}: {mean:.2f} MiB")
    xdotool("type", " again")
    wait_for(lambda: persisted(TITLE + extra + " again"), "typing to resume in the same field")
    return 100 * (cpu / 1e9) / elapsed, elapsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    display = parser.add_mutually_exclusive_group()
    display.add_argument("--wayland", dest="backend", action="store_const", const="wayland",
                         help="run under Weston nested in Xvfb")
    display.add_argument("--xwayland", dest="backend", action="store_const", const="xwayland",
                         help="run under Xwayland on headless Weston with the GL renderer")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--duration", type=float, default=30)
    mode.add_argument("--typing", action="store_true", help="type at eight characters per second and sample RAM")
    parser.add_argument("--items", type=int, default=0, help="seed this many completed plan entries")
    parser.add_argument("--settle", type=float, default=5)
    args = parser.parse_args()
    if args.items < 0:
        parser.error("items must be nonnegative")
    if not 0 < args.duration < float("inf") or not 0 <= args.settle < float("inf"):
        parser.error("duration must be finite and positive, and settle must be finite and nonnegative")
    try:
        cpu, elapsed = benchmark(args.executable.resolve(), args.duration, args.settle, args.backend, args.typing, args.items)
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")
    label = "Typing" if args.typing else "Focused idle"
    print(f"{label} CPU: {cpu:.3f}% of one core over {elapsed:.2f}s")


if __name__ == "__main__":
    main()
