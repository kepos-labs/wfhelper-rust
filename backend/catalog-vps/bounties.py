"""Project the same exact bounty keys as the two Rust desktop generators."""
import json
import re
from urllib.request import Request, urlopen

PEP_FILES = ["ExportChallenges.json", "ExportRegions.json", "dict.fr.json", "dict.en.json"]
FAMILIES = {
    "cetusBountyRewards": "Cetus Bounty",
    "solarisBountyRewards": "Orb Vallis Bounty",
    "deimosRewards": "Cambion Drift Bounty",
    "zarimanRewards": "Zariman Bounty",
    "entratiLabRewards": "Entrati Lab Bounty",
    "hexRewards": "WF1999 Bounty",
}
DROPS_URL = "https://drops.warframestat.us/data/all.json"
LIMIT = 32 * 1024**2


def fetch_drops():
    """Only keep the six families needed here. Callers may pass an existing all.json."""
    request = Request(DROPS_URL, headers={
        "User-Agent": "WFHelper-Rust/Catalog (+https://github.com/kepos-labs/wfhelper-rust)",
        "Accept": "application/json",
    })
    with urlopen(request, timeout=25) as response:
        payload = response.read(LIMIT + 1)
    if len(payload) > LIMIT:
        raise ValueError("oversized drop tables")
    source = json.loads(payload)
    return {family: source[family] for family in FAMILIES}


def objectives(pep):
    french = pep["dict.fr.json"]
    labels = {}
    for uid, row in pep["ExportChallenges.json"].items():
        if not re.match(r"/Lotus/Types/Challenges/(Zariman|EntratiLab|Vania)/", uid):
            continue
        description = french.get(row.get("description"))
        if not description:
            continue
        text = re.sub(r"\|OPEN_COLOR\|(.*?)\|CLOSE_COLOR\|", r"\1 · ", description, flags=re.S)
        text = " ".join(text.split())
        if "|COUNT|" in text:
            count = row.get("requiredCount")
            if type(count) is not int or not 0 < count < 2**53:
                continue
            text = text.replace("|COUNT|", str(count))
        # Rust resolves |ALLY| from the live Oracle mission, not this catalogue.
        if text:
            labels[uid] = text
    return dict(sorted(labels.items()))


def oracle_nodes(pep):
    english = pep["dict.en.json"]
    nodes = {}
    for uid, region in pep["ExportRegions.json"].items():
        name = english.get(region.get("name"))
        if not name or not re.fullmatch(r"SolNode[0-9]+", uid):
            continue
        system = english.get(region.get("systemName"))
        if system == "Deimos" and re.fullmatch(r"SolNode(?:71[5-9]|72[01])", uid):
            nodes[uid] = ["EntratiLabSyndicate", name]
        elif system in ("Zariman", "Höllvania") and region.get("missionType") != "MT_HUB":
            nodes[uid] = ["ZarimanSyndicate" if system == "Zariman" else "HexSyndicate", name]
    return nodes


def reward(row):
    stage, name, chance, rarity = (row.get(k) for k in ("stage", "itemName", "chance", "rarity"))
    if (not isinstance(name, str) or not name.strip()
            or type(chance) not in (int, float) or not 0 <= chance <= 100
            or any(v is not None and not isinstance(v, str) for v in (stage, rarity))):
        raise ValueError("invalid bounty reward")
    return [stage, name, chance, rarity]


def stages(drops):
    tables = {}
    for family, suffix in FAMILIES.items():
        before = len(tables)
        for row in drops[family]:
            match = re.fullmatch(r"Level\s+([0-9]+) - ([0-9]+) (.+)", row["bountyLevel"])
            if not match:
                continue
            vault = family == "deimosRewards" and match[3] == "Isolation Vault"
            if not vault and match[3] != suffix:
                continue
            # The Hex mirror advertises levels ten below the live Oracle tiers.
            offset = 10 if family == "hexRewards" else 0
            low, high = int(match[1]) + offset, int(match[2]) + offset
            if high < low:
                raise ValueError("invalid bounty levels")
            for rotation in "ABC":
                rows = row["rewards"].get(rotation)
                if rows is None or rows == []:
                    continue
                key = f"{'vault' if vault else family}:{low}:{high}:{rotation}"
                if key in tables or not isinstance(rows, list):
                    raise ValueError("invalid or duplicate bounty table " + key)
                tables[key] = [reward(entry) for entry in rows]
        if len(tables) == before:
            raise ValueError("missing bounty family " + family)
    return tables


def generate(pep, drops=None):
    tables = stages(drops) if drops is not None else {}
    tables["oracleNodes"] = oracle_nodes(pep)
    return {"objectives": objectives(pep), "stages": tables}
