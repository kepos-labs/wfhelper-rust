"""Verify daily reputation estimates in a packaged app on a fresh CI display.

Run with xvfb-run -a dbus-run-session -- /usr/bin/python3
followed by this script and the path to the packaged executable or AppImage.
"""

import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
from collections import deque

if not sys.platform.startswith("linux") or os.environ.get("GITHUB_ACTIONS") != "true":
    raise SystemExit("This smoke requires an isolated Linux GitHub Actions display.")

import pyatspi


def nodes(start):
    queue = deque([start])
    while queue:
        node = queue.popleft()
        try:
            name = node.name
            if not name and "Text" in node.get_interfaces():
                name = node.queryText().getText(0, -1)
            yield node, node.getRoleName(), " ".join((name or "").split())
            queue.extend(node.getChildAtIndex(i) for i in range(node.childCount))
        except (AttributeError, RuntimeError, NotImplementedError):
            continue


def wait_for(root, description, predicate, app=None):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if app is not None and app.poll() is not None:
            print(f"Packaged application exited before GTK opened a window ({app.returncode})", file=sys.stderr)
            raise SystemExit(75)
        for node, role, name in nodes(root):
            if predicate(role, name):
                return node
        time.sleep(0.25)
    raise RuntimeError(f"Timed out waiting for {description}")


def is_button(role):
    return role in {"push button", "toggle button"}


def click(node):
    action = node.queryAction()
    activate = next((index for index in range(action.nActions)
                     if action.getName(index).lower() in {"click", "press", "activate"}), None)
    if activate is None or not action.doAction(activate):
        raise RuntimeError(f"Could not activate {node.name!r} through AT-SPI")


def choose_rank_one(window, faction):
    wiki = wait_for(window, f"{faction} card", lambda role, name: is_button(role) and name == f"Wiki · {faction}")
    card = wiki.parent
    while card is not None and card != window:
        matches = [node for node, role, name in nodes(card) if is_button(role) and name == "Rang 1"]
        if matches:
            if len(matches) != 1:
                raise RuntimeError(f"Expected one rank 1 control for {faction}")
            click(matches[0])
            return
        card = card.parent
    raise RuntimeError(f"The {faction} card has no rank 1 control")


def expect_text(window, text):
    wait_for(window, text, lambda role, name: not is_button(role) and text in name)


def expect_unknown_cap(window):
    # WebKitGTK exposes <summary> as a button; some versions also expose its
    # label as static text below that button.
    wait_for(window, "daily pool summary with unknown cap",
             lambda _, name: name == "Plafonds quotidiens · plafond inconnu")


def run(executable, directory):
    profile = Path(directory)
    env = {**os.environ, "APPIMAGE_EXTRACT_AND_RUN": "1", "WEBKIT_DISABLE_DMABUF_RENDERER": "1"}
    for kind in ("CONFIG", "DATA", "CACHE"):
        folder = profile / kind.lower()
        folder.mkdir()
        env[f"XDG_{kind}_HOME"] = str(folder)

    snapshot = profile / "inventory.json"
    payload = {
        # Keep a recognized inventory collection while leaving the mastery rank unknown.
        "MiscItems": [],
        "Affiliations": [
            {"Tag": "ArbitersSyndicate", "Standing": -20000, "Title": -1},
            {"Tag": "CephalonSudaSyndicate", "Standing": -20000, "Title": -1},
            {"Tag": "CetusSyndicate", "Standing": 0, "Title": 0, "Initiated": True},
        ],
        "DailyAffiliation": 40000,
        "DailyAffiliationCetus": 0,
    }

    def write_snapshot():
        pending = snapshot.with_suffix(".next")
        pending.write_text(json.dumps(payload), encoding="utf-8")
        pending.replace(snapshot)

    write_snapshot()
    subprocess.run(["gdbus", "call", "--session", "--dest", "org.a11y.Bus",
                    "--object-path", "/org/a11y/bus", "--method", "org.freedesktop.DBus.Properties.Set",
                    "org.a11y.Status", "IsEnabled", "<true>"], check=True, timeout=5, stdout=subprocess.DEVNULL)
    with subprocess.Popen([executable, snapshot], env=env, start_new_session=True) as app:
        try:
            desktop = pyatspi.Registry.getDesktop(0)
            window = wait_for(desktop, "packaged desktop window",
                              lambda role, name: role in {"frame", "window"}
                              and (name == "WFHelper Rust" or name.startswith("WFHelper Rust · ")), app=app)
            click(wait_for(window, "Syndicats button", lambda role, name: is_button(role) and name == "Syndicats"))
            expect_unknown_cap(window)
            choose_rank_one(window, "Arbiters of Hexis")
            choose_rank_one(window, "Cephalon Suda")
            choose_rank_one(window, "Ostron")
            expect_text(window, "50 000 points · Arbiters of Hexis, Cephalon Suda · 1 j après aujourd’hui")
            expect_text(window, "5 000 points · Ostron · 1 j après aujourd’hui")

            payload.update(DailyAffiliation=50000, DailyAffiliationCetus=5000)
            write_snapshot()
            expect_text(window, "50 000 points · Arbiters of Hexis, Cephalon Suda · Aujourd’hui")
            expect_text(window, "5 000 points · Ostron · Aujourd’hui")
            print("Packaged Syndicats plan uses the shared faction pool once, then follows fresh standing balances.")
        finally:
            try:
                os.killpg(app.pid, signal.SIGTERM)
                app.wait(timeout=5)
            except ProcessLookupError:
                pass
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(app.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                app.wait(timeout=5)


if __name__ == "__main__":
    if len(sys.argv) != 2 or not os.environ.get("DISPLAY") or not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
        raise SystemExit("Pass one packaged executable under xvfb-run and dbus-run-session.")
    with tempfile.TemporaryDirectory(prefix="wfhelper-syndicate-pools-") as directory:
        run(Path(sys.argv[1]).resolve(strict=True), directory)
