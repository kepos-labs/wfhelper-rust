"""Semantic checks on schema-1 snapshots after catalog.validate, before publication."""


def _tables(data):
    tables = {"items": data["items"], "recipes": data["recipes"]}
    for kind in ("components", "relics"):
        tables[kind] = {row["uniqueName"]: row for row in data[kind]}
    for code, labels in data["languages"].items():
        tables["language." + code] = labels
    for kind in ("syndicates", "varzia"):
        if kind in data:
            tables[kind] = data[kind]
    if "bounties" in data:
        for kind in ("stages", "objectives"):
            tables["bounties." + kind] = data["bounties"][kind]
    if "equipment" in data:
        equipment = data["equipment"]
        tables["masterable"] = dict.fromkeys(equipment["masterable"])
        for kind in ("status", "categories"):
            tables[kind] = equipment[kind]
        if "images" in equipment:
            tables["images"] = equipment["images"]
        if "mastery_parts" in equipment:
            tables["mastery_parts"] = dict(equipment["mastery_parts"])
        for kind in ("prime_sets", "mastery_sets"):
            tables[kind] = {row[0]: row[1:] for row in equipment[kind]}
    return tables


def _references(tables):
    recipes = tables["recipes"]
    refs = {
        "blueprints": set(recipes),
        "products": {r["resultType"] for r in recipes.values()},
        "ingredients": {i["ItemType"] for r in recipes.values() for i in r["ingredients"]},
        "rewards": {d["item"]["uniqueName"] for r in tables["relics"].values() for d in r["rewards"]},
    }
    if "masterable" in tables:
        refs["equipment"] = set(tables["masterable"])
        refs["parts"] = {part for kind in ("prime_sets", "mastery_sets")
                         for row in tables[kind].values() for part, _ in row[1]}
        refs["parts"].update(part for parts in tables.get("mastery_parts", {}).values() for part, _ in parts)
    return refs


def _names(tables):
    return {uid for kind in ("items", "components") for uid, row in tables.get(kind, {}).items()
            if row["name"].strip()}


def compare(previous: dict | None, current: dict) -> dict:
    """Keep upstream gaps visible but block lost coverage for surviving references."""
    old = _tables(previous) if previous is not None else {}
    new = _tables(current)
    errors, warnings, changes, unresolved = [], [], {}, {}
    if previous is not None:
        for package in ("pep", "wfcd"):
            if tuple(map(int, current[package].split("."))) < tuple(map(int, previous[package].split("."))):
                errors.append(f"{package}: version regression")
        if current["generated_at"] <= previous["generated_at"] and current != previous:
            errors.append("non-increasing timestamp")
        if current.get("generator", 1) < previous.get("generator", 1):
            errors.append("generator regression")

    for key in sorted(old.keys() | new.keys()):
        before, after = old.get(key, {}), new.get(key, {})
        removed = before.keys() - after.keys()
        changes[key] = dict(added=len(after.keys() - before.keys()), removed=len(removed),
                            changed=sum(before[k] != after[k] for k in before.keys() & after.keys()))
        # A large replacement can have stable total counts while breaking all old IDs.
        if key not in new or len(removed) * 100 > len(before) * 5:
            errors.append(f"{key}: lost {len(removed)} of {len(before)} identities")
        elif removed:
            warnings.append(f"{key}: removed {len(removed)} identities")

    def report(kind, missing, lost):
        if missing:
            unresolved[kind] = sorted(missing)
            warnings.append(f"{kind}: {len(missing)} unresolved")
        if lost:
            errors.append(f"{kind}: lost coverage for {len(lost)} existing references")

    old_names, names = _names(old), _names(new)
    for kind, ids in _references(new).items():
        if kind == "blueprints":
            # A WFCD component may have a label even when the translated recipe is absent.
            missing = ids - new["items"].keys()
            report(kind, missing, missing & old.get("items", {}).keys())
        else:
            missing = ids - names
            report(kind, missing, missing & old_names)

    if "equipment" in current:
        for kind in ("masterable", "prime_sets", "mastery_sets"):
            if len(new[kind]) != len(current["equipment"][kind]):
                errors.append(f"{kind}: duplicate identity")
        for kind in ("prime_sets", "mastery_sets"):
            for uid, (_, parts, *_) in new[kind].items():
                if (not parts or len(dict(parts)) != len(parts)
                        or any(type(count) is not int or count < 1 for _, count in parts)):
                    errors.append(f"{kind}: invalid parts for {uid}")
        if "images" in new:
            equipment = new["masterable"].keys() | new["prime_sets"].keys() | new["mastery_sets"].keys()
            missing = equipment - new["images"].keys()
            report("images", missing, missing & old.get("images", {}).keys())

    for uid, item in new["items"].items():
        product = item["product"]
        if not item["name"].strip():
            errors.append(f"unnamed item: {uid}")
        if product and (product not in new["items"] or product != new["recipes"].get(uid, {}).get("resultType")):
            errors.append(f"invalid blueprint product: {uid}")
    keys = {item["key"] for item in new["items"].values() if not item["product"]}
    for lang in current["languages"]:
        field = "language." + lang
        missing = {key for key in keys if not new[field].get(key, "").strip()}
        report(field, missing, missing if lang == "en" else missing & old.get(field, {}).keys())
    return dict(errors=errors, warnings=warnings, changes=changes, unresolved=unresolved)
