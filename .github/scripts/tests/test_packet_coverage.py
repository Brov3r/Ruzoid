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


def game_grid(svg):
    """Select only the game packet cells inside the combined dashboard."""
    return svg.find("{*}g[@id='game']/{*}g")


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
        groups = by_style(game_grid(svg))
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
        groups = by_style(game_grid(svg))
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
        self.assertEqual(by_style(game_grid(svg)), {
            (green, None): ["Packet 0"],
            (gray, green): ["Example & test"],
            (gray, blue): ["Packet 2"],
            (gray, None): ["Packet 3"],
        })
        self.assertFalse(svg.findall(".//{*}g/{*}path"))
        self.assertEqual(len(game_grid(svg).findall("{*}g/{*}use")), 4)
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
        before = ET.fromstring(output["assets/packet_coverage.svg"])
        after = ET.fromstring(empty["assets/packet_coverage.svg"])
        self.assertEqual(ET.tostring(before.find("{*}g[@id='game']")),
                         ET.tostring(after.find("{*}g[@id='game']")))
        self.assertNotEqual(ET.tostring(before.find("{*}g[@id='raknet']")),
                            ET.tostring(after.find("{*}g[@id='raknet']")))
        self.assertEqual(by_style(after.find("{*}g[@id='raknet']/{*}g")), by_style(svg))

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
        self.assertEqual(baseline, int(game.findall("{*}g[@id='game']/{*}text[@class='count']")[-1].get("y")))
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

