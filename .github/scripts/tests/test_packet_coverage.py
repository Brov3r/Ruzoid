"""Check packet chart behavior using small synthetic catalogs."""

import runpy
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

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


def by_style(svg):
    """Return packet labels by fill and border, excluding the legend."""
    return {
        (group.get("fill"), group.get("stroke")): [
            node.text for node in group.findall("{*}use/{*}title")
        ] for group in svg.findall("{*}g")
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
        groups = by_style(svg)
        self.assertEqual(groups[script["GRAY"], script["GREEN"]], ["Example & test", "Packet 305"])
        self.assertEqual(len(groups[script["GRAY"], None]), 304)

    def test_changed_evidence(self):
        """Newly tested IDs must appear once, and lost coverage must be visible."""
        output = render(README, CATALOG, {1}, {2, 3})
        self.assertIn("2 covered, 0 unverified, 1 uncovered", output["README.md"])
        svg = ET.fromstring(output["assets/raknet_coverage.svg"])
        titles = [node.text for node in svg.findall(".//{*}use/{*}title")]
        self.assertEqual(titles, ["02 Pending", "03 RakNet message", "01 Known"])

    def test_reference_only(self):
        """A captured variant takes precedence without crediting a synthetic case."""
        output = render(README, CATALOG, {1}, {1}, {1, 2})
        self.assertIn("1 of 306 fixture-tested (0.3%), 1 source-only, 304 remaining", output["README.md"])
        svg = ET.fromstring(output["assets/packet_coverage.svg"])
        groups = by_style(svg)
        self.assertEqual(groups[script["GRAY"], script["GREEN"]], ["Example & test"])
        self.assertEqual(groups[script["GRAY"], script["BLUE"]], ["Packet 2"])
        self.assertEqual(render(output["README.md"], CATALOG, {1}, {1}, {2}), output)
        with self.assertRaises(ValueError):
            render(README, CATALOG, {1}, {1}, {306})

    def test_server_usage(self):
        """Keep audited integration and passing codec evidence independent."""
        row = "| {} | packet | S | R | – | – | Test | {} |"
        rows = [row.format(i, "Used" if i in {0, 2, 3} else "–") for i in range(4)]
        used = script["server_ids"]("\n".join(rows), 4)
        self.assertEqual(used, {0, 2, 3})
        output = render(README, dict(CATALOG, game_count=4), {0, 1}, {1}, {0, 2}, used)
        report = output["README.md"]
        self.assertIn("1/4 (25.0%)", report)
        self.assertIn("2 of 4 fixture-tested (50.0%)", report)
        self.assertIn("1 tested and used, 1 tested but unused", report)
        self.assertIn("1 source-only, 1 remaining", report)
        self.assertNotIn("<details>", report)
        self.assertNotIn("| ---", report)
        svg = ET.fromstring(output["assets/packet_coverage.svg"])
        gray, green, blue = script["GRAY"], script["GREEN"], script["BLUE"]
        self.assertEqual(by_style(svg), {
            (green, None): ["Packet 0"],
            (gray, green): ["Example & test"],
            (gray, blue): ["Packet 2"],
            (gray, None): ["Packet 3"],
        })
        self.assertFalse(svg.findall(".//{*}g/{*}path"))
        self.assertEqual(len(svg.findall("{*}g/{*}use")), 4)
        for invalid in [rows[:-1], rows + rows[:1], rows[:-1] + [row.format(3, "Unknown")]]:
            with self.assertRaises(ValueError):
                script["server_ids"]("\n".join(invalid), 4)

    def test_raknet_usage(self):
        """Only transport IDs with evidence and a live path get solid green."""
        catalog = dict(CATALOG, raknet_used=["01", "02"])
        output = render(README, catalog, {1}, {1, 3})
        svg = ET.fromstring(output["assets/raknet_coverage.svg"])
        self.assertEqual(by_style(svg), {
            (script["GREEN"], None): ["01 Known"],
            (script["GRAY"], script["GREEN"]): ["03 RakNet message"],
            (script["GRAY"], None): ["02 Pending"],
        })

    def test_native_collection(self):
        """Native markers never enter RakNet, reference or captured game sets."""
        def mark_tests(command, *, cwd, env, check):
            """Produce distinct marker directories without executing Cargo."""
            self.assertEqual(command[:2], ["cargo", "test"])
            self.assertEqual(cwd, script["ROOT"])
            self.assertTrue(check)
            root = Path(env["RUZOID_PACKET_COVERAGE"])
            for name in ("game-31", "raknet-1", "reference-32", "native-31", "native-32", "native-33"):
                (root / name).mkdir()

        with patch("subprocess.run", side_effect=mark_tests):
            self.assertEqual(script["collect"](), ({31}, {1}, {32}, {31, 32, 33}))

    def test_native_prefixes(self):
        """Only passing native tests earn blue outlines, irrespective of server use."""
        catalog = dict(CATALOG, raknet_used=["01", "02"], unverified={"02": "Pending", "03": "Other"})
        output = render(README, catalog, {1}, {1}, native={2, 3})
        report = output["README.md"]
        self.assertIn("1 transport-tested ID, 2 native-only prefixes", report)
        self.assertIn("offline prefix tests only", report)
        svg = ET.fromstring(output["assets/raknet_coverage.svg"])
        self.assertEqual(by_style(svg), {
            (script["GREEN"], None): ["01 Known"],
            (script["GRAY"], script["BLUE"]): ["02 Pending", "03 Other"],
        })
        self.assertNotIn("1/3", output["assets/raknet_coverage.svg"])
        empty = render(report, catalog, {1}, {1})
        self.assertNotIn("native-only", empty["README.md"])
        self.assertNotIn("offline prefix", empty["README.md"])
        svg = ET.fromstring(empty["assets/raknet_coverage.svg"])
        self.assertEqual(by_style(svg)[script["GRAY"], None], ["02 Pending", "03 Other"])
        self.assertEqual(empty["assets/packet_coverage.svg"], output["assets/packet_coverage.svg"])

    def test_caption_clearance(self):
        """Align the single transport count with the game legend below six rows."""
        output = render(README, CATALOG, {1}, set(range(3, 24)), native={2})
        svg = ET.fromstring(output["assets/raknet_coverage.svg"])
        game = ET.fromstring(output["assets/packet_coverage.svg"])
        self.assertEqual(svg.get("height"), game.get("height"))
        bottom = max(int(node.get("y")) + 16 for node in svg.findall("{*}g/{*}use"))
        captions = svg.findall("{*}text[@class='count']")
        self.assertEqual([node.text for node in captions], ["21 tested"])
        baseline = int(captions[0].get("y"))
        self.assertEqual(baseline, int(game.findall("{*}text[@class='count']")[-1].get("y")))
        _, top, _, height = map(int, svg.get("viewBox").split())
        self.assertGreaterEqual(baseline - 16 - bottom, 8)
        self.assertGreaterEqual(top + height - baseline, 8)

    def test_native_overlap(self):
        """A transport result supersedes a matching prefix without counting it twice."""
        catalog = dict(CATALOG, raknet_used=["01"], unverified={"02": "Promoted", "03": "Other"})
        output = render(README, catalog, {1}, {1, 2}, native={2, 3})
        self.assertEqual(output, render(README, catalog, {1}, {1, 2}, native={3}))
        self.assertIn("2 transport-tested IDs, 1 native-only prefix", output["README.md"])
        svg = ET.fromstring(output["assets/raknet_coverage.svg"])
        self.assertEqual(by_style(svg), {
            (script["GREEN"], None): ["01 Known"],
            (script["GRAY"], script["GREEN"]): ["02 Promoted"],
            (script["GRAY"], script["BLUE"]): ["03 Other"],
        })
        for invalid in [{-1}, {256}, {4}]:
            with self.assertRaises(ValueError):
                render(README, catalog, {1}, {1}, native=invalid)

    def test_invalid_inputs(self):
        """Reject missing results, bad IDs and unsafe README boundaries."""
        for game, raknet in [(set(), {1}), ({1}, set()), ({306}, {1}), ({1}, {256})]:
            with self.assertRaises(ValueError):
                render(README, CATALOG, game, raknet)
        for text in ["", README * 2, script["END"] + script["START"]]:
            with self.assertRaises(ValueError):
                render(text, CATALOG, {1}, {1})
