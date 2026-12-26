"""Offline generator tests using synthetic definitions and the normalized snapshot."""

from collections import Counter, defaultdict
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools import catalog


class CatalogTests(unittest.TestCase):
    """Cover update safety and rules that affect stored identifiers."""

    def test_world_ids(self):
        """Keep old item and entity numbers after removal, insertion and restoration."""
        previous = {("item", "Base.Z"): (0, {}), ("entity", "Base.Table"): (1, {})}
        rows = defaultdict(dict)
        rows["item"]["Base.A"] = {}
        rows["entity"]["Base.Table"] = {}
        ids = {}
        catalog.assign(rows, ids, previous)
        self.assertEqual(ids, {("retired_item", "Base.Z"): 0, ("entity", "Base.Table"): 1,
                               ("item", "Base.A"): 2})
        restored = defaultdict(dict)
        restored["item"]["Base.Z"] = {}
        restored_ids = {}
        catalog.assign(restored, restored_ids, {k: (n, {}) for k, n in ids.items()})
        self.assertEqual(restored_ids["item", "Base.Z"], 0)
        self.assertEqual(restored_ids["retired_entity", "Base.Table"], 1)

    def test_structural_fields(self):
        """Distinguish a fluid capacity from a top-level capacity and ignore comments."""
        source = """module Base {
            /* item Hidden { } */
            item Test {
                ItemType = base:container, Capacity = 7, Tags = base:a;base:b,
                component FluidContainer { Capacity = 0.5, }
            }
        }"""
        module, = catalog.parse(source)
        item, = module.children
        self.assertEqual(catalog.item(item), {
            "Capacity": 7, "ItemType": "base:container", "Tags": ["base:a", "base:b"],
            "FluidContainer": {"Capacity": 0.5}})
        with self.assertRaises(ValueError):
            catalog.parse(source[:-1])

    def test_vehicle_component_order(self):
        """Expand mixed template forms at their declaration positions without moving replacements."""
        source = """
            template vehicle Stock {
                part Motor {} passenger Right {} part Axle {} passenger Left {}
                wheel Right {} wheel Left {}
            }
            template vehicle Cabin {
                part Trim {} passenger Driver {}
                template = Stock/part/Axle,
                part Gear {} template = Stock/passenger/*,
                /* part Hidden {} */
            }
            vehicle Model {
                part Trim {} passenger Rear {} part Bumper {}
                template! = Cabin,
                passenger Driver {} part Trim {} part G* {} passenger * {}
                template = Stock,
                part Tail {} template = Stock/passenger/Right,
                template = Stock/part/*,
            }
        """
        rows = defaultdict(dict)
        catalog.transport({block.label: block for block in catalog.parse(source)}, rows)
        model = rows["vehicle"]["Model"]
        self.assertEqual(model["part"], ["Trim", "Bumper", "Axle", "Gear", "Motor", "Tail"])
        self.assertEqual(model["passenger"], ["Rear", "Driver", "Right", "Left"])
        self.assertEqual(model["templates"], ["Cabin", "Stock", "Stock/passenger/Right",
                                             "Stock/part/*"])
        self.assertEqual(model["wheel"], ["Left", "Right"])
        self.assertEqual(rows["template"]["vehicle Cabin"]["part"], ["Trim", "Axle", "Gear"])
        self.assertEqual(set(rows["vehicle_part"]), set(model["part"]))
        self.assertEqual(set(rows["vehicle_passenger"]), set(model["passenger"]))

    def test_vehicle_declaration_limits(self):
        """Ignore implicit or pattern-only components and reject malformed expansion."""
        blocks = catalog.parse("vehicle Beacon { lightbar { soundSiren = Example, } "
                               "part Lamp* {} passenger * {} part Hood {} part Hood {} }")
        rows = defaultdict(dict)
        catalog.transport({block.label: block for block in blocks}, rows)
        self.assertEqual(rows["vehicle"]["Beacon"], {"part": ["Hood"]})
        with self.assertRaisesRegex(ValueError, "unterminated comment"):
            catalog.parse("vehicle Car { template = Stock/part/*, /* missing end }")
        loop, = catalog.parse("template vehicle Loop { template! = Loop, }")
        with self.assertRaisesRegex(ValueError, "recursive vehicle template"):
            catalog.transport({loop.label: loop}, defaultdict(dict))

    def test_vehicle_unresolved_selectors(self):
        """Unknown selectors must never create a component or passenger name."""
        for selector in ("part/Extra", "passenger/Absent"):
            blocks = catalog.parse("template vehicle Stock { part Axle {} passenger Driver {} }"
                                   "vehicle Model { template = Stock/" + selector + ", }")
            with self.assertRaisesRegex(ValueError, "selector"):
                catalog.transport({block.label: block for block in blocks}, defaultdict(dict))

    def test_tampering(self):
        """Refuse an invalid baseline before assigning any new numbers."""
        data = catalog.encode({"item": {"Base.Test": {}}}, {("item", "Base.Test"): 0},
                              Counter(), "1.0", 10)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "catalog.tsv"
            path.write_bytes(data.encode())
            self.assertEqual(catalog.snapshot(path), {("item", "Base.Test"): (0, {})})
            path.write_bytes(data.replace("Base.Test", "Base.Other").encode())
            with self.assertRaisesRegex(ValueError, "digest"):
                catalog.snapshot(path)

    def test_plain_items(self):
        """Find eligible records before callbacks or unknown strings can disappear."""
        base = "ItemType = base:normal, DisplayCategory = Material, Weight = 0.015,"
        def item(extra):
            """Normalize a synthetic item with an optional extra field or component."""
            block, = catalog.parse("item Example {" + base + extra + "}")
            return catalog.item(block)

        self.assertEqual(item("")["plainWeightMilli"], 15)
        for extra in ("OnCreate = CreateExample,", "IconsForTexture = example,",
                      "component Durability { }", "NewField = text,", "Weight = 0.0001,",
                      "Weight = 0,", "ItemType = base:drainable,"):
            self.assertNotIn("plainWeightMilli", item(extra))
        with self.assertRaisesRegex(ValueError, "reserved property"):
            item("plainWeightMilli = 50,")

    def test_cross_references(self):
        """Validate all checked-in trait, perk, clothing and item references offline."""
        rows = defaultdict(dict)
        for (kind, key), (_, props) in catalog.snapshot(catalog.SNAPSHOT).items():
            rows[kind][key] = props
        audit = Counter()
        catalog.links(rows, audit)
        self.assertEqual(audit["unmatched_clip_stems"], 5)
        self.assertEqual(audit["outside_state"], 1)
        self.assertEqual(audit["missing_declaration"], 6)
        self.assertEqual(rows["clip_reference"]["AnAnim"]["status"], "outside_state")
        self.assertEqual(rows["clip"]["Zombie/Zombie_CrawlLunge_Defended"]["declared"],
                         ["Zombie_CrawlLunge_Defend"])
        self.assertEqual(rows["clip_reference"]["Zombie_CrawlLunge_Defended"]["status"],
                         "missing_declaration")
        refs = rows["tile_reference"]
        self.assertEqual(len(refs), 154)
        self.assertTrue(all(v["packs"] == ["Tiles2x.pack"] for v in refs.values()))
        self.assertEqual(sum(v.get("placements", 0) for v in refs.values()), 68)
        self.assertEqual(sum("sprite_overlay" in v for v in refs.values()), 88)
        self.assertTrue(refs.keys().isdisjoint(rows["tile"]))
        self.assertEqual(len(rows["erosion"]), 46)
        self.assertEqual(len(rows["character_stat"]), 24)
        self.assertEqual(rows["body_part"]["Hand_L"]["bandages"], ["Base.Bandage_LeftHand"])
        self.assertIn("Base.Bandage_LeftHand", rows["item"])
        models = rows["vehicle"]
        self.assertEqual(len(models), 241)
        for field, total in [("part", 7990), ("passenger", 380)]:
            arrays = [model.get(field, []) for model in models.values()]
            self.assertEqual(sum(map(len, arrays)), total)
            for members in arrays:
                self.assertEqual(len(members), len(set(members)))
                self.assertTrue(set(members) <= rows["vehicle_" + field].keys())
        self.assertEqual(models["CarNormal"]["part"][:6], [
            "TrunkDoor", "TruckBed", "SeatFrontLeft", "SeatFrontRight", "SeatRearLeft", "SeatRearRight"])
        self.assertEqual(models["VanSeats"]["passenger"], [
            "FrontLeft", "FrontRight", "RearLeft", "RearRight", "MiddleLeft", "MiddleRight"])
        for name in ("PickUpTruckLightsAirport", "PickUpTruckLightsAirportSecurity"):
            self.assertEqual(len(models[name]["part"]), 34)
            self.assertNotIn("lightbar", models[name]["part"])

    def test_denied_rename(self):
        """Publish verified bytes if a Windows host permits writes but denies replacement."""
        data = catalog.encode({"item": {"Base.Test": {}}}, {("item", "Base.Test"): 0},
                              Counter(), "1.0", 10)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "catalog.tsv"
            path.write_bytes(b"old")
            with patch.object(Path, "replace", side_effect=PermissionError):
                catalog.publish(path, data)
            self.assertEqual(path.read_bytes(), data.encode())
            self.assertEqual(list(path.parent.iterdir()), [path])

    def test_texture_directory(self):
        """Skip image bytes and reject a short payload without decoding an asset."""
        import struct
        header = b"PZPK" + struct.pack("<3i", 1, 1, 1) + b"P" + struct.pack("<3i", 1, 0, 3)
        prefix = header + b"key" + bytes(32) + struct.pack("<i", 4)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "sample.pack"
            path.write_bytes(prefix + b"data")
            self.assertEqual(list(catalog.texture_keys(path)), ["key"])
            path.write_bytes(prefix + b"bad")
            with self.assertRaisesRegex(ValueError, "pack size"):
                list(catalog.texture_keys(path))

    def test_animation_set_names(self):
        """Use embedded names and preserve capitalization independently of the filename."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "Guess.x"
            path.write_bytes(b"xof 0303txt 0032\nAnimationSet Rig|Walk {\n}\nAnimationSet walk {\n}")
            self.assertEqual(catalog.clip_names(path), ["Walk", "walk"])