class ReadinessTests(unittest.TestCase):
    """Keep live outcomes, server tests, routing and packet evidence distinct."""

    def test_feature_evidence(self):
        """Read the repository checklist and reject untested or ambiguous qualifications."""
        path = script["ROOT"] / "docs/READINESS.md"
        report = path.read_text(encoding="utf-8")
        version = script["tomllib"].loads(
            (path.parent / "protocol/coverage.toml").read_text(encoding="utf-8")
        )["version"]
        passed = {
            "module::" + row.split("[")[1].split("]")[0]
            for row in report.splitlines() if "| Test |" in row
        }
        parse = script["readiness_rows"]
        rows = parse(report, version, passed)
        self.assertEqual(len(rows), sum(line.startswith("| ") for line in report.splitlines()) - 2)
        self.assertTrue(any(status == "Live" for _, _, status in rows))
        first = next(line for line in report.splitlines() if "| Test |" in line)
        for invalid in (
            report.replace(first, first + "\n" + first),
            report.replace(first, "| malformed |"),
            report.replace(first, first.replace(" Test ", " Unknown ")),
            report.replace(first, first.replace("../crates/", "../absent/")),
            report.replace(version, "different"),
        ):
            with self.assertRaises(ValueError):
                parse(invalid, version, passed)
        with self.assertRaises(ValueError):
            parse(report, version, set())
        with self.assertRaises(ValueError):
            parse(report, version, passed | {"other::" + next(iter(passed)).split("::")[-1]})

    def test_server_results(self):
        """Only successful server tests can back an offline claim."""
        output = "test x::ok_case ... ok\ntest x::ignored_case ... ignored\ntest result: ok. 1 passed\n"
        with patch("subprocess.run") as run:
            run.return_value.stdout = output
            self.assertEqual(script["server_tests"](), {"x::ok_case"})
            self.assertIn("server", run.call_args.args[0])
            self.assertTrue(run.call_args.kwargs["check"])
            run.return_value.stdout = "test x::ignored_case ... ignored\n"
            with self.assertRaises(ValueError):
                script["server_tests"]()

    def test_runtime_table(self):
        """Read only the first column and reject invalid references or repeated paths."""
        row = "| [1](packets/game-001-One.md), [3](packets/game-003-Three.md) | [2](other) | note |"
        text = f"## Runtime routing\n{row}\n## Next\n{row}"
        parse = script["source_routes"]
        self.assertEqual(parse(text, 4), {1, 3})
        for invalid in ("", text.replace("001", "002"), text.replace(row, row + "\n" + row)):
            with self.assertRaises(ValueError):
                parse(invalid, 4)
        with self.assertRaises(ValueError):
            parse(text, 3)

    def test_coverage_is_not_gameplay(self):
        """A newly captured or routed packet cannot turn a server test into a live result."""
        checks = [("Play & save", "Play <once>", "Live"), ("Play & save", "Save", "Test"),
                  ("World", "Build", "Partial"), ("World", "Fire", "Missing")]
        options = dict(scenarios=checks, source_paths={2})
        catalog = dict(CATALOG, game_count=4)
        first = render(README, catalog, {0, 1}, {1}, {0, 2, 3}, {0}, **options)
        self.assertEqual(render(first["README.md"], catalog, {1, 0}, {1}, {2, 3}, {0}, **options), first)
        svg = ET.fromstring(first["assets/packet_coverage.svg"])
        self.assertIn("1/4 confirmed in game (25.0%)", first["README.md"])
        self.assertIn("2/4 (50.0%)", first["README.md"])
        self.assertNotIn("0 remaining", first["README.md"])
        self.assertIn("Play <once>", "".join(svg.itertext()))
        self.assertEqual(len(game_grid(svg).findall(".//{*}use/{*}title")), 4)
        promoted = render(README, catalog, {0, 1, 2}, {1}, {2, 3}, {0, 2}, **options)
        self.assertIn("1/4 confirmed in game (25.0%)", promoted["README.md"])
        self.assertIn("2/4 (50.0%)", promoted["README.md"])
        self.assertIn("2 without a handler", promoted["README.md"])
        self.assertNotEqual(first["assets/packet_coverage.svg"], promoted["assets/packet_coverage.svg"])
        with self.assertRaises(ValueError):
            render(README, catalog, {0}, {1}, {3}, {0}, **options)

    def test_transparent_dashboard(self):
        """Keep both themes transparent so the host page supplies the background."""
        output = render(README, CATALOG, {1}, {1}, scenarios=[("Entry", "Join", "Live")])
        chart = ET.fromstring(output["assets/packet_coverage.svg"])
        self.assertFalse(chart.findall(".//{*}rect[@width='100%']"))
        styles = "".join(node.text for node in chart.findall("{*}style"))
        self.assertIn("prefers-color-scheme: dark", styles)
        self.assertNotIn("background", styles)

    def test_raknet_on_left(self):
        """Share the exact standalone transport cells and leave gameplay counts independent."""
        catalog = dict(CATALOG, game_count=4, raknet_used=["01"])
        scenarios = [("Play", "Join", "Live"), ("Play", "Trade", "Test")]
        output = render(README, catalog, {0, 1}, {1}, {2, 3}, {0}, {2}, scenarios=scenarios)
        combined = ET.fromstring(output["assets/packet_coverage.svg"])
        transport = combined.find("{*}g[@id='raknet']")
        game = combined.find("{*}g[@id='game']")
        self.assertIsNotNone(transport)
        self.assertIsNotNone(game)
        self.assertLess(float(transport.find("{*}text").get("x")), float(game.find("{*}text").get("x")))
        standalone = ET.fromstring(output["assets/raknet_coverage.svg"])
        self.assertEqual(by_style(transport.find("{*}g")), by_style(standalone))
        self.assertEqual(len(game.findall(".//{*}use/{*}title")), 4)
        self.assertIn("1 tested", "".join(transport.itertext()))
        self.assertIn("1 native", "".join(transport.itertext()))
        self.assertIn("1/4 (25.0%)", "".join(game.itertext()))
        self.assertIn("1/2 confirmed in game (50.0%)", "".join(combined.itertext()))
        self.assertNotIn("<image", output["assets/packet_coverage.svg"])
        promoted = render(README, catalog, {0, 1}, {1, 2}, {2, 3}, {0}, {2}, scenarios=scenarios)
        updated = ET.fromstring(promoted["assets/packet_coverage.svg"])
        for section in ("readiness", "game"):
            selector = f"{{*}}g[@id='{section}']"
            self.assertEqual(ET.tostring(combined.find(selector)), ET.tostring(updated.find(selector)))
        self.assertIn("2 tested", "".join(updated.find("{*}g[@id='raknet']").itertext()))
