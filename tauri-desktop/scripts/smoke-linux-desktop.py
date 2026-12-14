"""Exercise the installed Linux WebKitGTK application through AT-SPI."""

import json
import os
from pathlib import Path
import subprocess
import sys
import time
from collections import deque

import pyatspi

BUTTON_ROLES = {"push button", "toggle button"}
# WebKitGTK exposes <button aria-haspopup="dialog"> as a combo box.
DIALOG_TRIGGER_ROLES = BUTTON_ROLES | {"combo box"}


def descendants(root):
    pending = deque([root])
    while pending:
        node = pending.popleft()
        try:
            pending.extend(node.getChildAtIndex(i) for i in range(node.childCount))
            label = node.name
            if not label and "Text" in node.get_interfaces():
                try:
                    label = node.queryText().getText(0, -1)
                except (AttributeError, RuntimeError, NotImplementedError):
                    pass  # Some WebKit containers expose Text but cannot read it.
            yield node, node.getRoleName(), label
        except (AttributeError, RuntimeError, NotImplementedError):
            continue


def find(root, description, predicate, timeout=30, enabled=False):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        for node, role, name in descendants(root):
            if predicate(role, name) and (not enabled or node.getState().contains(pyatspi.STATE_SENSITIVE)):
                return node
        time.sleep(0.25)
    visible = [(role, name) for _, role, name in descendants(root) if name]
    relevant = [(role, name) for role, name in visible if role in BUTTON_ROLES
                or any(word in name.casefold() for word in ("arbiters", "forma", "neutre", "adhésion", "recherche", "archaic", "archwing", "laetum"))]
    raise RuntimeError(f"Timed out waiting for {description}; relevant controls: {relevant[:80]}; content: {visible[:35]}")


