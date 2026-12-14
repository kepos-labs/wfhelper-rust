import copy
import unittest

from audit import compare


def snapshot():
    return {
        "schema": 1, "generated_at": 1, "pep": "0.6.9", "wfcd": "1.1276.6",
        "items": {"/Lotus/Ore": {"key": "ore", "name": "Ore", "product": ""}},
        "languages": {"en": {"ore": "Ore"}, "fr": {"ore": "Minerai"}},
        "components": [], "relics": [], "recipes": {},
    }


def expansion():
    result = snapshot()
    result.update(generated_at=2, pep="0.6.10")
    item, bp = "/Lotus/Unit", "/Lotus/UnitBlueprint"
    result["items"][item] = {"key": "unit", "name": "Unit", "product": ""}
    result["items"][bp] = {"key": "", "name": "Unit Blueprint", "product": item}
    result["languages"]["en"]["unit"] = "Unit"
    result["languages"]["fr"]["unit"] = "Unité"
    result["recipes"][bp] = {
        "resultType": item, "ingredients": [{"ItemType": "/Lotus/Ore", "ItemCount": 2}],
    }
    result["relics"].append({"uniqueName": "/Lotus/Relic", "name": "Test",
                             "rewards": [{"item": {"uniqueName": bp, "name": "Unit Blueprint"}}]})
    result["equipment"] = {
        "masterable": [item], "categories": {item: "Primary"},
        "images": {item: "Unit.png"}, "mastery_parts": [],
        "status": {item: [True, False, 0, 30, 100]},
        "prime_sets": [[item, "Primary", [[bp, 1], ["/Lotus/Ore", 2]]]], "mastery_sets": [],
    }
    return result


class AuditTests(unittest.TestCase):
    def test_expansion_without_client_changes_and_rollback(self):
        first, next_version = snapshot(), expansion()
        report = compare(first, next_version)
        self.assertEqual((report["errors"], report["warnings"]), ([], []))
        for family in ("recipes", "relics", "prime_sets", "masterable", "categories"):
            self.assertEqual(report["changes"][family]["added"], 1)
        self.assertEqual(report["changes"]["items"]["added"], 2)
        rollback = compare(next_version, first)
        self.assertIn("pep: version regression", rollback["errors"])
        self.assertIn("non-increasing timestamp", rollback["errors"])

    def test_partial_upstream_coverage_vs_loss_with_same_counts(self):
        partial = expansion()
        partial["languages"]["fr"].pop("unit")
        partial["relics"][0]["rewards"][0]["item"]["uniqueName"] = "/Lotus/Rare"
        report = compare(snapshot(), partial)
        self.assertEqual(report["errors"], [])
        self.assertEqual(report["unresolved"], {"language.fr": ["unit"], "rewards": ["/Lotus/Rare"]})
        previous = copy.deepcopy(partial)
        previous["generated_at"] = 1
        previous["components"] = [{"uniqueName": "/Lotus/Rare", "name": "Rare"}]
        partial["components"] = [{"uniqueName": "/Lotus/Other", "name": "Rare"}]
        self.assertEqual(compare(None, previous)["unresolved"], {"language.fr": ["unit"]})
        self.assertIn("rewards: lost coverage for 1 existing references", compare(previous, partial)["errors"])

    def test_disagreeing_product_and_invalid_set_quantity_block_first_publication(self):
        data = expansion()
        data["items"]["/Lotus/UnitBlueprint"]["product"] = "/Lotus/Ore"
        data["equipment"]["prime_sets"][0][2][0][1] = 0
        errors = compare(None, data)["errors"]
        self.assertIn("invalid blueprint product: /Lotus/UnitBlueprint", errors)
        self.assertIn("prime_sets: invalid parts for /Lotus/Unit", errors)

    def test_equipment_losing_its_icon_cannot_hide_behind_an_unrelated_new_image(self):
        data = expansion()
        data["generated_at"] += 1
        data["equipment"]["images"] = {"/Lotus/Other": "Other.png"}
        result = compare(expansion(), data)
        self.assertIn("images: lost coverage for 1 existing references", result["errors"])
        self.assertEqual(result["unresolved"]["images"], ["/Lotus/Unit"])
