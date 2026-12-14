"""Read-only public catalog. Never unpack or execute npm package code."""
import gzip
import audit
import bounties
import signing
import syndicates
import equipment
import rotations
import hashlib
import json
import os
import re
import tarfile
import tempfile
import threading
import time
from base64 import b64encode
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.request import urlopen

ROOT = Path(os.environ.get("CATALOG_STATE", "state"))
LANGS = "en fr de es it ja ko pl pt ru tc th tr uk zh".split()
CATEGORIES = "Warframes Weapons Sentinels Resources Keys Gear Arcanes Upgrades Relics RailjackWeapons FusionBundles Drones".split()
LIMIT = 80 * 1024**2
GENERATOR = 4
REGISTRY = "https://registry.npmjs.org/"
PACKAGES = ["warframe-public-export-plus", "@wfcd/items"]


def metadata(name):
    with urlopen(REGISTRY + name.replace("/", "%2F") + "/latest", timeout=25) as response:
        info = json.loads(response.read(1024**2))
    if info["name"] != name or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", info["version"]):
        raise ValueError("unexpected npm metadata")
    return info


def read_files(info, wanted):
    name = info["name"]
    url = REGISTRY + name + "/-/" + name.split("/")[-1] + "-" + info["version"] + ".tgz"
    if info["dist"]["tarball"] != url:
        raise ValueError("unexpected package URL")
    with tempfile.TemporaryFile(dir=ROOT) as data, urlopen(url, timeout=60) as response:
        digest = hashlib.sha512()
        while chunk := response.read(1024**2):
            if data.tell() + len(chunk) > LIMIT:
                raise ValueError("oversized package")
            digest.update(chunk)
            data.write(chunk)
        if "sha512-" + b64encode(digest.digest()).decode() != info["dist"]["integrity"]:
            raise ValueError("bad package integrity")
        data.seek(0)
        pending = {"package/" + n for n in wanted}
        with tarfile.open(fileobj=data, mode="r|gz") as archive:
            for entry in archive:
                if entry.offset > 256 * 1024**2:
                    raise ValueError("oversized archive")
                if entry.name in pending:
                    if not entry.isfile() or not 0 < entry.size <= 48 * 1024**2:
                        raise ValueError("bad data member")
                    pending.remove(entry.name)
                    yield entry.name[8:], json.load(archive.extractfile(entry))
        if pending:
            raise ValueError("incomplete package " + str(sorted(pending)))


def keep(row, keys):
    return {key: row[key] for key in keys.split() if key in row}


def generate(pep, wfcd, stages):
    items, languages = {}, {}
    extra = {}
    recipes = {}
    extra_files = {"ExportCustoms.json", "ExportAbilities.json", "ExportVirtuals.json"}
    wanted = ["Export" + name + ".json" for name in CATEGORIES + ["Recipes"]] + sorted(extra_files)
    exports = {}
    required = equipment.PEP_FILES + rotations.PEP_FILES + bounties.PEP_FILES + syndicates.PEP_FILES
    for name, rows in read_files(pep, set(wanted + required)):
        if name in required:
            exports[name] = rows
        if name not in wanted:
            continue
        for uid, item in rows.items():
            if not uid.startswith("/Lotus/"):
                continue
            if name == "ExportRecipes.json":
                recipes[uid] = keep(item, "resultType ingredients num buildPrice buildTime consumeOnUse")
                continue
            key = item.get("name") or ""
            if name in extra_files:
                extra[uid] = key
                continue
            if name == "ExportWarframes.json":
                for ability in item.get("abilities", []):
                    extra[ability["uniqueName"]] = ability.get("name") or ""
            if key.startswith("/Lotus/Language/") and name != "ExportRelics.json":
                items[uid] = dict(key=key, name="", product="")
    for uid, recipe in recipes.items():
        product = recipe["resultType"]
        if extra.get(product, "").startswith("/Lotus/Language/"):
            items.setdefault(product, dict(key=extra[product], name="", product=""))
        items[uid] = dict(key="", name="", product=recipe["resultType"])
    pattern = "/Lotus/Language/Items/BlueprintAndItem"
    keys = {item["key"] for item in items.values() if item["key"]} | {pattern}
    def dictionaries():
        for key in ("dict.fr.json", "dict.en.json"):
            yield key, exports[key]
        yield from read_files(pep, ["dict." + lang + ".json" for lang in LANGS if lang not in ("fr", "en")])
    for name, dictionary in dictionaries():
        languages[name.split(".")[1]] = {k: v.strip() for k, v in dictionary.items()
                                        if k in keys and isinstance(v, str) and v.strip()}
    en = languages["en"]
    for item in items.values():
        item["name"] = en.get(item["key"], "")
    for uid, recipe in recipes.items():
        product = items.get(recipe["resultType"], {}).get("name")
        if product:
            items[uid]["name"] = en[pattern].replace("|ITEM|", product)
    items = {k: v for k, v in items.items() if v["name"]}
    raw = dict(read_files(wfcd, ["data/json/Relics.json", *equipment.WFCD_FILES]))
    relics = []
    for row in raw["data/json/Relics.json"]:
        # WFCD includes generic tier definitions alongside rollable relics.
        if not row.get("rewards") and re.fullmatch(r"/Lotus/Types/Game/Projections/T\dVoidProjection(?:Immortal(?:Omni)?)?", row["uniqueName"]):
            continue
        relic = keep(row, "uniqueName name vaulted drops dropCount imageName")
        relic["rewards"] = [dict(keep(r, "chance rarity"), item=keep(r["item"], "uniqueName name imageName ducats"))
                            for r in row.get("rewards", [])]
        relics.append(relic)
    components = [keep(r, "uniqueName name imageName ducats") for r in raw["data/json/Components.json"]]
    tasks = bounties.generate(exports)
    tasks["stages"].update(stages)
    return dict(schema=1, generator=GENERATOR, generated_at=int(time.time()), pep=pep["version"], wfcd=wfcd["version"],
                bounties=tasks, syndicates=syndicates.generate(exports, items),
                items=items, languages=languages, recipes=recipes, components=components, relics=relics,
                equipment=equipment.generate(raw, exports, recipes), varzia=rotations.generate(exports))


