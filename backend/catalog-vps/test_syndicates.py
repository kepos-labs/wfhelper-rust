import unittest

import syndicates


FORMA = "/Lotus/Types/Items/MiscItems/Forma"
OTHER = "/Lotus/Types/Items/MiscItems/Other"
ITEMS = {FORMA: {"name": "Forma"}, OTHER: {"name": "Alloy Plate"}}


def ranks(tag="CetusSyndicate", pool="CETUS"):
    english = {"/Lotus/Language/Syndicates/Test": "Test"}
    row = {
        "uniqueName": "/Lotus/Syndicates/Test/" + tag,
        "dailyLimitBin": "STANDING_LIMIT_BIN_" + pool,
        "name": "/Lotus/Language/Syndicates/Test",
        "titles": [],
    }
    levels = [1, 2, 3] if pool == "NECRALOID" else [1, 2, 3, 4, 5]
    if pool == "NORMAL":
        levels = [-2, -1] + levels
    if pool in ("NORMAL", "PVP"):
        row["initiationSacrifice"] = {
            "credits": 10000, "items": [{"ItemType": OTHER, "ItemCount": 500}]
        }
    for level in reversed(levels):
        key = f"/Lotus/Language/Syndicates/Title{level}"
        english[key] = f"Rank {level}"
        title = {"level": level, "name": key, "minStanding": level * 100,
                 "maxStanding": (level + 1) * 100}
        if pool != "VENTKIDS":
            title["sacrifice"] = {"credits": 0, "items": [
                {"ItemType": FORMA, "ItemCount": 2}, {"ItemType": OTHER, "ItemCount": 1}
            ]}
        row["titles"].append(title)
    return {"ExportSyndicates.json": {tag: row}, "dict.en.json": english}


class SyndicatesTests(unittest.TestCase):
    def test_exact_identity_keeps_the_pool_zero_credits_and_sorted_costs(self):
        pep = ranks("VoxSyndicate", "VOX")
        pep["dict.en.json"]["/Lotus/Language/Syndicates/Test"] = "Vox Solaris"
        rows = syndicates.generate(pep, ITEMS)
        self.assertEqual(list(rows), ["VoxSyndicate"])
        vox = rows["VoxSyndicate"]
        self.assertEqual((vox["tag"], vox["kind"], vox["wikiPage"], vox["dailyField"]),
                         ("VoxSyndicate", "openWorld", "Vox Solaris (Syndicate)", "DailyAffiliationVox"))
        self.assertNotIn("initiation", vox)
        self.assertEqual(vox["titles"][0], {
            "level": 1, "name": "Rank 1", "minStanding": 100, "maxStanding": 200,
            "sacrifice": {"credits": 0, "items": [
                {"itemType": OTHER, "count": 1, "name": "Alloy Plate"},
                {"itemType": FORMA, "count": 2, "name": "Forma"},
            ]},
        })

    def test_aligned_ranks_share_a_pool_and_require_reciprocal_factors(self):
        pep = ranks("ArbitersSyndicate", "NORMAL")
        rows = pep["ExportSyndicates.json"]
        rows.update(ranks("RedVeilSyndicate", "NORMAL")["ExportSyndicates.json"])
        rows["ArbitersSyndicate"]["alignments"] = {"RedVeilSyndicate": -1}
        rows["RedVeilSyndicate"]["alignments"] = {"ArbitersSyndicate": -1}
        result = syndicates.generate(pep, ITEMS)
        for tag, row in result.items():
            self.assertEqual(row["dailyField"], "DailyAffiliation")
            self.assertEqual(row["dailyBin"], "NORMAL")
            self.assertEqual([t["level"] for t in row["titles"]], [-2, -1, 1, 2, 3, 4, 5])
            self.assertEqual(row["initiation"]["credits"], 10000)
            self.assertEqual(row["alignments"], rows[tag]["alignments"])
        rows["RedVeilSyndicate"]["alignments"]["ArbitersSyndicate"] = 0.5
        with self.assertRaises(ValueError):
            syndicates.generate(pep, ITEMS)

    def test_new_conclave_rank_uses_its_own_pool_and_exact_sacrifice_id(self):
        pep = ranks("ConclaveSyndicate", "PVP")
        key = "/Lotus/Language/Syndicates/NewTitle"
        pep["dict.en.json"][key] = "New rank"
        new_id = "/Lotus/Types/Items/Other/Forma"
        pep["ExportSyndicates.json"]["ConclaveSyndicate"]["titles"].append({
            "level": 6, "name": key, "minStanding": 600, "maxStanding": 900,
            "sacrifice": {"credits": 3200, "items": [{"ItemType": new_id, "ItemCount": 3}]},
        })
        result = syndicates.generate(pep, {**ITEMS, new_id: {"name": "Other Forma"}})
        row = result["ConclaveSyndicate"]
        self.assertEqual((row["kind"], row["dailyField"]), ("other", "DailyAffiliationPvp"))
        self.assertNotIn("alignments", row)
        self.assertEqual(row["titles"][-1]["sacrifice"], {
            "credits": 3200, "items": [{"itemType": new_id, "count": 3, "name": "Other Forma"}]
        })

    def test_no_fabricated_ranks_or_costs_for_missing_unverified_and_standing_only_entries(self):
        pep = ranks("VentKidsSyndicate", "VENTKIDS")
        rows = pep["ExportSyndicates.json"]
        rows.update(ranks("NecraloidSyndicate", "NECRALOID")["ExportSyndicates.json"])
        for tag in ("RadioLegionSyndicate", "KahlSyndicate", "UnverifiedSyndicate"):
            rows[tag] = rows["VentKidsSyndicate"]
        english = pep.pop("dict.en.json")
        result = syndicates.generate(pep, ITEMS, english)
        self.assertEqual(set(result), {"VentKidsSyndicate", "NecraloidSyndicate"})
        self.assertEqual(len(result["NecraloidSyndicate"]["titles"]), 3)
        self.assertTrue(all("sacrifice" not in t for t in result["VentKidsSyndicate"]["titles"]))
        with self.assertRaises(ValueError):
            syndicates.generate({"ExportSyndicates.json": {}}, ITEMS, english)

    def test_incomplete_or_inconsistent_costs_must_not_become_free(self):
        for fault in ("tag", "pool", "missing", "duplicate", "threshold", "label", "item",
                      "negative", "fractional", "boolean", "zero", "credits", "sacrifice"):
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                pep = ranks()
                row = pep["ExportSyndicates.json"]["CetusSyndicate"]
                title = row["titles"][0]
                cost = title["sacrifice"]
                if fault == "tag":
                    row["uniqueName"] = "/Lotus/Syndicates/HexSyndicate"
                elif fault == "pool":
                    row["dailyLimitBin"] = "STANDING_LIMIT_BIN_NORMAL"
                elif fault == "missing":
                    row["titles"].pop(0)
                elif fault == "duplicate":
                    title["level"] = 4
                elif fault == "threshold":
                    title["minStanding"] += 1
                elif fault == "label":
                    del pep["dict.en.json"][title["name"]]
                elif fault == "item":
                    cost["items"][0]["ItemType"] = "/Lotus/Unknown"
                elif fault == "credits":
                    del cost["credits"]
                elif fault == "sacrifice":
                    del title["sacrifice"]
                else:
                    cost["items"][0]["ItemCount"] = {
                        "negative": -1, "fractional": 1.5, "boolean": True, "zero": 0
                    }[fault]
                syndicates.generate(pep, ITEMS)
