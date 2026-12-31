"""Run the real Linux browser with a private display and two local fixtures."""

import json
import os
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path


def isolated(binary):
    with tempfile.TemporaryDirectory(prefix="relaytest") as home:
        env = dict(os.environ, HOME=home, GTK_MODULES="gail:atk-bridge",
                   XDG_CONFIG_HOME=home + "/config", XDG_DATA_HOME=home + "/data",
                   XDG_CACHE_HOME=home + "/cache", GSETTINGS_BACKEND="memory")
        subprocess.run([
            "dbus-run-session", "--", "xvfb-run", "-a", "-s", "-screen 0 1280x820x24",
            sys.executable, __file__, "--isolated", str(Path(binary).resolve()), home
        ], env=env, check=True)


@contextmanager
def process(*args):
    child = subprocess.Popen(args, stdout=subprocess.PIPE, text=True)
    try:
        yield child
    finally:
        child.terminate()
        child.wait(timeout=5)


def children(node):
    for index in range(node.get_child_count()):
        child = node.get_child_at_index(index)
        if child:
            yield child


def walk(node):
    yield node
    for child in children(node):
        yield from walk(child)


def wait_for(predicate, reason):
    end = time.monotonic() + 12
    while time.monotonic() < end:
        while GLib.MainContext.default().iteration(False):
            pass
        try:
            found = predicate()
            if found:
                return found
        except GLib.Error:
            pass
        time.sleep(.08)
    raise TimeoutError(reason)


def find(name):
    def locate():
        app = next((n for n in children(Atspi.get_desktop(0)) if n.get_process_id() == browser.pid), None)
        if app:
            return next((n for n in walk(app) if n.get_name() == name), None)
    return wait_for(locate, name)


def press(name):
    if not Atspi.Action.do_action(find(name), 0):
        raise AssertionError(name)


def keys(*args):
    subprocess.run(["xdotool", *args], check=True)


def capture(origin, path):
    find("Delivery options")
    keys("key", "ctrl+k")
    find("COMMANDS")
    keys("type", "viewport 390x844")
    keys("key", "Return")
    find("390 × 844")
    press("RECORD")
    find("STOP")
    press("Express Tomorrow")
    find("Events 1")
    press("Calculate shipping")
    find("Rate unavailable (HTTP 503)")
    find("Events 3")
    press("STOP")
    find("Recording stopped")
    press("Save")
    find("SESSION PREVIEW")
    press("Save file")
    find("Save session")
    keys("key", "ctrl+a")
    keys("type", str(path))
    keys("key", "Return")
    find("Session saved")
    data = json.loads(path.read_bytes())
    expected = json.loads((Path(__file__).parents[1] / "fixtures/express.relay").read_bytes())
    expected["origin"] = origin
    for entry, recorded in zip(expected["events"], data["events"], strict=True):
        entry["at_ms"] = recorded["at_ms"]
    assert data == expected, "Unexpected fields in exported session"


def start_replay(origin):
    find("SESSION PREVIEW")
    press("Import session")
    find("Session imported")
    assert not Atspi.Text.get_text(find("Local address"), 0, -1)
    press("Replay")
    find("Replay destination")
    keys("key", "ctrl+a")
    keys("type", origin)
    press("Start replay")
    find("Replay · Ready · 0 / 3")
    find("390 × 844")
    assert Atspi.Text.get_text(find("Local address"), 0, -1) == origin + "/"


def replay(origin):
    start_replay(origin)
    press("Next step")
    find("Replay · Ready · 1 / 3")
    press("Pause")
    find("Replay · Paused · 1 / 3")
    press("Resume")
    find("Replay · Ready · 1 / 3")
    press("Next step")
    find("Rate unavailable (HTTP 503)")
    find("Replay · Ready · 2 / 3")
    press("Next step")
    find("Replay · Complete · 3 / 3")
    press("STOP")
    find("Replay stopped")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        isolated(sys.argv[1] if len(sys.argv) == 2 else "target/debug/relay")
        sys.exit(0)
    if len(sys.argv) != 4 or sys.argv[1] != "--isolated" or sys.argv[3] != os.environ["HOME"]:
        sys.exit("Usage: python3 tests/desktop.py [binary]")
    import gi
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi, GLib

    Atspi.init()
    exe, folder = sys.argv[2:]
    output = Path(folder) / "checkout.relay"
    with process("openbox"), process(exe, "--fixture", "0") as server, process(exe, "--fixture", "0") as other:
        first = server.stdout.readline().strip()
        second = other.stdout.readline().strip()
        assert first and second and first != second
        with process(exe, first + "/?token=omit#private") as browser:
            capture(first, output)
        with process(exe, str(output)) as browser:
            replay(second)
        missing = json.loads(output.read_bytes())
        missing["events"][0]["event"]["target"]["value"] = "missing"
        broken = Path(folder) / "missing.relay"
        broken.write_text(json.dumps(missing))
        with process(exe, str(broken)) as browser:
            start_replay(second)
            press("Next step")
            find("Replay · Step 1 failed · Target not found")
            find("Delivery options")
        print("Desktop acceptance passed")
