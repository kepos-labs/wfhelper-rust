import unittest

from rotations import PACK_PREFIX, generate


class RotationTests(unittest.TestCase):
    def test_new_bundle_keeps_gear_ids_and_quantities_without_guessing_from_title(self):
        frame = "/Lotus/StoreItems/Powersuits/New/FramePrime"
        sentinel = "/Lotus/Types/Sentinels/New/CompanionPrime"
        weapon = "/Lotus/Weapons/New/ItemPrime"
        icon = "/Lotus/Interface/Icons/New.png"
        components = [{"typeName": path, "purchaseQuantity": quantity}
                      for path, quantity in [(frame, 1), (weapon, 2), (sentinel, 1)]]
        cosmetics = {"typeName": "/Lotus/StoreItems/Upgrades/Skins/New", "purchaseQuantity": 1}
        bundle = {"name": "Unrelated Prime", "icon": icon, "components": [
            *components, cosmetics, {"typeName": frame, "purchaseQuantity": True},
            {"typeName": weapon, "purchaseQuantity": 0},
            {"typeName": "/Lotus/Weapons/../Other", "purchaseQuantity": 1},
        ]}
        packs = generate({"ExportBundles.json": {
            PACK_PREFIX + "New": bundle,
            PACK_PREFIX + "Skins": {"icon": "https://invalid.test/image", "components": [cosmetics]},
            "/Lotus/Types/Other/New": bundle,
        }})
        self.assertEqual(packs, {
            PACK_PREFIX + "New": {"icon": icon, "components": components},
            PACK_PREFIX + "Skins": {"components": []},
        })

    def test_missing_component_list_cannot_replace_known_gear_with_empty_stock(self):
        for rows in ({}, {PACK_PREFIX + "New": {"items": []}}):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                generate({"ExportBundles.json": rows})
