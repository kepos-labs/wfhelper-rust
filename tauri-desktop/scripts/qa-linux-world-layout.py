"""Replay compact and wide World preferences on an exact Linux package."""
import argparse
from collections import deque
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time

import pyatspi


TITLE = "^WFHelper Rust$"
CYCLES = "Cycles planétaires"
RESETS = "Réinitialisations"
BUTTON = {"push button", "toggle button"}


def xdo(*args):
    return subprocess.run(["xdotool", *args], capture_output=True, text=True, timeout=5)


def until(test, description, timeout=20):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            result = test()
            if result is not None and result is not False:
                return result
        except (RuntimeError, AttributeError, NotImplementedError):
            pass
        time.sleep(0.1)
    raise RuntimeError(f"Timed out: {description}")


def nodes(root):
    pending = deque([root])
    while pending:
        node = pending.popleft()
        try:
            label = node.name
            if not label and "Text" in node.get_interfaces():
                label = node.queryText().getText(0, -1)
            yield node, node.getRoleName(), (label or "")
            pending.extend(node.getChildAtIndex(i) for i in range(node.childCount))
        except (RuntimeError, AttributeError, NotImplementedError):
            continue


def find(root, text, roles=None):
    return until(lambda: next((node for node, role, label in nodes(root)
                               if label.strip() == text and (roles is None or role in roles)), None), text)


