"""Project public Varzia pack contents, independent of the current vendor stock.

The client retains its bundled records for IDs missing from Public Export Plus,
including the separately verified official packs. A known cosmetics-only pack
has an empty list of gear, unlike an absent pack whose contents are unknown.
"""
import re

PEP_FILES = ["ExportBundles.json"]
PACK_PREFIX = "/Lotus/Types/StoreItems/Packages/MegaPrimeVault/"
LOTUS_PATH = re.compile(r"/Lotus/[A-Za-z0-9_/.]+")
GEAR = re.compile(r"/Lotus/(?:StoreItems/)?(?:Powersuits|Weapons|Types/Sentinels)/.")


def _lotus_path(value):
    return (isinstance(value, str) and LOTUS_PATH.fullmatch(value)
            and all(part not in ("", ".", "..") for part in value[1:].split("/")))


def generate(pep: dict) -> dict:
    """Mirror generate-varzia-bundles.mjs without guessing from display names."""
    packs = {}
    for uid, bundle in pep["ExportBundles.json"].items():
        if not uid.startswith(PACK_PREFIX) or not _lotus_path(uid):
            continue
        if not isinstance(bundle, dict) or not isinstance(bundle.get("components"), list):
            raise ValueError("invalid Prime Resurgence pack")
        pack = {}
        if _lotus_path(bundle.get("icon")):
            pack["icon"] = bundle["icon"]
        gear = []
        for component in bundle["components"]:
            name = component.get("typeName")
            quantity = component.get("purchaseQuantity")
            if (_lotus_path(name) and GEAR.match(name)
                    and type(quantity) is int and 0 < quantity <= 2**53 - 1):
                gear.append({"typeName": name, "purchaseQuantity": quantity})
        pack["components"] = gear
        packs[uid] = pack
    if not packs:
        raise ValueError("no Prime Resurgence packs")
    return packs
