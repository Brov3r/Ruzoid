"""Check packet chart behavior using small synthetic catalogs."""

import runpy
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

script = runpy.run_path(str(Path(__file__).parents[1] / "packet_coverage.py"))
render = script["render"]
README = f"before\n{script['START']}\nold\n{script['END']}\nafter"
CATALOG = {
    "version": "test",
    "game_count": 306,
    "game": {"1": "Example & test"},
    "raknet": {"01": "Known"},
    "unverified": {"02": "Pending"},
}


class CoverageTests(unittest.TestCase):
    """Verify updates, removals and fail-closed handling of invalid input."""

    def test_repeatable(self):
        """A second render must preserve the README and every SVG byte."""
        first = render(README, CATALOG, {1, 305}, {1})
        text = first["README.md"]
        self.assertTrue(text.startswith("before\n"))
        self.assertTrue(text.endswith("\nafter"))
        self.assertIn("2 of 306 covered (0.7%), 304 remaining", text)
        self.assertEqual(render(text, CATALOG, {305, 1}, {1}), first)
        svg = ET.fromstring(first["assets/packet_coverage.svg"])
        labels = [node.text for node in svg.findall(".//{*}use/{*}title")]
        self.assertEqual(labels, ["Example & test", "Packet 305"])

    def test_changed_evidence(self):
        """Newly tested IDs must appear once, and lost coverage must be visible."""
        output = render(README, CATALOG, {1}, {2, 3})
        self.assertIn("2 covered, 0 unverified, 1 uncovered", output["README.md"])
        svg = ET.fromstring(output["assets/raknet_coverage.svg"])
        titles = [node.text for node in svg.findall(".//{*}use/{*}title")]
        self.assertEqual(titles, ["02 Pending", "03 RakNet message", "01 Known"])

    def test_invalid_inputs(self):
        """Reject missing results, bad IDs and unsafe README boundaries."""
        for game, raknet in [(set(), {1}), ({1}, set()), ({306}, {1}), ({1}, {256})]:
            with self.assertRaises(ValueError):
                render(README, CATALOG, game, raknet)
        for text in ["", README * 2, script["END"] + script["START"]]:
            with self.assertRaises(ValueError):
                render(text, CATALOG, {1}, {1})