def validate(data, previous=None):
    if data["schema"] != 1 or set(data["languages"]) != set(LANGS):
        raise ValueError("incomplete schema")
    for field, minimum in dict(items=6500, recipes=1800, relics=3000, components=500).items():
        if len(data[field]) < minimum or previous and len(data[field]) < len(previous[field]) * .95:
            raise ValueError("incomplete " + field)
    if any(len(d) < 3000 or "|ITEM|" not in d.get("/Lotus/Language/Items/BlueprintAndItem", "")
           for d in data["languages"].values()):
        raise ValueError("incomplete translations")
    if previous:
        for lang, names in data["languages"].items():
            if len(names) < .95 * len(previous["languages"][lang]):
                raise ValueError("translation regression")
        for field in ("pep", "wfcd"):
            if list(map(int, data[field].split("."))) < list(map(int, previous[field].split("."))):
                raise ValueError("version regression")
    for row in data["recipes"].values():
        if not row["resultType"].startswith("/") or not isinstance(row["ingredients"], list):
            raise ValueError("invalid recipe")
        for ingredient in row["ingredients"]:
            if not ingredient["ItemType"].startswith("/") or not isinstance(ingredient.get("ItemCount", 1), int):
                raise ValueError("invalid ingredient")
    for kind in ("components", "relics"):
        ids = {row["uniqueName"] for row in data[kind] if row["name"] and row["uniqueName"].startswith("/")}
        if len(ids) != len(data[kind]):
            raise ValueError("invalid or duplicate " + kind)
    for row in data["relics"]:
        if not row["uniqueName"].startswith("/") or not row["name"] or not row["rewards"]:
            raise ValueError("invalid relic")
        for drop in row["rewards"]:
            if not 0 <= drop["chance"] <= 100 or not drop["item"]["name"] or not drop["item"]["uniqueName"].startswith("/"):
                raise ValueError("invalid drop")


def publish(data, previous=None):
    validate(data, previous)
    body = json.dumps(data, ensure_ascii=False, separators=(",", ":"), allow_nan=False).encode()
    if len(body) > LIMIT:
        raise ValueError("catalog too large")
    etag = hashlib.sha256(body).hexdigest()
    if data.get("generator", 0) >= 4:
        manifest = signing.sign(data, etag, os.environ["CATALOG_KEY"], os.environ["CATALOG_KEY_ID"])
        with tempfile.NamedTemporaryFile(dir=ROOT, delete=False) as signed:
            signed.write(manifest.encode("ascii"))
            signed.flush()
            os.fsync(signed.fileno())
        os.replace(signed.name, ROOT / (etag + ".sig"))
    with tempfile.NamedTemporaryFile(dir=ROOT, delete=False) as tmp:
        tmp.write(gzip.compress(body, compresslevel=6, mtime=0))
        tmp.flush()
        os.fsync(tmp.fileno())
    target = ROOT / (etag + ".gz")
    os.replace(tmp.name, target)
    pointer = ROOT / "current.tmp"
    pointer.write_text(etag)
    os.replace(pointer, ROOT / "current")
    print("published", etag, data["pep"], data["wfcd"], len(body), target.stat().st_size, flush=True)
    for old in sorted(ROOT.glob("*.gz"), key=lambda file: file.stat().st_mtime, reverse=True)[3:]:
        if re.fullmatch("[a-f0-9]{64}", old.stem) and old != target:
            old.unlink()
            old.with_suffix(".sig").unlink(missing_ok=True)


