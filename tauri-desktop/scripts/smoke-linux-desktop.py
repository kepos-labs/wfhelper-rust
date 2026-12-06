"""Exercise the installed Linux WebKitGTK application through AT-SPI."""

import subprocess
import sys
import time
from collections import deque

import pyatspi

BUTTON_ROLES = {"push button", "toggle button"}


def descendants(root):
    pending = deque([root])
    while pending:
        node = pending.popleft()
        try:
            label = node.name
            if not label and "Text" in node.get_interfaces():
                label = node.queryText().getText(0, -1)
            yield node, node.getRoleName(), label
            pending.extend(node.getChildAtIndex(i) for i in range(node.childCount))
        except (AttributeError, RuntimeError, NotImplementedError):
            continue


def find(root, description, predicate, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        for node, role, name in descendants(root):
            if predicate(role, name):
                return node
        time.sleep(0.25)
    visible = [(role, name) for _, role, name in descendants(root) if name]
    relevant = [(role, name) for role, name in visible if role in BUTTON_ROLES
                or any(word in name.casefold() for word in ("arbiters", "forma", "neutre", "adhésion", "recherche"))]
    raise RuntimeError(f"Timed out waiting for {description}; relevant controls: {relevant[:80]}; content: {visible[:35]}")


def click(node, name):
    component = node.queryComponent()
    component.grabFocus()  # Scroll a native control into view before clicking it.
    bounds = component.getExtents(pyatspi.DESKTOP_COORDS)
    if bounds.width <= 0 or bounds.height <= 0:
        raise RuntimeError(f"Button {name!r} has no screen bounds")
    subprocess.run([
        "xdotool", "mousemove", "--sync",
        str(bounds.x + bounds.width // 2), str(bounds.y + bounds.height // 2),
        "click", "1",
    ], check=True, timeout=5)


def button(window, name):
    node = find(window, f"button {name!r}", lambda role, label: role in BUTTON_ROLES and label == name)
    click(node, name)


def visible_content(window, text):
    # WebKitGTK can expose the same HTML text as a heading, a document frame
    # or a generic container. Exclude controls so sidebar labels cannot pass.
    return find(
        window, f"page content {text!r}",
        lambda role, name: name == text
        and role not in {"push button", "toggle button", "link", "menu item"},
    )


def includes_content(window, text):
    # French thousands separators can be regular, non-breaking or thin spaces.
    def contains(role, name):
        return role not in {"push button", "toggle button", "link"} and bool(name) and text in " ".join(name.split())

    return find(window, f"content containing {text!r}", contains)


def syndicate_rank_flow(window):
    wiki = find(
        window, "Arbiters of Hexis Wiki control",
        lambda role, name: role in BUTTON_ROLES and name == "Wiki · Arbiters of Hexis",
    )
    # Use the nearest ancestor with rank controls. WebKitGTK can expose the
    # syndicate card as an article or a generic container.
    card = wiki.parent
    while card is not None and card != window:
        targets = [node for node, role, name in descendants(card)
                   if role in BUTTON_ROLES and name == "Rang 1"]
        if targets:
            if len(targets) != 1:
                raise RuntimeError("The Arbiters card does not provide a unique rank 1 control")
            click(targets[0], "Arbiters rank 1")
            break
        card = card.parent
    else:
        raise RuntimeError("No Arbiters rank 1 control in the accessible card")
    includes_content(window, "Rang 0 · Neutre")
    includes_content(window, "Adhésion comprise")
    includes_content(window, "90 000 crédits · 10 000 manquant(s)")
    includes_content(window, "25 000 points · Arbiters of Hexis · 1 j après aujourd’hui")

    button(window, "Forma · fiche de sacrifice")
    modal = find(window, "Forma sacrifice dialog", lambda role, name: role == "dialog" and name == "Forma")
    for label in ("En stock", "Nécessaire", "Manquant"):
        visible_content(modal, label)
    button(modal, "Fermer")

    button(window, "Tableau de bord")
    button(window, "Syndicats")
    includes_content(window, "90 000 crédits · 10 000 manquant(s)")
    button(window, "Effacer les objectifs")
    visible_content(window, "Aucun objectif de rang sélectionné.")


desktop = pyatspi.Registry.getDesktop(0)
window = find(
    desktop, "WFHelper Rust window",
    lambda role, name: role in {"frame", "window"} and name == "WFHelper Rust",
)
mode = sys.argv[1]
if mode == "world-notification":
    button(window, "Continuer sans inventaire")
    button(window, "Monde")
    heading = find(window, "rotation alert settings", lambda _, name: name == "Alertes de rotation")
    click(heading, "Alertes de rotation")
    baro = find(window, "Baro reminder checkbox", lambda role, name: role == "check box" and name == "Départ de Baro")
    click(baro, "Départ de Baro")
    button(window, "Syndicats")
    sys.exit(0)

if mode == "without-inventory":
    button(window, "Continuer sans inventaire")

button(window, "Syndicats")
visible_content(window, "Syndicats")
if mode == "with-inventory":
    visible_content(window, "Ostron")
    visible_content(window, "Entrati")
    syndicate_rank_flow(window)
elif mode == "without-inventory":
    find(window, "no-inventory guidance",
         lambda _, name: bool(name) and "Charge un inventaire depuis Réglages" in name)
else:
    raise RuntimeError(f"Unknown smoke mode: {mode}")

button(window, "Maîtrise")
button(window, "Incarnon")
visible_content(window, "Armes Incarnon")
visible_content(window, "Armes Incarnon natives")
find(window, "Laetum in the native catalogue",
     lambda role, name: role in {"push button", "toggle button"} and name == "Laetum")

button(window, "Monde")
visible_content(window, "Monde")
button(window, "Cycles")
button(window, "Ouvrir en fenêtre")
cycles = find(desktop, "detached planet cycles window",
              lambda role, name: role in {"frame", "window"}
              and name == "WFHelper Rust · Cycles planétaires")
visible_content(cycles, "Cycles planétaires")
print(f"Verified Syndicates, World and Mastery in the installed app ({mode}).")
