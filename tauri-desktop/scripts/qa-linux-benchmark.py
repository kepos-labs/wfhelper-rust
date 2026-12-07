"""Compare the two verified Linux AppImages on an isolated X11 desktop."""

import argparse
import json
import os
from pathlib import Path
import signal
from urllib.request import build_opener, ProxyHandler
import socket
import statistics
import subprocess
import time
from collections import deque

import pyatspi
from playwright.sync_api import sync_playwright

from importlib.machinery import SourceFileLoader

sample = SourceFileLoader("memory_sample", str(Path(__file__).with_name(
    "qa-linux-benchmark-memory.py"))).load_module().sample
SIZE = (1180, 790)
PARTS = [(weapon, part) for weapon in ("Acceltra", "Braton", "Boltor", "Burston")
         for part in ("Barrel", "Receiver", "Stock")]
LABELS = {f"{weapon.lower()} prime" for weapon, _ in PARTS}
INVENTORY = {"Suits": [], "PlayerLevel": 15, "MiscItems": [
    {"ItemType": f"/Lotus/Types/Recipes/Weapons/WeaponParts/{weapon}Prime{part}", "ItemCount": 2}
    for weapon, part in PARTS]}


def until(get, description, timeout=35):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        result = get()
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError(f"Timed out waiting for {description}")


def descendants(root):
    pending = deque([root])
    while pending:
        node = pending.popleft()
        try:
            yield node, node.getRoleName(), node.name or ""
            pending.extend(node.getChildAtIndex(i) for i in range(node.childCount))
        except (AttributeError, RuntimeError, NotImplementedError):
            continue


def control(window, name, roles):
    return until(lambda: next((node for node, role, label in descendants(window)
                 if role in roles and label == name and node.getState().contains(pyatspi.STATE_SENSITIVE)), None), name)


def activate(node):
    action = node.queryAction()
    for i in range(action.nActions):
        if action.getName(i).lower() in {"click", "press", "activate"} and action.doAction(i):
            return
    raise RuntimeError("The accessible control could not be activated")


def rust_ready():
    desktop = pyatspi.Registry.getDesktop(0)
    window = until(lambda: next((node for node, role, name in descendants(desktop)
                   if role == "frame" and name == "WFHelper Rust"), None), "Tauri window")
    activate(control(window, "Inventaire", {"push button", "toggle button"}))
    def display_selector():
        for node, role, label in descendants(window):
            if role != "combo box":
                continue
            options = {name for _, _, name in descendants(node)}
            if "Affichage" in label or {"Liste", "Cartes"} <= options:
                return node
        return None

    try:
        view = until(display_selector, "inventory display selector")
    except RuntimeError as error:
        controls = [(role, label) for _, role, label in descendants(window)
                    if role in {"combo box", "menu item", "push button", "toggle button"}]
        raise RuntimeError(f"Inventory controls visible through AT-SPI: {controls[:65]}") from error
    if not view.queryComponent().grabFocus():
        raise RuntimeError("Could not focus the inventory view selector")
    subprocess.run(["xdotool", "key", "space", "End", "Return"], check=True, timeout=5)


    def cards():
        return [label for _, role, label in descendants(window)
                if role in {"push button", "toggle button"}
                and any(part in label.lower() for part in LABELS)]

    try:
        until(lambda: len(cards()) == 12, "twelve Rust inventory cards")
    except RuntimeError as error:
        visible = [(role, label) for _, role, label in descendants(window) if label]
        raise RuntimeError(f"Matched Rust cards: {cards()}; inventory tree: {visible[:120]}") from error
    return cards


def electron_ready(page):
    page.evaluate("""() => {
      localStorage.setItem('setup-completed-v2','1');
      localStorage.setItem('setup-completed','1');
    }""")
    page.reload(wait_until="load")
    page.locator('#sidebar [data-view="inventory"]').evaluate("button => button.click()")
    page.locator('[data-tour-tab="all_parts"]').evaluate("button => button.click()")
    cards = page.locator('.item-card')
    cards.get_by_text("Braton Prime", exact=False).first.wait_for(state="attached")
    until(lambda: cards.count() == 12, "twelve Electron inventory cards")
    return cards.all_text_contents


def x11_window(title):
    def lookup():
        output = subprocess.check_output(["wmctrl", "-lG"], text=True, timeout=5)
        return next((row.split(maxsplit=7) for row in output.splitlines()
                     if len(row.split(maxsplit=7)) == 8 and row.split(maxsplit=7)[7] == title), None)
    return until(lookup, f"X11 window {title}")