def refresh():
    ROOT.mkdir(mode=0o700, parents=True, exist_ok=True)
    pep, wfcd = map(metadata, PACKAGES)
    previous = None
    if (ROOT / "current").exists():
        etag = (ROOT / "current").read_text()
        body = gzip.decompress((ROOT / (etag + ".gz")).read_bytes())
        if hashlib.sha256(body).hexdigest() != etag:
            raise ValueError("invalid previous digest")
        previous = json.loads(body)
    old_tables = (previous or {}).get("bounties", {}).get("stages", {})
    old_stages = {k:v for k,v in old_tables.items() if k != "oracleNodes"}
    try:
        stages = bounties.stages(bounties.fetch_drops())
        if len(stages) < max(75, .95 * len(old_stages)):
            raise ValueError("incomplete bounty stages")
    except (OSError, ValueError, TypeError, KeyError):
        if not old_stages:
            raise
        print("bounty source unavailable, preserving previous tables")
        stages = old_stages
    if previous and (previous.get("generator"), previous["pep"], previous["wfcd"]) == (GENERATOR, pep["version"], wfcd["version"]):
        signature = ROOT / (etag + ".sig")
        prefix = f"wfhelper-catalog-v1:{os.environ['CATALOG_KEY_ID']}:"
        if stages == old_stages and signature.is_file() and signature.read_bytes().startswith(prefix.encode()):
            print("unchanged", etag)
            return
        # A new signing key must also invalidate conditional GETs, even within one second.
        stamp = max(int(time.time()), previous["generated_at"] + 1)
        data = dict(previous, generated_at=stamp, bounties=dict(previous["bounties"],
                    stages=dict(stages, oracleNodes=old_tables["oracleNodes"])))
    else:
        data = generate(pep, wfcd, stages)
    validate(data, previous)
    report = audit.compare(previous, data)
    print(json.dumps({key: report[key] for key in ("changes", "warnings", "errors")}))
    if report["errors"]:
        raise ValueError("catalog audit failed")
    if len(data["varzia"]) < max(110, .95 * len((previous or {}).get("varzia", {}))):
        raise ValueError("missing Prime Resurgence bundles")
    if len(data["syndicates"]) != len(syndicates.POOLS) or len(data["bounties"]["objectives"]) < 130:
        raise ValueError("incomplete syndicates or objectives")
    print("counts", {k: len(data[k]) for k in ("recipes","relics","components","items","languages")})
    publish(data, previous)


class Handler(BaseHTTPRequestHandler):
    # Share immutable representations between clients until the pointer changes.
    lock = threading.Lock()
    snapshot = None
    timeout = 15

    @classmethod
    def representations(cls):
        with cls.lock:
            digest = (ROOT / "current").read_text()
            if not re.fullmatch("[a-f0-9]{64}", digest):
                raise ValueError()
            if not cls.snapshot or cls.snapshot[0] != digest:
                compressed = (ROOT / (digest + ".gz")).read_bytes()
                raw = gzip.decompress(compressed)
                if hashlib.sha256(raw).hexdigest() != digest:
                    raise ValueError()
                signature = ROOT / (digest + ".sig")
                manifest = signature.read_text("ascii") if signature.exists() else None
                if not manifest and json.loads(raw).get("generator", 1) >= 4:
                    raise ValueError("missing signature")
                if manifest and (len(manifest) > 320 or not re.fullmatch("[a-z0-9_:-]+", manifest)):
                    raise ValueError()
                cls.snapshot = digest, raw, compressed, manifest
            return cls.snapshot

    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path != "/v1/catalog":
            return self.send_error(404)
        try:
            digest, raw, compressed, manifest = self.representations()
            tag = '"' + digest + '"'
            cached = self.headers.get("If-None-Match") == tag
            zipped = any(token.strip().lower() == "gzip" for token in self.headers.get("Accept-Encoding", "").split(","))
            body = b"" if cached else compressed if zipped else raw
        except (OSError, ValueError, EOFError):
            return self.send_error(503)
        self.send_response(304 if cached else 200)
        self.send_header("ETag", tag)
        if manifest:
            self.send_header("X-WFHelper-Manifest", manifest)
        self.send_header("Vary", "Accept-Encoding")
        self.send_header("Cache-Control", "public, max-age=3600")
        if not cached:
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            if zipped:
                self.send_header("Content-Encoding", "gzip")
        self.end_headers()
        if body:
            self.wfile.write(body)


if __name__ == "__main__":
    import sys
    if sys.argv[1:] == ["refresh"]:
        refresh()
    elif sys.argv[1:] == ["serve"]:
        ThreadingHTTPServer(("127.0.0.1", 8790), Handler).serve_forever()
    else:
        raise SystemExit("use refresh or serve")