def click(node, name):
    component = node.queryComponent()
    component.grabFocus()  # Scroll a native control into view before clicking it.
    bounds = component.getExtents(pyatspi.DESKTOP_COORDS)
    if bounds.width <= 0 or bounds.height <= 0:
        raise RuntimeError(f"Button {name!r} has no screen bounds")
    subprocess.run([
        "xdotool", "mousemove",
        str(bounds.x + bounds.width // 2), str(bounds.y + bounds.height // 2),
        "click", "1",
    ], check=True, timeout=5)


def button(window, name):
    node = find(window, f"button {name!r}", lambda role, label: role in BUTTON_ROLES and label == name, enabled=True)
    click(node, name)


def verify_sidebar_modes(window):
    button(window, "Réduire la barre latérale")
    find(window, "the compact sidebar expand control",
         lambda role, name: role in BUTTON_ROLES and name == "Développer la barre latérale")
    button(window, "Réglages")
    button(window, "Apparence")
    visible_content(window, "Thème")
    button(window, "Développer la barre latérale")
    find(window, "the expanded sidebar collapse control",
         lambda role, name: role in BUTTON_ROLES and name == "Réduire la barre latérale")
    print("Verified that the installed sidebar can collapse, navigate by its accessible labels, and expand.")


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


def activate_button(node, name):
    action = node.queryAction()
    activate = next((index for index in range(action.nActions)
                     if action.getName(index).lower() in {"click", "press", "activate"}), None)
    if activate is None or not action.doAction(activate):
        raise RuntimeError(f"Could not activate {name!r} through AT-SPI")


def search_text(window, label_prefix, text):
    field = find(window, f"search field {label_prefix!r}", lambda role, name:
                 role in {"entry", "text", "embedded"} and bool(name) and name.startswith(label_prefix),
                 enabled=True)
    if not field.queryComponent().grabFocus():
        raise RuntimeError(f"Could not focus {label_prefix!r}")
    subprocess.run(["xdotool", "key", "ctrl+a"], check=True, timeout=5)
    subprocess.run(["xdotool", "type", "--clearmodifiers", text], check=True, timeout=5)


def open_item_dialog(window, label):
    trigger = find(window, f"{label} dialog trigger", lambda role, name:
                   role in DIALOG_TRIGGER_ROLES and bool(name) and name.casefold() == label.casefold(),
                   enabled=True)
    # WebKit's combo-box role need not expose the Action interface's click.
    if not trigger.queryComponent().grabFocus():
        raise RuntimeError(f"Could not focus {label!r}")
    subprocess.run(["xdotool", "key", "Return"], check=True, timeout=5)
    return find(window, f"{label} dialog", lambda role, name:
                role == "dialog" and bool(name) and name.casefold() == label.casefold(), timeout=12)


def incarnon_detail(window, weapon):
    detail = open_item_dialog(window, weapon)
    find(detail, "the Incarnon Wiki action", lambda role, name:
         role in BUTTON_ROLES and name == "Ouvrir sur le Wiki")
    return detail


def close_item_dialog(window, detail):
    label = detail.name
    deactivate = find(detail, "the item dialog close button", lambda role, name:
                      role in BUTTON_ROLES and name == "Fermer la fiche", enabled=True)
    activate_button(deactivate, "Fermer la fiche")
    deadline = time.monotonic() + 5
    while any(role == "dialog" and name == label for _, role, name in descendants(window)):
        if time.monotonic() >= deadline:
            raise RuntimeError(f"The {label!r} dialog did not close")
        time.sleep(0.1)


def verify_foundry_set(window, inventory):
    # Share the Windows scenario's recipe fixture and replace the same file the app loaded.
    button(window, "Fonderie")
    button(window, "Recettes")
    status = find(window, "Foundry availability selector",
                  lambda role, name: role == "combo box" and "Disponibilité" in name, enabled=True)
    if not status.queryComponent().grabFocus():
        raise RuntimeError("Could not focus the Foundry availability selector.")
    subprocess.run(["xdotool", "key", "space", "Home", "Down", "Down", "Return"], check=True, timeout=5)
    visible_content(window, "Yareli")
    button(window, "Vérifier la chaîne")
    includes_content(window, "Fabricable avec ton stock")

    original = inventory.read_bytes()
    incomplete = json.loads(original)
    incomplete["Recipes"].pop()
    pending = inventory.with_suffix(".next")
    pending.write_text(json.dumps(incomplete), encoding="utf-8")
    pending.replace(inventory)
    visible_content(window, "0 recettes")
    pending.write_bytes(original)
    pending.replace(inventory)
    visible_content(window, "Yareli")
    print("Verified the installed Foundry set across both live inventory replacements.")


def verify_upgraded_trade_ledger(window):
    button(window, "Analyse des échanges")
    summary = find(window, "FIFO summary control",
                   lambda _, name: name == "Coût de revient des ventes", enabled=True)
    click(summary, "Coût de revient des ventes")
    expected = [
        ("Unités rapprochées", "2"),
        ("Unités sans marge calculable", "1"),
        ("Coût des unités rapprochées", "40,00 p"),
        ("Marge estimée", "20,00 p"),
    ]
    # WebKitGTK may expose the terms and values separately or as one grouped label.
    terms = [term for term, _ in expected]
    labels = []
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        for node, _, name in descendants(window):
            if name != "Coût de revient estimé" and (not name or terms[0] not in name):
                continue
            while node is not None and node != summary.parent:
                labels = [" ".join(label.split()) for _, _, label in descendants(node) if label]
                adjacent = set(zip(labels, labels[1:]))
                if all((term, value) in adjacent or f"{term} {value}" in labels
                       for term, value in expected):
                    print("Verified the upgraded trade ledger and its four FIFO totals.")
                    return
                node = node.parent
        time.sleep(0.25)
    raise RuntimeError(f"The upgraded FIFO totals did not match: {labels}")


def choose_syndicate_rank(window, faction, rank=1):
    wiki = find(
        window, f"{faction} Wiki control",
        lambda role, name: role in BUTTON_ROLES and name == f"Wiki · {faction}",
    )
    # Use the nearest ancestor with rank controls. WebKitGTK can expose the
    # syndicate card as an article or a generic container.
    card = wiki.parent
    rank_label = f"Rang {rank}"
    while card is not None and card != window:
        targets = [node for node, role, name in descendants(card)
                   if role in BUTTON_ROLES and name == rank_label]
        if targets:
            if len(targets) != 1:
                raise RuntimeError(f"The {faction} card does not provide a unique {rank_label} control")
            click(targets[0], f"{faction} · {rank_label}")
            break
        card = card.parent
    else:
        raise RuntimeError(f"No {faction} {rank_label} control in the accessible card")


def shared_syndicate_costs(window):
    includes_content(window, "180 000 crédits · 100 000 manquant(s)")
    includes_content(window, "50 000 points · Arbiters of Hexis, Cephalon Suda · 2 j après aujourd’hui")
    includes_content(window, "Forma · 1 / 2 en stock · 1 manquant(s)")


def syndicate_rank_flow(window):
    choose_syndicate_rank(window, "Arbiters of Hexis")
    # Rank zero plus the combined credit charge checks that joining was included.
    # WebKitGTK exposes the rank on the compact step, but can omit the visual badge.
    includes_content(window, "Rang 0 · Neutre")
    includes_content(window, "90 000 crédits · 10 000 manquant(s)")
    includes_content(window, "25 000 points · Arbiters of Hexis · 1 j après aujourd’hui")

    button(window, "Forma · fiche de sacrifice")
    modal = find(window, "Forma sacrifice dialog", lambda role, name: role == "dialog" and name == "Forma")
    for label in ("En stock", "Nécessaire", "Manquant"):
        visible_content(modal, label)
    button(modal, "Fermer")

    if "WFHELPER_SMOKE_WIKI_URL" in os.environ:
        verify_sacrifice_wiki(window)
    choose_syndicate_rank(window, "Cephalon Suda")
    shared_syndicate_costs(window)


def verify_wiki_destination(modal, action, item):
    destination = Path(os.environ["WFHELPER_SMOKE_WIKI_URL"])
    destination.unlink(missing_ok=True)
    expected = f"https://wiki.warframe.com/w/Special:Search?search={item}\n"
    button(modal, action)
    actual = None
    for _ in range(40):
        if destination.exists() and destination.stat().st_size:
            actual = destination.read_text(encoding="utf-8")
            break
        time.sleep(0.25)
    if actual != expected:
        raise RuntimeError(f"The installed sacrifice opened {actual!r}; expected {expected!r}.")


def verify_sacrifice_wiki(window):
    choose_syndicate_rank(window, "Cephalon Suda", 3)
    title = "Catalyseur Orokin"
    button(window, f"{title} · fiche de sacrifice")
    modal = find(window, f"{title} sacrifice dialog", lambda role, name: role == "dialog" and name == title)
    verify_wiki_destination(modal, "Ouvrir sur le Wiki", "Orokin%20Catalyst")
    print("Verified the installed Catalyseur Orokin sacrifice opened its canonical Wiki destination.")
    button(modal, "Fermer")


desktop = pyatspi.Registry.getDesktop(0)
window = find(
    desktop, "WFHelper Rust window",
    lambda role, name: role in {"frame", "window"} and name == "WFHelper Rust",
)
mode = sys.argv[1]
if mode in {"signed-catalog", "signed-catalog-offline"}:
    button(window, "Réglages")
    includes_content(window, "Catalogue en cache")
    cache = Path(os.environ["XDG_CACHE_HOME"]) / "lab.kepos.wfhelper/catalog/catalog-v1.cache"
    with cache.open("rb") as stream:
        tag = stream.readline(100).strip()
        manifest = stream.readline(320).strip()
    assert manifest.startswith(b"wfhelper-catalog-v1:") and tag.strip(b'"') == manifest.split(b":")[4]
    saved = cache.with_suffix(".first-tag")
    if mode == "signed-catalog":
        saved.write_bytes(tag)
    else:
        includes_content(window, "Mise à jour indisponible")
        assert saved.read_bytes() == tag
        # A stock row alone could come from the inventory. Only the cached
        # reward table can connect a Voruna search to the new Axi C13.
        button(window, "Reliques")
        includes_content(window, "Planificateur de reliques")
        search_text(window, "Recherche", "videfictif")
        includes_content(window, "Aucune relique pour ces filtres")
        search_text(window, "Recherche", "Voruna")
        find(window, "cached Axi C13 reward", lambda role, name:
             role in DIALOG_TRIGGER_ROLES and name == "Détails · Axi C13")
        find(window, "three intact relics in inventory", lambda role, name:
             role in BUTTON_ROLES and name == "Intacte, 3 en stock")
        print("Verified offline Axi C13 reward search and intact stock.")
    print(f"Verified {mode} with the installed client.")
    sys.exit(0)

if mode in {"mission-archive", "mission-archive-restart"}:
    if mode == "mission-archive":
        button(window, "Continuer sans inventaire")
    button(window, "Missions")
    archive = Path(os.environ["XDG_CONFIG_HOME"]) / "lab.kepos.wfhelper" / "observed-missions.json"
    if mode == "mission-archive":
        journal = Path(os.environ["XDG_CONFIG_HOME"]) / "mission-fixture.log"
        journal.write_text(
            "0.000 Sys [Diag]: Current time: Fri Jul 04 10:34:56 2026 "
            "[UTC: Fri Jul 04 10:34:56 2026]\n"
            "1.000 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n"
            "2.000 Sys [Info]: EOM missionLocationUnlocked=1",
            encoding="ascii",
        )
        button(window, "Suivre un journal…")
        chooser = find(desktop, "the native mission log chooser",
                       lambda role, name: role in {"dialog", "file chooser", "frame"}
                       and name == "Choisir le journal Warframe à suivre")
        chooser.queryComponent().grabFocus()
        # The key subcommand consumes subsequent arguments as keys. Send the
        # location shortcut and literal path as separate commands.
        subprocess.run(["xdotool", "key", "--clearmodifiers", "ctrl+l"], check=True, timeout=5)
        location_layer = find(chooser, "the native file location layer",
                              lambda _, name: name == "Location Layer", timeout=5)
        location = find(location_layer, "the native file location entry",
                        lambda role, _: role in {"text", "entry"}, timeout=5)
        if not location.queryComponent().grabFocus():
            raise RuntimeError("Could not focus the native mission file location entry.")
        if not location.queryEditableText().setTextContents(str(journal)):
            raise RuntimeError("Could not set the mission file path in the native chooser.")
        if location.queryText().getText(0, -1) != str(journal):
            raise RuntimeError("The mission chooser did not contain the expected file path.")
        open_file = find(chooser, "the native file confirmation button", lambda role, name:
                         role in BUTTON_ROLES and name in {"Open", "Ouvrir"}, enabled=True)
        activate_button(open_file, "Open")
        deadline = time.monotonic() + 8
        while any(name == "Choisir le journal Warframe à suivre" and role in {"dialog", "file chooser", "frame"}
                  for _, role, name in descendants(desktop)):
            if time.monotonic() >= deadline:
                raise RuntimeError("The native mission file chooser did not close after confirmation.")
            time.sleep(0.1)
        includes_content(window, "Fin absente du journal")
        checkbox = find(window, "mission archive opt-in",
                        lambda role, name: role == "check box"
                        and name == "Archiver les fins datées du journal suivi", enabled=True)
        if checkbox.getState().contains(pyatspi.STATE_CHECKED):
            raise RuntimeError("Archive consent must be off for a newly chosen journal.")
        click(checkbox, "mission archive opt-in")
        includes_content(window, "0 ajoutées")
        assert not archive.exists(), "A partial journal line created a durable archive."
        with journal.open("a", encoding="ascii") as output:
            output.write("\n")
        includes_content(window, "1 ajoutées")
        with journal.open("a", encoding="ascii") as output:
            output.write("2.000 Sys [Info]: EOM missionLocationUnlocked=1\n")

    disclosure = find(window, "local mission archive disclosure",
                      lambda _, name: name == "Historique local des fins de mission")
    click(disclosure, "Historique local des fins de mission")
    button(window, "Afficher l’historique local")
    includes_content(window, "1 fin de mission enregistrée")
    rows = json.loads(archive.read_text(encoding="utf-8"))["missions"]
    assert len(rows) == 1 and rows[0]["kind"] == "MT_CAPTURE"
    assert rows[0]["ended_at"] - rows[0]["started_at"] == 1000
    print(f"Verified the dated local mission and exact duration ({mode}).")
    sys.exit(0)

if mode in {"syndicate-offline-parent", "syndicate-baro-expiry"}:
    button(window, "Syndicats")
    if mode == "syndicate-baro-expiry":
        choose_syndicate_rank(window, "Arbiters of Hexis")
        button(window, "Forma · fiche de sacrifice")
        modal = find(window, "Forma sacrifice dialog", lambda role, name: role == "dialog" and name == "Forma")
        summary = find(modal, "Baro history disclosure", lambda _, name: name == "Historique chez Baro")
        click(summary, "Historique chez Baro")
        includes_content(modal, "En vente chez Baro · offre observée pendant la visite active")
        seen = includes_content(modal, "Dernière apparition enregistrée")
        # WebKit may return the whole dialog. Keep just the dated history line.
        previous = next(line.strip() for line in (seen.name or seen.queryText().getText(0, -1)).splitlines()
                        if line.strip().startswith("Dernière apparition enregistrée · "))
        assert previous.removeprefix("Dernière apparition enregistrée · ").strip()
        deadline = time.monotonic() + 40
        while time.monotonic() < deadline:
            if not any("En vente chez Baro ·" in label for _, _, label in descendants(modal) if label):
                includes_content(modal, " ".join(previous.split()))
                print("Verified that the Forma sale expired while the last Baro appearance remained visible.")
                sys.exit(0)
            time.sleep(0.25)
        raise RuntimeError("The installed Forma sacrifice kept the active sale after the Baro visit expired.")
    choose_syndicate_rank(window, "Entrati", 2)
    blade = "Schéma · Keratinos - Lames"
    button(window, f"{blade} · fiche de sacrifice")
    modal = find(window, "Keratinos blade sacrifice dialog",
                 lambda role, name: role == "dialog" and name == blade)
    button(modal, "Objet parent · Keratinos")
    visible_content(modal, "Keratinos")
    verify_wiki_destination(modal, "Ouvrir cet objet sur le Wiki", "Keratinos")
    button(modal, "Revenir à la fiche précédente")
    visible_content(modal, blade)
    button(modal, "Fermer")
    print("Verified the exact Keratinos parent with the external sources unavailable.")
    sys.exit(0)

if mode in {"mastery-collection", "mastery-collection-restart"}:
    button(window, "Maîtrise")
    button(window, "Collection")

    if mode == "mastery-collection":
        activate_button(find(window, "the Missing collection filter", lambda role, name:
                             role in BUTTON_ROLES and name == "Manquants"), "Manquants")

    # Use the table to inspect all rendered status cells without relying on
    # WebKitGTK exposing offscreen items from the virtualized card layout.
    button(window, "Personnaliser les filtres")
    button(window, "Tableau")
    table = find(window, "mastery collection table", lambda role, name:
                 role == "table" and name == "Collection de maîtrise")
    includes_content(table, "Manquant")
    tracked = {"Maîtrisé", "Historique", "Possédé", "Non suivi", "À dorer"}
    assert not any(name and name.split(" · ", 1)[0].strip() in tracked
                   for _, role, name in descendants(table) if role not in BUTTON_ROLES), mode
    print(f"Verified the confirmed missing equipment filter ({mode}).")
    sys.exit(0)

if mode in {"mastery-offline-prices", "mastery-stale-prices", "mastery-no-prices"}:
    button(window, "Maîtrise")
    button(window, "Feuille de route")
    button(window, "Platine")
    includes_content(window, "Équipements à compléter en platine")
    expected = ("Pièces manquantes" if mode == "mastery-offline-prices"
                else "Estimation indisponible")
    search_text(window, "Recherche", "Rhino Prime")
    target = find(window, "Rhino Prime Roadmap card action", lambda role, name:
                  role in DIALOG_TRIGGER_ROLES and name == "Rhino Prime", enabled=True)
    card = target.parent
    while card is not None and card != window and card.name != "Rhino Prime":
        card = card.parent
    if card is None or card == window:
        raise RuntimeError("The quote action could not be scoped to the labelled Rhino Prime card.")
    includes_content(card, expected)
    includes_content(card, "6 000 XP")
    if mode == "mastery-offline-prices":
        includes_content(card, "343 XP/p")
    modal = open_item_dialog(window, "Rhino Prime")
    details = find(modal, "the Rhino Prime price details", lambda _, name: name == "Prix des pièces")
    click(details, "Prix des pièces")
    labels = [" ".join(label.split()) for _, _, label in descendants(modal) if label]
    part = "17,5 platines par pièce" if mode == "mastery-offline-prices" else "À coter"
    rows = [" ".join(label for _, _, label in descendants(row) if label)
            for row, role, _ in descendants(modal) if role == "list item"]
    assert any("Neuroptiques" in label and part in label for label in labels + rows), labels
    assert not any("Ensemble complet ·" in label for label in labels), labels
    if mode != "mastery-offline-prices":
        assert not any("platines par pièce" in label for label in labels), labels
    print(f"Verified the Rhino Prime missing-part estimate ({mode}).")
    sys.exit(0)

if mode == "foundry-set":
    verify_foundry_set(window, Path(os.environ["XDG_DATA_HOME"]) / "foundry-inventory.json")
    sys.exit(0)

if mode in {"upgrade-before", "upgrade-baseline-restart", "upgrade-after"}:
    modern_layout = mode == "upgrade-after" or os.environ.get("WFHELPER_UPGRADE_FROM") in {"0.1.5", "0.1.6"}
    if mode == "upgrade-before":
        skip_inventory = find(window, "the baseline no-inventory button",
                              lambda role, name: role in BUTTON_ROLES and name == "Continuer sans inventaire",
                              enabled=True)
        activate_button(skip_inventory, "Continuer sans inventaire")
    button(window, "Réglages")
    if modern_layout:
        button(window, "Apparence")
    scale = find(window, "text scale slider",
                 lambda role, name: role == "slider" and name == "Taille du texte",
                 enabled=True)
    if mode == "upgrade-before":
        if not scale.queryComponent().grabFocus():
            raise RuntimeError("Could not focus the text scale slider.")
        subprocess.run(["xdotool", "key", "End"], check=True, timeout=5)
    deadline = time.monotonic() + 5
    while scale.queryValue().currentValue != scale.queryValue().maximumValue:
        if time.monotonic() >= deadline:
            raise RuntimeError(f"The text scale did not retain the chosen value ({mode}).")
        time.sleep(0.1)
    syndicates = find(window, "Syndicats navigation control", lambda role, name:
                      role in BUTTON_ROLES and name == "Syndicats", enabled=True)
    activate_button(syndicates, "Syndicats")
    find(window, "persisted no-inventory guidance",
         lambda _, name: bool(name) and "Charge un inventaire depuis Réglages" in name)
    print(f"Verified the no-inventory preference and chosen text scale ({mode}).")

    mastery = find(window, "Maîtrise navigation control", lambda role, name:
                   role in BUTTON_ROLES and name == "Maîtrise", enabled=True)
    activate_button(mastery, "Maîtrise")
    if mode == "upgrade-before":
        incarnon = find(window, "Incarnon tab", lambda role, name:
                        role in BUTTON_ROLES and name == "Incarnon", enabled=True)
        activate_button(incarnon, "Incarnon")
    visible_content(window, "État des armes Incarnon" if modern_layout else "Armes Incarnon")
    print(f"Verified the selected Incarnon tab ({mode}).")
    if mode == "upgrade-after":
        verify_upgraded_trade_ledger(window)
    sys.exit(0)

if mode == "world-workspace-restart":
    cycles = find(desktop, "automatically restored planet cycles window",
                  lambda role, name: role in {"frame", "window"}
                  and name == "WFHelper Rust · Cycles planétaires")
    visible_content(cycles, "Cycles planétaires")
    print("Verified the selected World workspace after restarting with the same profile.")
    sys.exit(0)

if mode == "syndicate-restart":
    button(window, "Syndicats")
    shared_syndicate_costs(window)
    button(window, "Effacer les objectifs")
    visible_content(window, "Aucun objectif de rang sélectionné.")
    print("Verified both Syndicate goals after restarting with the same profile.")
    sys.exit(0)

if mode == "aleca-inventory":
    button(window, "Réglages")
    tabs = find(window, "settings tabs", lambda _, name: name == "Rubriques des réglages")
    button(tabs, "Général")
    source = find(window, "advanced source", lambda _, name: name == "Source d’inventaire et imports avancés")
    click(source, "Source d’inventaire et imports avancés")
    visible_content(window, "Cache local AlecaFrame")
    visible_content(window, "Inventaire chargé")
    button(window, "Syndicats")
    visible_content(window, "Ostron")
    print("Verified a synthetic AlecaFrame cache in the installed app.")
    sys.exit(0)

if mode == "world-notification":
    button(window, "Continuer sans inventaire")
    button(window, "Monde")
    button(window, "Autres vues")
    button(window, "Fissures")
    heading = find(window, "rotation alert settings", lambda _, name: name == "Alertes de rotation")
    click(heading, "Alertes de rotation")
    baro = find(window, "Baro reminder checkbox", lambda role, name: role == "check box" and name == "Départ de Baro")
    click(baro, "Départ de Baro")
    button(window, "Syndicats")
    sys.exit(0)

if mode == "world-notification-history":
    button(window, "Historique des notifications")
    visible_content(window, "Départ de Baro Ki’Teer")
    includes_content(window, "Relais test CI Monde")
    button(window, "Tout effacer")
    visible_content(window, "Aucune notification")
    button(window, "Fermer")
    sys.exit(0)

if mode == "world-baro-wiki":
    button(window, "Monde")
    button(window, "Ouvrir Monde en fenêtre")
    detached = find(desktop, "detached World window",
                    lambda role, name: role in {"frame", "window"} and name == "WFHelper Rust · Monde")
    button(detached, "Baro")
    button(detached, "Rubedo")
    button(detached, "Wiki")
    visible_content(window, "Tables de butin")
    visible_content(window, "Rubedo")
    find(window, "the Rubedo drop source",
         lambda role, name: role in BUTTON_ROLES and name == "Détail de Baro CI Rubedo (Earth)")
    includes_content(window, "1 résultat · Rubedo")
    assert not any(name and "Baro CI Rubico" in name for _, _, name in descendants(window))
    print("Verified that the detached World Baro offer opened Rubedo in the main Wiki.")
    sys.exit(0)

if mode == "world-darvo-fallback":
    scenario = Path(sys.argv[2]) / "darvo-mode"
    button(window, "Monde")
    button(window, "Autres vues")
    button(window, "Vendeurs")

    def refresh_darvo():
        control = find(window, "World refresh control",
                       lambda role, name: role in BUTTON_ROLES and name == "Actualiser", enabled=True)
        # Successive refreshes target the same button. Activate it without waiting for pointer movement.
        activate_button(control, "Actualiser")

    scenario.write_text("braton", encoding="ascii")
    refresh_darvo()
    includes_content(window, "Données partielles de Digital Extremes")
    visible_content(window, "Braton")
    includes_content(window, "50 platinum")
    includes_content(window, "750 en stock")

    scenario.write_text("unavailable", encoding="ascii")
    refresh_darvo()
    includes_content(window, "Dernier relevé conservé")
    visible_content(window, "Braton")

    scenario.write_text("trinity", encoding="ascii")
    refresh_darvo()
    visible_content(window, "Trinity")
    includes_content(window, "75 platinum")
    labels = [label for _, _, label in descendants(window)]
    assert "Braton" not in labels
    assert not any(label and "Dernier relevé conservé" in label for label in labels)
    scenario.unlink()
    print("Verified the raw Darvo fallback, retained last offer, and expiry on refresh.")
    sys.exit(0)

if mode == "mastery-cached-codex":
    button(window, "Maîtrise")
    button(window, "Codex")
    includes_content(window, "Profil Warframe consulté · 2 relevés")
    includes_content(window, "Copie locale")
    click(find(window, "Codex sources disclosure", lambda _, name: name == "Sources et profil du Codex"),
          "Sources et profil du Codex")
    button(window, "Revenir à l’inventaire")
    cache = Path(os.environ["XDG_CONFIG_HOME"]) / "lab.kepos.wfhelper" / "codex-bound-scans.json"
    if cache.exists():
        raise RuntimeError("The offline Codex report remains on disk after being cleared.")
    print("Verified the installed Codex cache restored without a network request and cleared from disk.")
    sys.exit(0)

if mode == "mastery-producer-codex":
    button(window, "Maîtrise")
    button(window, "Codex")
    click(find(window, "Codex sources disclosure", lambda _, name: name == "Sources et profil du Codex"),
          "Sources et profil du Codex")
    summary = find(window, "manual Codex profile disclosure", lambda _, name:
                   name == "Actualisation manuelle depuis Warframe · Expérimental")
    click(summary, "Actualisation manuelle depuis Warframe")
    button(window, "Consulter le profil associé à l’inventaire")
    includes_content(window, "Profil Warframe consulté · 2 relevés")
    print("Verified the installed Codex read the game profile from the producer sidecar.")
    sys.exit(0)

if mode in {"mastery-online-codex", "mastery-link-codex"}:
    button(window, "Maîtrise")
    button(window, "Codex")
    click(find(window, "Codex sources disclosure", lambda _, name: name == "Sources et profil du Codex"),
          "Sources et profil du Codex")
    summary = find(window, "manual Codex profile disclosure", lambda _, name:
                   name == "Actualisation manuelle depuis Warframe · Expérimental")
    click(summary, "Actualisation manuelle depuis Warframe")
    submit = find(window, "manual Codex profile submit", lambda role, name:
                  role in BUTTON_ROLES and name == "Consulter mon profil", enabled=True)
    profile = next((node for node, role, _ in descendants(submit.parent)
                    if role in {"password text", "protected text"}), None)
    if profile is None or not profile.queryComponent().grabFocus():
        if not submit.queryComponent().grabFocus():
            raise RuntimeError("Could not focus the Codex profile form.")
        subprocess.run(["xdotool", "key", "shift+Tab"], check=True, timeout=5)
    deadline = time.monotonic() + 5
    while not any(node.getState().contains(pyatspi.STATE_FOCUSED)
                  for node, role, _ in descendants(submit.parent)
                  if role in {"password text", "protected text", "text", "entry"}):
        if time.monotonic() >= deadline:
            raise RuntimeError("The Codex profile input did not receive focus.")
        time.sleep(0.1)
    subprocess.run(["xdotool", "type", "--clearmodifiers", "0123456789abcdef01234567"], check=True, timeout=5)
    subprocess.run(["xdotool", "key", "Return"], check=True, timeout=5)
    try:
        includes_content(window, "Profil Warframe consulté · 2 relevés")
    except RuntimeError as error:
        alerts = [name for _, role, name in descendants(window) if role == "alert" and name]
        raise RuntimeError(f"Codex did not display the fixture. Visible alerts: {alerts}") from error
    refresh = find(window, "Codex refresh button", lambda role, name:
                   role in BUTTON_ROLES and name.startswith("Nouvelle requête dans "))
    if refresh.getState().contains(pyatspi.STATE_SENSITIVE):
        raise RuntimeError("The Codex refresh is available during the cooldown.")
    includes_content(window, "Profil Warframe consulté · 2 relevés")
    if mode == "mastery-link-codex":
        button(window, "Associer ce profil à l’inventaire")
        link = Path(os.environ["XDG_CONFIG_HOME"]) / "lab.kepos.wfhelper" / "codex-inventory-link.json"
        deadline = time.monotonic() + 10
        while not link.is_file():
            if time.monotonic() >= deadline:
                raise RuntimeError("The Codex inventory association was not saved.")
            time.sleep(0.25)
        print("Verified the installed Codex associated a profile with an inventory without an account marker.")
        sys.exit(0)
    button(window, "Revenir à l’inventaire")
    deadline = time.monotonic() + 10
    while any(name and "Profil Warframe consulté" in name for _, _, name in descendants(window)):
        if time.monotonic() >= deadline:
            raise RuntimeError("The Codex kept showing the online profile after returning to inventory.")
        time.sleep(0.25)
    print("Verified the synthetic Codex network response and the return to local inventory.")
    sys.exit(0)

if mode == "without-inventory":
    button(window, "Continuer sans inventaire")
    verify_sidebar_modes(window)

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
button(window, "Codex")
visible_content(window, "Catalogue du Codex")
fragments = find(window, "the Codex Fragments filter", lambda role, name:
                 role in BUTTON_ROLES and name == "Fragments", enabled=True)
click(fragments, "Fragments")
includes_content(window, "entrées complètes sur")
detail = open_item_dialog(window, "Archaic Weapons")
fragment_progress = "2 scans / 5 requis" if mode == "with-inventory" else "Scans inconnus / 5 requis"
includes_content(detail, fragment_progress)
close_item_dialog(window, detail)
detail = open_item_dialog(window, "Archwing")
includes_content(detail, "Scans inconnus / 4 requis")
close_item_dialog(window, detail)

button(window, "Incarnon")
visible_content(window, "État des armes Incarnon")
if mode == "with-inventory":
    button(window, "Déverrouillés")
find(window, "native Incarnon section with its count", lambda role, name:
     bool(name) and name.casefold().startswith("armes incarnon natives ("))
detail = incarnon_detail(window, "Laetum")
if mode == "with-inventory":
    includes_content(detail, "Évolution 4 / 5")
    includes_content(detail, "Arme possédée")
else:
    includes_content(detail, "Possession inconnue")
close_item_dialog(window, detail)

button(window, "Monde")
visible_content(window, "Monde")
button(window, "Autres vues")
button(window, "Cycles")
button(window, "Ouvrir en fenêtre")
cycles = find(desktop, "detached planet cycles window",
              lambda role, name: role in {"frame", "window"}
              and name == "WFHelper Rust · Cycles planétaires")
visible_content(cycles, "Cycles planétaires")
print(f"Verified Syndicates, World and Mastery in the installed app ({mode}).")
