"""WFCD + Public Export Plus joins matching the desktop item_catalog generators.

Only return upstream definitions. The client owns special mastery eligibility
rules and manual market-set overrides, including synthetic IDs.
"""
import re
from collections import defaultdict

SET_GROUPS = ("Warframes", "Primary", "Secondary", "Melee", "Archwing", "Arch-Gun",
              "Arch-Melee", "Sentinels", "SentinelWeapons")
EQUIPMENT = (*SET_GROUPS, "Pets")
STATUS_GROUPS = (*EQUIPMENT, "Railjack", "Misc", "Gear")
WFCD_FILES = [f"data/json/{group}.json" for group in (*STATUS_GROUPS, "Skins", "Components")]
PEP_FILES = [f"Export{group}.json" for group in
             ("Weapons", "Warframes", "Sentinels", "RailjackWeapons", "Gear", "Customs", "Resources")]

FOUNDRY = {
    "Warframes": "Warframe", "Primary": "Primary", "Secondary": "Secondary", "Melee": "Melee",
    "Archwing": "Archwing", "Arch-Gun": "Archwing", "Arch-Melee": "Archwing",
    "Sentinels": "Companion", "SentinelWeapons": "Companion", "Pets": "Companion",
    "Gear": "Gear", "Skins": "Appearance",
}
SLOTS = {
    "Suits": "Warframe", "MechSuits": "Warframe", "LongGuns": "Primary", "Pistols": "Secondary",
    "Melee": "Melee", "SpaceSuits": "Archwing", "SpaceGuns": "Archwing", "SpaceMelee": "Archwing",
    "Sentinels": "Companion", "SentinelWeapons": "Companion", "KubrowPets": "Companion",
    "MoaPets": "Modular", "OperatorAmps": "Modular",
}
MODULAR = re.compile(r"/(?:kdrives|zaws|kitguns|hoverboard|moapets|operatoramplifiers?|"
                     r"(?:infkitgun|modularmelee|sumodular)[a-z0-9]*)/", re.I)
PET = re.compile(r"/(?:pets|zanukapets|creaturepets|catbrowpets|kubrowpets|sentinels)/", re.I)
IMAGE = re.compile(r"[A-Za-z0-9_-][A-Za-z0-9._-]{0,175}\.png")


def exceptional(uid):
    # A modular component may otherwise look like a pistol in the public export.
    if MODULAR.search(uid):
        return "Modular"
    if PET.search(uid):
        return "Companion"


def unique(index, uid):
    choices = index.get(uid)
    if choices and len(choices) == 1:
        return next(iter(choices))


def set_parts(row, tradable, recipes):
    parts = {}
    for part in row.get("components") or []:
        path = part.get("uniqueName") or ""
        if "/Types/Recipes/" not in path or re.search(r"/(MiscItems|Research)/", path, re.I):
            continue
        aliases = {path, re.sub("Blueprint$", "Component", path),
                   re.sub("Component$", "Blueprint", path), path + "Blueprint"}
        matches = tradable.intersection(aliases)
        if len(matches) != 1:
            if row.get("isPrime"):
                raise ValueError(f"unresolved Prime component: {path}")
            continue
        component = matches.pop()
        blueprint = re.sub("Component$", "Blueprint", component)
        uid = blueprint if recipes.get(blueprint, {}).get("resultType") == component else component
        count = part.get("itemCount")
        if type(count) is not int or count < 1:
            raise ValueError(f"invalid component quantity: {path}")
        parts[uid] = parts.get(uid, 0) + count
    return [[uid, count] for uid, count in parts.items()]


def mastery_requirements(row, recipes, known):
    """Count built pieces. A main blueprint never contributes its own output."""
    parts = {}
    for part in row.get("components") or []:
        uid = part.get("uniqueName") or ""
        if (not uid.startswith("/Lotus/") or uid == row["uniqueName"]
                or re.search(r"/(MiscItems|Research)/", uid, re.I)):
            continue
        product = recipes.get(uid, {}).get("resultType", uid)
        if product == row["uniqueName"] or product not in known or product.lower().endswith("blueprint"):
            continue
        count = part.get("itemCount")
        if type(count) is int and count > 0:
            parts[product] = max(parts.get(product, 0), count)
    return [[uid, count] for uid, count in parts.items()]