def click(node):
    # WebKit's accessibility action can activate off-screen controls without moving the editor.
    if "Action" in node.get_interfaces():
        action = node.queryAction()
        for index in range(action.nActions):
            if action.getName(index).lower() in {"click", "press", "activate", "toggle"} and action.doAction(index):
                return
    component = node.queryComponent()
    component.grabFocus()
    bounds = component.getExtents(pyatspi.DESKTOP_COORDS)
    if bounds.width < 1 or bounds.height < 1:
        raise RuntimeError(f"Control has no screen bounds: {node.name}")
    result = xdo("mousemove", str(bounds.x + bounds.width // 2), str(bounds.y + bounds.height // 2), "click", "1")
    result.check_returncode()


def label_for(node, label):
    if label.strip():
        return label.strip()
    for relation in node.getRelationSet():
        if relation.getRelationType() != pyatspi.RELATION_LABELLED_BY:
            continue
        for index in range(relation.getNTargets()):
            target = relation.getTarget(index)
            text = target.name or (target.queryText().getText(0, -1) if "Text" in target.get_interfaces() else "")
            if text.strip():
                return text.strip()
    parent = node.parent
    if parent and parent.getRoleName() == "label":
        return next((text.strip() for child, _, text in nodes(parent) if child != node and text.strip()), "")
    return ""


def panel_present(window, name):
    # The named section may be exposed as a region, or as an unnamed heading
    # with a static-text child. A control in the editor is not panel evidence.
    for node, role, text in nodes(window):
        if role in {"region", "section", "landmark", "heading", "document frame", "article"}:
            if text.strip() == name:
                return True
            if role == "heading" and any(child != node and label.strip() == name for child, _, label in nodes(node)):
                return True
        if name == CYCLES and role in BUTTON and text.strip() == "Ouvrir en fenêtre · " + CYCLES:
            return True
    return False


def matching_checkbox(window, name):
    return next((node for node, role, label in nodes(window)
                 if role == "check box" and label_for(node, label) == name), None)


def checkbox(window, name):
    return until(lambda: matching_checkbox(window, name), "checkbox " + name)


def diagnostic(window):
    clues = []
    for node, role, label in nodes(window):
        text = label_for(node, label) if role == "check box" else label.strip()
        if (role == "check box" and len(clues) < 18) or any(
            term in text for term in (CYCLES, RESETS, "Disposition", "Colonne droite", "Blocs de la vue")
        ):
            state = node.getState()
            clues.append((role, label.strip(), text, state.contains(pyatspi.STATE_CHECKED),
                          state.contains(pyatspi.STATE_SHOWING)))
    print("AT-SPI (role, name, resolved label, checked, showing):", clues[:45], flush=True)


def verify(window, name, visible):
    def result():
        control = matching_checkbox(window, name)
        return (control is not None
                and control.getState().contains(pyatspi.STATE_CHECKED) == visible
                and panel_present(window, name) == visible)
    try:
        until(result, f"{name}, checked and visible = {visible}")
    except RuntimeError:
        diagnostic(window)
        raise


def resize(window, window_id, width, mode):
    xdo("windowsize", "--sync", window_id, str(width), "900").check_returncode()
    find(window, "Blocs de la vue d’ensemble · " + mode)


def select_right(window):
    combo = find(window, "Position · " + CYCLES, {"combo box"})
    # A native WebKit select supports End, Up, Enter. End is Pleine largeur,
    # so Up selects Colonne droite in the candidate's actual options.
    combo.queryComponent().grabFocus()
    xdo("key", "space", "End", "Up", "Return").check_returncode()
    verify_right(window)


def verify_right(window):
    def selected():
        combo = find(window, "Position · " + CYCLES, {"combo box"})
        if "Selection" in combo.get_interfaces():
            selection = combo.querySelection()
            if selection.nSelectedChildren and selection.getSelectedChild(0).name == "Colonne droite":
                return True
        return any(
            text == "Colonne droite" and (
                node.getState().contains(pyatspi.STATE_SELECTED)
                or (role not in {"menu item", "list item", "option"}
                    and node.getState().contains(pyatspi.STATE_SHOWING))
            )
            for node, role, text in nodes(combo) if node != combo
        )
    try:
        until(selected, "Colonne droite selected")
    except RuntimeError:
        diagnostic(window)
        raise


def stop(process):
    windows = xdo("search", "--onlyvisible", "--name", TITLE).stdout.splitlines()
    if windows and process.poll() is None:
        manager = subprocess.Popen(["openbox"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            until(lambda: subprocess.run(["wmctrl", "-m"], capture_output=True, timeout=5).returncode == 0,
                  "window manager", timeout=5)
            subprocess.run(["wmctrl", "-ic", hex(int(windows[0]))], check=True, timeout=5)
            process.wait(timeout=8)
            print("Package closed through the window manager with exit code", process.returncode, flush=True)
        except (RuntimeError, subprocess.SubprocessError) as error:
            print("Normal close could not be verified:", error, flush=True)
        finally:
            manager.terminate()
            manager.wait(timeout=5)
        if process.poll() is not None:
            return
    try:
        os.killpg(process.pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    try:
        process.wait(timeout=8)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait(timeout=5)
    until(lambda: xdo("search", "--onlyvisible", "--name", TITLE).returncode != 0, "package window closed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=lambda path: Path(path).resolve(strict=True))
    parser.add_argument("scratch", type=lambda path: Path(path).resolve(strict=True))
    args = parser.parse_args()
    if not os.environ.get("DISPLAY") or not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
        parser.error("Use an isolated session: xvfb-run -a dbus-run-session -- /usr/bin/python3 ...")
    if xdo("search", "--onlyvisible", "--name", TITLE).returncode == 0:
        raise RuntimeError("The isolated display is already running WFHelper.")
    subprocess.run([
        "gdbus", "call", "--session", "--dest", "org.a11y.Bus", "--object-path", "/org/a11y/bus",
        "--method", "org.freedesktop.DBus.Properties.Set", "org.a11y.Status", "IsEnabled", "<true>",
    ], check=True, timeout=10)
    profile = Path(tempfile.mkdtemp(prefix="world-layout-", dir=args.scratch))
    print("Isolated profile:", profile, flush=True)
    env = dict(os.environ, APPIMAGE_EXTRACT_AND_RUN="1", WEBKIT_DISABLE_DMABUF_RENDERER="1")
    for kind in ("CONFIG", "DATA", "CACHE"):
        path = profile / kind.lower()
        path.mkdir()
        env["XDG_" + kind + "_HOME"] = str(path)
    config = profile / "config" / "lab.kepos.wfhelper"
    config.mkdir()
    (config / "inventory-source.json").write_text(json.dumps({"disabled": True}), encoding="utf-8")
    desktop = pyatspi.Registry.getDesktop(0)
    with (profile / "candidate.log").open("w") as log:
        for restart in (False, True):
            package = subprocess.Popen([str(args.executable)], env=env, stdout=log,
                                       stderr=subprocess.STDOUT, start_new_session=True)
            try:
                window_id = until(lambda: xdo("search", "--onlyvisible", "--name", TITLE).stdout.strip() or None,
                                  "visible package window").splitlines()[0]
                window = find(desktop, "WFHelper Rust", {"frame", "window"})
                click(find(window, "Monde", BUTTON))
                click(find(window, "Disposition"))
                resize(window, window_id, 850, "Compacte")
                if not restart:
                    verify(window, CYCLES, True)
                    click(checkbox(window, CYCLES))
                verify(window, CYCLES, False)
                verify(window, RESETS, True)

                resize(window, window_id, 1400, "Large")
                verify(window, CYCLES, True)
                if not restart:
                    select_right(window)
                    click(checkbox(window, RESETS))
                verify_right(window)
                verify(window, RESETS, False)

                resize(window, window_id, 850, "Compacte")
                verify(window, CYCLES, False)
                verify(window, RESETS, True)
                if not restart:
                    click(find(window, "Annuler le dernier changement", BUTTON))
                    resize(window, window_id, 1400, "Large")
                    verify(window, RESETS, True)
                    verify_right(window)
                    click(checkbox(window, RESETS))
                    verify(window, RESETS, False)
                print("PASS", args.executable.name,
                      "independent narrow/wide preferences after restart" if restart else "real controls and cross-width undo",
                      flush=True)
                if not restart:
                    # The WebKit storage write is asynchronous; allow it to settle before normal shutdown.
                    time.sleep(2)
            finally:
                stop(package)


if __name__ == "__main__":
    main()
