"""Public standing ranks keyed by inventory tag, compatible with syndicateRanks.json.

Only emit rows verified against ExportSyndicates. The client keeps its compiled
entry for a missing tag. Never fill gaps inside an upstream row with compiled
costs, guesses from display names or zeroes.
"""

PEP_FILES = ["ExportSyndicates.json", "dict.en.json"]

# A tag and its daily pool must both be known before we can bind a remaining
# balance to the correct inventory field. Preserve the desktop table's order.
POOLS = {
    "ArbitersSyndicate": "NORMAL",
    "CephalonSudaSyndicate": "NORMAL",
    "NewLokaSyndicate": "NORMAL",
    "RedVeilSyndicate": "NORMAL",
    "SteelMeridianSyndicate": "NORMAL",
    "PerrinSyndicate": "NORMAL",
    "EntratiLabSyndicate": "CAVIA",
    "EntratiSyndicate": "ENTRATI",
    "NecraloidSyndicate": "NECRALOID",
    "CetusSyndicate": "CETUS",
    "SolarisSyndicate": "SOLARIS",
    "HexSyndicate": "HEX",
    "ZarimanSyndicate": "ZARIMAN",
    "QuillsSyndicate": "QUILLS",
    "VentKidsSyndicate": "VENTKIDS",
    "VoxSyndicate": "VOX",
    "ConclaveSyndicate": "PVP",
}


def _integer(value, minimum=0):
    if type(value) is not int or not minimum <= value <= 2**53 - 1:
        raise ValueError("invalid rank, standing or sacrifice amount")
    return value


def _name(value):
    if not isinstance(value, str) or not value.strip() or value.strip().startswith("/"):
        raise ValueError("unresolved syndicate label")
    return value.strip()


def _label(row, english):
    key = row.get("name")
    if not isinstance(key, str) or not key.startswith("/Lotus/Language/"):
        raise ValueError("invalid syndicate language key")
    return _name(english.get(key))


def _sacrifice(raw, items):
    if not isinstance(raw, dict) or not isinstance(raw.get("items"), list):
        raise ValueError("invalid syndicate sacrifice")
    credits = _integer(raw.get("credits"))
    costs = []
    for part in raw["items"]:
        uid = part.get("ItemType") if isinstance(part, dict) else None
        if not isinstance(uid, str) or not uid.startswith("/Lotus/") or not isinstance(items.get(uid), dict):
            raise ValueError("unknown sacrifice item")
        costs.append(dict(itemType=uid, count=_integer(part.get("ItemCount"), 1),
                          name=_name(items[uid].get("name"))))
    costs.sort(key=lambda cost: (cost["name"].casefold(), cost["itemType"]))
    return dict(credits=credits, items=costs)


def _titles(rows, pool, items, english):
    if not isinstance(rows, list) or not rows:
        raise ValueError("missing syndicate ranks")
    titles = []
    for row in rows:
        if not isinstance(row, dict):
            raise ValueError("invalid syndicate rank")
        title = dict(level=_integer(row.get("level"), -2), name=_label(row, english),
                     minStanding=_integer(row.get("minStanding"), -(2**53 - 1)),
                     maxStanding=_integer(row.get("maxStanding"), -(2**53 - 1)))
        if title["minStanding"] >= title["maxStanding"]:
            raise ValueError("invalid standing interval")
        # A missing sacrifice is meaningful only for the standing-only Ventkids.
        if pool != "VENTKIDS" or "sacrifice" in row:
            title["sacrifice"] = _sacrifice(row.get("sacrifice"), items)
        titles.append(title)

    titles.sort(key=lambda title: title["level"])
    # Rank zero is the implicit interval between -1 and 1. Accept new
    # contiguous ranks above the last verified level, never a truncated tail.
    negative = [-2, -1] if pool == "NORMAL" else []
    positive_count = len(titles) - len(negative)
    expected = negative + list(range(1, positive_count + 1))
    minimum = 3 if pool == "NECRALOID" else 5
    if positive_count < minimum or [t["level"] for t in titles] != expected:
        raise ValueError("incomplete or duplicate syndicate ranks")
    for previous, current in zip(titles, titles[1:]):
        gap = current["minStanding"] - previous["maxStanding"]
        if gap < 0 or (gap and current["level"] != 1):
            raise ValueError("discontinuous standing thresholds")
    return titles


def generate(pep: dict, items: dict, english: dict | None = None) -> dict:
    """Use the unfiltered English dictionary and the validated catalogue items."""
    rows = pep.get("ExportSyndicates.json")
    if english is None:
        english = pep.get("dict.en.json")
    if not isinstance(rows, dict) or not isinstance(english, dict) or not isinstance(items, dict):
        raise ValueError("missing public syndicate data")

    verified = {}
    for tag, pool in POOLS.items():
        if tag not in rows:
            continue
        row = rows[tag]
        uid = row.get("uniqueName") if isinstance(row, dict) else None
        if not isinstance(uid, str) or not uid.startswith("/Lotus/Syndicates/") or uid.rsplit("/", 1)[-1] != tag:
            raise ValueError(f"{tag}: mismatched syndicate identifier")
        if row.get("dailyLimitBin") != "STANDING_LIMIT_BIN_" + pool:
            raise ValueError(f"{tag}: unexpected daily pool")

        name = _label(row, english)
        kind = {"NORMAL": "normal", "PVP": "other"}.get(pool, "openWorld")
        page = "Vox Solaris (Syndicate)" if tag == "VoxSyndicate" else name
        field = "DailyAffiliation" + ("" if pool == "NORMAL" else pool.title())
        meta = dict(tag=tag, name=name, wikiPage=page, kind=kind, dailyBin=pool,
                    dailyField=field, titles=_titles(row.get("titles"), pool, items, english))
        if pool in ("NORMAL", "PVP") or "initiationSacrifice" in row:
            meta["initiation"] = _sacrifice(row.get("initiationSacrifice"), items)
        if pool == "NORMAL":
            factors = row.get("alignments")
            if not isinstance(factors, dict) or not factors:
                raise ValueError(f"{tag}: missing alignments")
            for other, factor in factors.items():
                if (other == tag or POOLS.get(other) != "NORMAL" or type(factor) not in (int, float)
                        or not -1 <= factor <= 1):
                    raise ValueError(f"{tag}: invalid alignment")
            meta["alignments"] = dict(factors)
        verified[tag] = meta

    if not verified:
        raise ValueError("no verified syndicate ranks")
    for tag, meta in verified.items():
        for other, factor in meta.get("alignments", {}).items():
            if other in verified and verified[other]["alignments"].get(tag) != factor:
                raise ValueError(f"{tag}: asymmetric alignment with {other}")
    return verified
