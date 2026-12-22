#!/usr/bin/env python3
"""Measure focused post-typing CPU usage on a private Linux X display."""

import argparse
from contextlib import ExitStack
import ctypes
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


def benchmark(executable, duration, settle, wayland):
    with tempfile.TemporaryDirectory(prefix="planner-idle-") as directory:
        root = Path(directory)
        home = root / "home"
        plans = root / "plans"
        home.mkdir()
        plans.mkdir()
        (plans / ".plannerslayer.json").write_text(
            json.dumps({"user": "Benchmark", "repo": "", "provider": "none"})
        )
        env = os.environ.copy()
        for key in list(env):
            if key.startswith("XDG_") or key in {
                "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XAUTHORITY",
                "LD_LIBRARY_PATH", "GPUI_KIT_DRIVER",
            }:
                env.pop(key)
        env.update(HOME=str(home), PLANS_DIR=str(plans))

        with ExitStack() as stack:
            def launch(*command, **options):
                process = subprocess.Popen(command, env=env, **options)
                stack.callback(stop, process)
                return process

            read_fd, write_fd = os.pipe()
            with os.fdopen(read_fd) as display:
                try:
                    launch("Xvfb", "-displayfd", str(write_fd), "-screen", "0",
                           "1600x1000x24", "-nolisten", "tcp", pass_fds=(write_fd,))
                finally:
                    os.close(write_fd)
                if not select.select([display], [], [], 15)[0]:
                    raise RuntimeError("Timed out starting Xvfb")
                number = display.readline().strip()
                if not number.isdecimal():
                    raise RuntimeError("Xvfb failed to allocate a display")
                env["DISPLAY"] = f":{number}"

            if wayland:
                env["XDG_RUNTIME_DIR"] = str(root)
                launch("weston", "--backend=x11-backend.so", "--width=1280", "--height=860",
                       "--renderer=pixman", "--shell=kiosk-shell.so", "--socket=wayland-test",
                       "--no-config", "--idle-time=0")
                wait_for(lambda: (root / "wayland-test").exists(), "Weston")
                env["WAYLAND_DISPLAY"] = "wayland-test"

            app = launch(executable)
            return measure(app, env, plans, duration, settle, wayland)


def measure(app, env, plans, duration, settle, wayland):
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
    clock = process_clock(app.pid)
    start = time.monotonic()
    before = time.clock_gettime_ns(clock)
    time.sleep(duration)
    cpu = time.clock_gettime_ns(clock) - before
    elapsed = time.monotonic() - start
    check_focus()
    xdotool("type", " again")
    wait_for(lambda: persisted(TITLE + " again"), "typing to resume in the same field")
    return 100 * (cpu / 1e9) / elapsed, elapsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("--wayland", action="store_true", help="run under Weston nested in Xvfb")
    parser.add_argument("--duration", type=float, default=30)
    parser.add_argument("--settle", type=float, default=5)
    args = parser.parse_args()
    if not 0 < args.duration < float("inf") or not 0 <= args.settle < float("inf"):
        parser.error("duration must be finite and positive, and settle must be finite and nonnegative")
    try:
        cpu, elapsed = benchmark(args.executable.resolve(), args.duration, args.settle, args.wayland)
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")
    print(f"Focused idle CPU: {cpu:.3f}% of one core over {elapsed:.2f}s")


if __name__ == "__main__":
    main()