def generate(wfcd, pep, recipes):
    native, direct, parents, projected = (defaultdict(set) for _ in range(4))
    caps = {}
    for file in PEP_FILES:
        fallback = {"ExportGear.json": "Gear", "ExportCustoms.json": "Appearance"}.get(file)
        for uid, row in pep[file].items():
            if not uid.startswith("/Lotus/"):
                continue
            if file in ("ExportWeapons.json", "ExportWarframes.json", "ExportSentinels.json",
                        "ExportRailjackWeapons.json"):
                level = row.get("maxLevelCap")
                caps[uid] = level if type(level) is int and level > 30 else 30
            if file != "ExportRailjackWeapons.json":
                category = SLOTS.get(row.get("productCategory"), fallback)
                if category:
                    native[uid].add(category)

    tradable = {r["uniqueName"] for r in wfcd["data/json/Components.json"] if r.get("tradable") is True}
    masterable, prime, other = set(), {}, {}
    for group in FOUNDRY:
        for row in wfcd[f"data/json/{group}.json"]:
            uid = row["uniqueName"]
            if not uid.startswith("/Lotus/"):
                continue
            direct[uid].add(FOUNDRY[group])
            for part in row.get("components") or []:
                key = part.get("uniqueName") or ""
                if key.startswith("/Lotus/Types/Recipes/"):
                    parents[key].add(FOUNDRY[group])
            if group in EQUIPMENT and row.get("masterable") is True:
                masterable.add(uid)
            if group in SET_GROUPS:
                parts = set_parts(row, tradable, recipes)
                if len(parts) >= 2:
                    target = prime if row.get("isPrime") else other
                    target[uid] = [uid, group, parts]

    images = {}
    for file in WFCD_FILES:
        for row in wfcd[file]:
            uid, image = row["uniqueName"], row.get("imageName")
            if uid.startswith("/Lotus/") and isinstance(image, str) and IMAGE.fullmatch(image):
                images.setdefault(uid, image)

    status, requirements = {}, {}
    known = (masterable | {item["uniqueName"] for item in wfcd["data/json/Components.json"]}
             | {recipe["resultType"] for recipe in recipes.values()})
    eligible = masterable | prime.keys() | other.keys()
    for group in STATUS_GROUPS:
        xp = 200 if group in ("Warframes", "Archwing", "Sentinels", "Pets") else (
            100 if group in EQUIPMENT else None)
        for row in wfcd[f"data/json/{group}.json"]:
            uid = row["uniqueName"]
            if uid in masterable and uid not in prime and uid not in other:
                parts = mastery_requirements(row, recipes, known)
                if parts:
                    requirements[uid] = parts
            if uid not in eligible or type(row.get("isPrime")) is not bool:
                continue
            previous = status.get(uid, [None] * 5)
            vault, rank = row.get("vaulted"), row.get("masteryReq")
            status[uid] = [row["isPrime"], vault if type(vault) is bool else previous[1],
                           rank if type(rank) is int and rank >= 0 else previous[2],
                           caps.get(uid), xp or previous[4]]

    for uid, recipe in recipes.items():
        product = recipe["resultType"]
        category = (exceptional(product) or exceptional(uid) or unique(direct, product)
                    or unique(native, product) or unique(parents, product) or unique(parents, uid))
        if category and product.startswith("/Lotus/") and uid.startswith("/Lotus/"):
            projected[uid].add(category)
            projected[product].add(category)
    return {
        "masterable": sorted(masterable),
        "status": dict(sorted(status.items())),
        "images": dict(sorted(images.items())),
        "mastery_parts": [[uid, requirements[uid]] for uid in sorted(requirements)],
        "categories": {uid: unique(projected, uid) for uid in sorted(projected) if len(projected[uid]) == 1},
        "prime_sets": [prime[uid] for uid in sorted(prime)],
        "mastery_sets": [other[uid] for uid in sorted(other)],
    }
