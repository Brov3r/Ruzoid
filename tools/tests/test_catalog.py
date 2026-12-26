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