def size_window(title):
    window_id = x11_window(title)[0]
    subprocess.run(["wmctrl", "-i", "-r", window_id, "-b", "remove,maximized_vert,maximized_horz"],
                   check=True, timeout=5)
    subprocess.run(["wmctrl", "-i", "-r", window_id, "-e", f"0,20,20,{SIZE[0]},{SIZE[1]}"],
                   check=True, timeout=5)
    until(lambda: tuple(map(int, x11_window(title)[4:6])) == SIZE, f"window size for {title}")


def sample_run(root, kind, repeat, executable, playwright):
    profile = root / f"{kind}-{repeat}"
    profile.mkdir()
    for part in ("config", "data", "cache", "user"):
        (profile / part).mkdir()
    snapshot = profile / "inventory.json"
    snapshot.write_text(json.dumps(INVENTORY), encoding="utf-8")
    failed_proxy = "http://127.0.0.1:9"
    env = dict(os.environ, XDG_CONFIG_HOME=str(profile / "config"), LANG="en_US.UTF-8",
               XDG_DATA_HOME=str(profile / "data"), XDG_CACHE_HOME=str(profile / "cache"),
               HTTP_PROXY=failed_proxy, HTTPS_PROXY=failed_proxy, ALL_PROXY=failed_proxy,
               http_proxy=failed_proxy, https_proxy=failed_proxy, all_proxy=failed_proxy,
               NO_PROXY="127.0.0.1,localhost", no_proxy="127.0.0.1,localhost", WF_DISABLE_AUTO_UPDATE="1")
    app = child = None
    try:
        if kind == "rust":
            config = profile / "config" / "lab.kepos.wfhelper"
            config.mkdir()
            (config / "inventory-source.json").write_text(json.dumps(str(snapshot)), encoding="utf-8")
            started = time.monotonic()
            child = subprocess.Popen([executable, snapshot], env=dict(env, WEBKIT_DISABLE_DMABUF_RENDERER="1"),
                                     start_new_session=True)
            pid = child.pid
            title = "WFHelper Rust"
            size_window(title)
            cards = rust_ready()
        else:
            user = profile / "user"
            (user / "inventory-reload-state.json").write_text(json.dumps({
                "inventorySource": "manual", "inventoryPath": str(snapshot)}), encoding="utf-8")
            started = time.monotonic()
            with socket.socket() as listener:
                listener.bind(("127.0.0.1", 0))
                port = listener.getsockname()[1]
            child = subprocess.Popen([executable, f"--remote-debugging-port={port}",
                                      "--proxy-server=" + failed_proxy], start_new_session=True,
                env=dict(env, WFHELPER_USER_DATA=str(user), WFHELPER_EE_LOG=str(profile / "EE.log")))
            pid = child.pid
            endpoint = f"http://127.0.0.1:{port}"
            opener = build_opener(ProxyHandler({}))

            def devtools_ready():
                try:
                    with opener.open(endpoint + "/json/version", timeout=1) as response:
                        return json.load(response).get("webSocketDebuggerUrl")
                except OSError:
                    return None

            until(devtools_ready, "Electron DevTools endpoint")
            app = playwright.chromium.connect_over_cdp(endpoint, timeout=10000)
            page = until(lambda: next((page for context in app.contexts for page in context.pages
                                      if page.url.startswith("file:")), None), "Electron window")
            title = "WFHelper"
            size_window(title)
            cards = electron_ready(page)
        ready_ms = round((time.monotonic() - started) * 1000)
        assert len(cards()) == len(PARTS)
        time.sleep(30)
        assert tuple(map(int, x11_window(title)[4:6])) == SIZE and len(cards()) == len(PARTS)
        samples = []
        for index in range(10):
            if index:
                time.sleep(1)
            samples.append(sample(Path("/proc"), pid))
        return {"app": kind, "repeat": repeat, "ready_ms": ready_ms, "window": SIZE,
                "cards": len(PARTS), "samples": samples,
                "median": {key: statistics.median(row[key] for row in samples) for key in samples[0]}}
    finally:
        if app:
            app.close()
        if child and child.poll() is None:
            os.killpg(child.pid, signal.SIGTERM)
            child.wait(timeout=10)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rust", type=Path)
    parser.add_argument("electron", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        parser.error("The benchmark uses a disposable GitHub runner")
    args.output.mkdir()
    results = []
    with sync_playwright() as playwright:
        for app, repeat in (("rust", 1), ("electron", 1), ("electron", 2),
                            ("rust", 2), ("rust", 3), ("electron", 3)):
            results.append(sample_run(args.output, app, repeat, getattr(args, app), playwright))
            (args.output / "evidence.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
            print(json.dumps({key: value for key, value in results[-1].items() if key != "samples"}), flush=True)
