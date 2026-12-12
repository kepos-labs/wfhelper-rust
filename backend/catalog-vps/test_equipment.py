import unittest

import equipment


class FutureRelease(unittest.TestCase):
    def test_new_prime_is_projected_from_ids_and_duplicate_quantities(self):
        product = "/Lotus/Weapons/Tenno/Rifles/ResiliencePrime"
        blueprint = "/Lotus/Types/Recipes/Weapons/ResiliencePrimeBlueprint"
        part = "/Lotus/Types/Recipes/Weapons/WeaponParts/ResilienceBarrel"
        wfcd = {key: [] for key in equipment.WFCD_FILES}
        pep = {key: {} for key in equipment.PEP_FILES}
        pep["ExportWeapons.json"][product] = {"productCategory": "LongGuns"}
        wfcd["data/json/Primary.json"] = [{
            "uniqueName": product, "masterable": True, "isPrime": True, "vaulted": False,
            "masteryReq": 11, "imageName": "Resilience.png",
            "components": [{"uniqueName": key, "itemCount": 1} for key in (blueprint, part, part)],
        }]
        wfcd["data/json/Components.json"] = [
            {"uniqueName": key, "tradable": True} for key in (blueprint, part)
        ]
        recipes = {blueprint: {"resultType": product}}
        graph = equipment.generate(wfcd, pep, recipes)
        self.assertEqual(graph["masterable"], [product])
        self.assertEqual(graph["status"][product], [True, False, 11, 30, 100])
        self.assertEqual(graph["categories"], {product: "Primary", blueprint: "Primary"})
        self.assertEqual(graph["images"][product], "Resilience.png")
        self.assertEqual(graph["prime_sets"], [[product, "Primary", [[blueprint, 1], [part, 2]]]])
        wfcd["data/json/Components.json"].append({"uniqueName": part + "Blueprint", "tradable": True})
        with self.assertRaisesRegex(ValueError, "unresolved Prime component"):
            equipment.generate(wfcd, pep, recipes)
