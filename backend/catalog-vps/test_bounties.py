import unittest

import bounties


def fixture():
    return {
        family: [{
            "bountyLevel": f"Level  55 - 60 {title}",
            "rewards": {"A": [{"itemName": "Ore", "chance": 11.5, "stage": "Stage 1"}]},
        }] for family, title in bounties.FAMILIES.items()
    }


class Bounties(unittest.TestCase):
    def test_exact_families_hex_offset_and_per_stage_chances(self):
        source = fixture()
        source["hexRewards"][0]["rewards"]["A"].append({
            "itemName": "Ore", "chance": 7, "stage": "Final Stage", "rarity": "Rare",
        })
        for title in ("Isolation Vault", "Arcana Isolation Vault"):
            source["deimosRewards"].append({
                "bountyLevel": "Level 55 - 60 " + title,
                "rewards": {"B": [{"itemName": title, "chance": 20}]},
            })
        result = bounties.stages(source)
        self.assertEqual(len(result), 7)
        self.assertEqual(result["hexRewards:65:70:A"], [
            ["Stage 1", "Ore", 11.5, None], ["Final Stage", "Ore", 7, "Rare"],
        ])
        self.assertEqual(result["vault:55:60:B"], [[None, "Isolation Vault", 20, None]])
        self.assertIn("deimosRewards:55:60:A", result)

    def test_broken_drops_never_produce_a_partial_replacement(self):
        for invalid in [True, -1, 101, float("nan"), "10"]:
            with self.subTest(chance=invalid), self.assertRaises(ValueError):
                source = fixture()
                source["solarisBountyRewards"][0]["rewards"]["A"][0]["chance"] = invalid
                bounties.stages(source)
        source = fixture()
        source["hexRewards"] *= 2
        with self.assertRaisesRegex(ValueError, "duplicate bounty table"):
            bounties.stages(source)
        source["hexRewards"] = []
        with self.assertRaisesRegex(ValueError, "missing bounty family"):
            bounties.stages(source)

    def test_ally_token_preserved_until_live_mission_and_cavia_nodes_restricted(self):
        prefix = "/Lotus/Types/Challenges/Vania/"
        data = {
            "ExportChallenges.json": {
                prefix + "Complete": {"description": "title", "requiredCount": 20},
                prefix + "Incomplete": {"description": "title"},
                "/Lotus/Types/Challenges/Other/Task": {"description": "title", "requiredCount": 4},
            },
            "dict.fr.json": {"title": "|OPEN_COLOR||ALLY||CLOSE_COLOR|\nTerminer |COUNT| actions."},
            "dict.en.json": {"h": "Höllvania", "d": "Deimos", "n": "Node"},
            "ExportRegions.json": {
                "SolNode715": {"systemName": "d", "name": "n"},
                "SolNode722": {"systemName": "d", "name": "n"},
                "SolNode853": {"systemName": "h", "name": "n"},
                "SolNode854": {"systemName": "h", "name": "n", "missionType": "MT_HUB"},
            },
        }
        self.assertEqual(bounties.generate(data), {
            "objectives": {prefix + "Complete": "|ALLY| · Terminer 20 actions."},
            "stages": {"oracleNodes": {
                "SolNode715": ["EntratiLabSyndicate", "Node"],
                "SolNode853": ["HexSyndicate", "Node"],
            }},
        })
