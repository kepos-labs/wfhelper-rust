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
    xdo("windowsize", window_id, str(width), "900").check_returncode()
    def ready():
        geometry = xdo("getwindowgeometry", "--shell", window_id).stdout
        if f"WIDTH={width}" not in geometry.splitlines():
            xdo("windowsize", window_id, str(width), "900").check_returncode()
            return False
        return any(text.strip() == "Blocs de la vue d’ensemble · " + mode for _, _, text in nodes(window))
    try:
        until(ready, f"width {width}, layout {mode}")
    except RuntimeError:
        print("X11 window geometry:", xdo("getwindowgeometry", "--shell", window_id).stdout, flush=True)
        diagnostic(window)
        raise


def column_anchors(window):
    button = next((node for node, role, text in nodes(window)
                   if role in BUTTON and text.strip() == "Ouvrir en fenêtre · " + CYCLES), None)
    if button is None:
        return None
    # Compare against a default full-width panel. Its X coordinate is the
    # content origin regardless of panel Y position and editor scrolling.
    week = next((node for node, role, text in nodes(window)
                 if text.strip() == "Cette semaine"
                 and role in {"article", "document frame", "region", "section", "landmark"}), None)
    if week is None:
        return None
    cycles = button.parent
    while cycles and not (cycles.name == CYCLES and cycles.getRoleName() in {
        "article", "document frame", "region", "section", "landmark",
    }):
        cycles = cycles.parent
    if cycles is None:
        return None
    def horizontal(node):
        box = node.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        return box.x, box.width
    left, first_width = horizontal(week)
    right, second_width = horizontal(cycles)
    if first_width < 200 or second_width < 100:
        return None
    return left, right, first_width


def verify_right(window, explicit, timeout=20):
    editor = find(window, "Disposition")
    # Keep both panel anchors inside the viewport to obtain meaningful X11
    # coordinates, even when the editor has enough controls to scroll.
    click(editor)
    xdo("key", "ctrl+Home").check_returncode()
    def positioned():
        anchors = column_anchors(window)
        if anchors is None:
            return False
        left, right, width = anchors
        in_right_column = width * .4 <= right - left <= width * .6
        return in_right_column == explicit and anchors
    try:
        anchors = until(positioned, "Cycles panel in right column" if explicit else "Cycles panel geometry",
                        timeout=timeout)
    except RuntimeError:
        print("Layout coordinates (week, cycles, content width):", column_anchors(window), flush=True)
        diagnostic(window)
        raise
    finally:
        click(find(window, "Disposition"))
    return anchors


def select_right(window, window_id):
    left, panel, width = verify_right(window, explicit=False)
    assert abs(panel - left) < width * .1, (left, panel, width)
    combo = find(window, "Position · " + CYCLES, {"combo box"})
    xdo("windowfocus", window_id).check_returncode()
    combo.queryComponent().grabFocus()
    until(lambda: combo.getState().contains(pyatspi.STATE_FOCUSED), "focus on Cycles column control")
    # Open only this native popup. Activating its exact option avoids assuming
    # where keyboard navigation happened to start in WebKitGTK.
    xdo("key", "space").check_returncode()
    def option():
        return next((node for node, role, text in nodes(combo)
                     if role in {"menu item", "list item", "option"} and text.strip() == "Colonne droite"
                     and node.getState().contains(pyatspi.STATE_SHOWING)), None)
    try:
        target = until(option, "right-column option in focused popup", timeout=3)
        # Native option selection can be exposed either as an Action or as the
        # currently focused keyboard row, depending on the WebKitGTK release.
        click(target)
    except RuntimeError:
        xdo("key", "--delay", "100", "Home", "Down", "Down", "Return").check_returncode()
    verify_right(window, explicit=True)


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
                    select_right(window, window_id)
                    click(checkbox(window, RESETS))
                verify_right(window, explicit=True)
                verify(window, RESETS, False)

                resize(window, window_id, 850, "Compacte")
                verify(window, CYCLES, False)
                verify(window, RESETS, True)
                if not restart:
                    click(find(window, "Annuler le dernier changement", BUTTON))
                    resize(window, window_id, 1400, "Large")
                    verify(window, RESETS, True)
                    verify_right(window, explicit=True)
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
