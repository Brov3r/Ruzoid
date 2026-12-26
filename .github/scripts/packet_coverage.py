"""Rebuild the server readiness and protocol charts from reviewed evidence and tests."""

import os
import re
import subprocess
import tempfile
import tomllib
from collections import Counter
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
START = "<!-- packet-coverage:start -->"
END = "<!-- packet-coverage:end -->"
GREEN, GRAY, BLUE = "#26a641", "#9299a3", "#43a6ed"
UNIMPLEMENTED = f'fill="{GRAY}" fill-opacity=".4"'
SOURCE = f'{UNIMPLEMENTED} stroke="{BLUE}" stroke-width="2"'
TESTED = f'{UNIMPLEMENTED} stroke="{GREEN}" stroke-width="2"'
ACTIVE = f'fill="{GREEN}"'


# Ordered colors also define the numeric columns on the chart.
STATES = {
    "Live": ("In game", "#20966a"),
    "Test": ("Test only", "#4685df"),
    "Partial": ("Partial", "#d79935"),
    "Missing": ("Missing", "#99a4b3"),
}
ROUTED = 'fill="#4685df"'


def server_tests():
    """Run the actual tick and persistence tests and retain only successful cases."""
    try:
        result = subprocess.run(
            ["cargo", "test", "--locked", "-p", "server", "--bin", "Ruzoid", "--",
             "--format", "pretty", "--color", "never"],
            cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8", errors="replace",
        )
    except subprocess.CalledProcessError as error:
        failed = re.findall(r"^test ([\w:]+) \.\.\. FAILED$", error.stdout or "", re.MULTILINE)
        raise RuntimeError(f"Ruzoid checks failed: {', '.join(failed) or 'see Cargo diagnostics'}") from error
    passed = set(re.findall(r"^test ([\w:]+) \.\.\. ok$", result.stdout, re.MULTILINE))
    if not passed or "test result: ok." not in result.stdout:
        raise ValueError("Incomplete Ruzoid server test results")
    return passed


def source_routes(registry, total):
    """Read reviewed source-derived paths without crediting unrelated packet links."""
    _, marker, body = registry.partition("## Runtime routing\n")
    rows = body.split("\n## ", 1)[0].splitlines()
    result = set()
    for row in rows:
        if not row.startswith("| ["):
            continue
        for link in row.split("|")[1].strip().split(", "):
            match = re.fullmatch(r"\[(\d+)\]\(packets/game-(\d{3})-[\w-]+\.md\)", link)
            if not match or int(match[1]) != int(match[2]):
                raise ValueError(f"Bad runtime reference {link}")
            number = int(match[1])
            if number >= total or number in result:
                raise ValueError(f"Duplicate or invalid runtime ID {number}")
            result.add(number)
    if not marker or not result:
        raise ValueError("Missing runtime routing table")
    return result


def readiness_rows(report, version, passed):
    """Validate the versioned goals and their evidence before drawing the chart."""
    intro, marker, table = report.partition("## Acceptance checks\n")
    if not marker or f"**Build {version}**" not in intro:
        raise ValueError("Review acceptance checks for the target build")
    header, separator, *rows = table.strip().splitlines()
    if header != "| Area | Player goal | Status | Evidence or limitation |" or separator != "| --- | --- | --- | --- |":
        raise ValueError("Unexpected readiness table format")
    names = Counter(name.rsplit("::", 1)[-1] for name in passed)
    checks, seen = [], set()
    for row in rows:
        fields = [cell.strip() for cell in row.strip("|").split("|")]
        if len(fields) != 4 or not all(fields) or not row.startswith("| ") or not row.endswith(" |"):
            raise ValueError(f"Invalid readiness row {row}")
        area, goal, status, evidence = fields
        if status not in STATES or goal in seen or len(area) > 22:
            raise ValueError(f"Unknown status, duplicate goal or long area for {goal}")
        seen.add(goal)
        link = re.fullmatch(r"\[([^]]+)\]\(([^)#]+)(?:#([\w-]+))?\)", evidence)
        if not link:
            raise ValueError(f"Missing evidence for {goal}")
        name, relative, anchor = link.groups()
        path = (ROOT / "docs" / relative).resolve()
        if not path.is_relative_to(ROOT) or not path.is_file():
            raise ValueError(f"Unknown evidence path {relative}")
        content = path.read_text(encoding="utf-8")
        if status == "Test":
            if (not path.is_relative_to(ROOT / "crates/server/tests") or names[name] != 1
                    or not re.search(rf"\bfn {re.escape(name)}\(", content)):
                raise ValueError(f"Expected one passing server test for {goal}: {name}")
        elif path.suffix != ".md" or (anchor and anchor not in {
            re.sub(r"[^\w -]", "", title.lower()).replace(" ", "-")
            for title in re.findall(r"^#+ (.+)$", content, re.MULTILINE)
        }):
            raise ValueError(f"Missing review note for {goal}")
        checks.append((area, goal, status))
    if not checks:
        raise ValueError("Missing acceptance checks")
    return checks


def collect():
    """Run the tests in a fresh collection session, discarding partial runs."""
    with tempfile.TemporaryDirectory() as output:
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "protocol", "--tests"],
            cwd=ROOT, env=dict(os.environ, RUZOID_PACKET_COVERAGE=output), check=True,
        )
        ids = {"game": set(), "raknet": set(), "reference": set(), "native": set()}
        for marker in Path(output).iterdir():
            kind, number = marker.name.split("-")
            ids[kind].add(int(number))
        return ids["game"], ids["raknet"], ids["reference"], ids["native"]


def cells(entries, columns, left, style):
    """Render a status group with the same outer cell size for every style."""
    shape = "outlined" if style in (SOURCE, TESTED) else "cell"
    lines = []
    for index, label in entries:
        row, col = divmod(index, columns)
        x = left + col * 16
        lines.append(
            f'        <use href="#{shape}" x="{x}" y="{row * 16}">'
            f'<title>{escape(label)}</title></use>'
        )
    if not lines:
        return ""
    return f'    <g {style}>\n' + "\n".join(lines) + "\n    </g>"


def readiness_panel(version, scenarios):
    """Draw the selected goals with a common numeric legend and one row per area."""
    if not scenarios:
        return "", 0, ""
    areas = {}
    totals = Counter()
    for area, goal, status in scenarios:
        areas.setdefault(area, []).append((status, goal))
        totals[status] += 1
    total = len(scenarios)
    summary = f"{totals['Live']}/{total} confirmed in game ({totals['Live'] / total:.1%})"
    height = 152 + len(areas) * 35
    lines = [
        '    <style>',
        '        .zero {opacity:.65}',
        '        .value,.zero {font-size:16px;font-variant-numeric:tabular-nums}',
        '    </style>',
        f'    <g transform="translate(0 {-34-height})" id="readiness">',
        '        <text x="20" y="33" style="font-size:22px;font-weight:700">Server readiness</text>',
        f'        <text x="218" y="32" class="count">Build {escape(version)}</text>',
        f'        <text x="814" y="32" text-anchor="end">{summary}</text>',
        '        <text x="20" y="72" class="count">Gameplay scenarios</text>',
    ]
    centers = [464, 568, 670, 771]
    for center, (label, color) in zip(centers, STATES.values(), strict=True):
        lines.append(f'        <rect x="{center-46}" y="61" width="10" height="10" rx="2" fill="{color}"/>')
        lines.append(f'        <text x="{center-30}" y="72" class="count" style="font-size:15px">{label}</text>')

    for i, (area, entries) in enumerate(areas.items()):
        y = 106 + i * 35
        lines.append(f'        <text x="20" y="{y}" style="font-size:16px">{escape(area)}</text>')
        counts = Counter(status for status, _ in entries)
        # Each segment is one goal. The row width stays fixed across different sample sizes.
        step = 188 / len(entries)
        for j, (status, goal) in enumerate(sorted(entries, key=lambda row: list(STATES).index(row[0]))):
            label, color = STATES[status]
            x = 214 + j * step
            lines.append(
                f'        <rect x="{x:.2f}" y="{y-11}" width="{step * .93:.2f}" height="12" rx="2" '
                f'fill="{color}"><title>{escape(area)} · {escape(goal)} · {label}</title></rect>'
            )
        for center, status in zip(centers, STATES, strict=True):
            lines.append(f'        <text x="{center}" y="{y}" text-anchor="middle" '
                         f'class="{"value" if counts[status] else "zero"}">{counts[status]}</text>')

    y = height - 38
    lines.append(f'        <path d="M20 {y-24}H816 M20 {y+19}H816" stroke="{GRAY}" stroke-opacity=".42"/>')
    lines.append(f'        <text x="20" y="{y}">All scenarios</text>')
    x = 214
    for center, (status, (_, color)) in zip(centers, STATES.items(), strict=True):
        width = 186 * totals[status] / total
        lines.append(f'        <rect x="{x:.2f}" y="{y-11}" width="{width:.2f}" height="12" fill="{color}"/>')
        lines.append(f'        <text x="{center}" y="{y}" text-anchor="middle">{totals[status]}</text>')
        x += width
    lines.append("    </g>")
    details = ", ".join(f"{totals[s]} {name.lower()}" for s, (name, _) in STATES.items() if s != "Live")
    return "\n".join(lines), height, f"{summary}, {details}. "


def chart(title, description, width, body, panel="", extra=0):
    """Return a responsive chart with an optional readiness panel above the grid."""
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 {-34-extra} {width} {164+extra}" width="{width}" height="{164+extra}" role="img" aria-labelledby="title description">
    <title id="title">{escape(title)}</title>
    <desc id="description">{escape(description)}</desc>
    <defs>
        <rect id="cell" x="2" y="2" width="12" height="12" rx="2"/>
        <rect id="outlined" x="3" y="3" width="10" height="10" rx="1"/>
    </defs>
    <style>
        text {{ font: 600 18px "Segoe UI", sans-serif; fill: #24292f; }}
        .count {{ font-size: 16px; fill: #59636e; }}
        @media (prefers-color-scheme: dark) {{
            text {{ fill: #e6edf3; }}
            .count {{ fill: #adbac7; }}
        }}
    </style>
{panel}{body}
</svg>
'''


def server_ids(registry, total):
    """Read the reviewed Server column, rejecting incomplete or ambiguous audits."""
    rows = {}
    for line in registry.splitlines():
        if not re.match(r"^\| \d+ \|", line):
            continue
        fields = [cell.strip() for cell in line.strip("|").split("|")]
        if len(fields) != 8:
            raise ValueError(f"Unexpected registry row for ID {fields[0]}")
        number = int(fields[0])
        if number in rows or fields[-1] not in {"Used", "–"}:
            raise ValueError(f"Duplicate ID or unknown server status for {number}")
        rows[number] = fields[-1] == "Used"
    if rows.keys() != set(range(total)):
        raise ValueError("Incomplete registry audit for this build")
    return {i for i, used in rows.items() if used}


def transport_chart(catalog, raknet, native, scale):
    """Use one set of transport cells for the standalone file and the left column."""
    version = catalog["version"]
    names = {int(k, 16): v for k, v in catalog["raknet"].items()}
    pending = {int(k, 16): v for k, v in catalog["unverified"].items()}
    if names.keys() & pending.keys():
        raise ValueError("Conflicting RakNet ID categories")
    # A transport fixture supersedes local binding evidence without double counting.
    native_only = native - raknet
    if not native_only <= pending.keys():
        raise ValueError("Unknown native notification prefix")
    missing = names.keys() - raknet
    unknown = pending.keys() - raknet - native_only
    names.update(pending)
    columns = max(4, (len(names.keys() | raknet) + 5) // 6)
    rak_width = columns * 16 + 50
    groups = []
    offset = 0
    rak_used = {int(k, 16) for k in catalog.get("raknet_used", [])}
    for style, ids in ((ACTIVE, raknet & rak_used), (TESTED, raknet - rak_used),
                       (SOURCE, native_only), (UNIMPLEMENTED, missing | unknown)):
        if ids:
            entries = [(i, f"{n:02x} {names.get(n, 'RakNet message')}") for i, n in enumerate(sorted(ids), offset)]
            groups.append(cells(entries, columns, 16, style))
            offset += len(ids)
    center = 16 + columns * 8
    rak_summary = f"{len(raknet)} covered, {len(unknown)} unverified"
    rak_note = f"{len(raknet)} transport-tested {'ID' if len(raknet) == 1 else 'IDs'}"
    if native_only:
        unit = "prefix" if len(native_only) == 1 else "prefixes"
        rak_summary = f"{rak_note}, {len(native_only)} native-only {unit}"
        rak_note = f"{rak_summary}. Blue outlines in the RakNet grid indicate offline prefix tests only"
        if unknown:
            rak_summary += f", {len(unknown)} unverified"
    if missing:
        rak_summary += f", {len(missing)} uncovered"
    transport_grid = "\n".join(groups)
    rak_svg = chart(
        f"RakNet message coverage for Project Zomboid Build {version}",
        rak_summary + ".",
        rak_width,
        f'    <text x="{center}" y="-12" text-anchor="middle">RakNet</text>\n'
        f'    <text x="{center}" y="122" text-anchor="middle" class="count">{len(raknet)} tested</text>\n'
        + transport_grid,
    )

    # Keep the divider fixed so a transport change cannot move the game grid.
    midpoint = 55
    scale = min(scale, 80 / (columns * 16))
    left = midpoint - center * scale
    count_y = 105 if native_only else 122
    embedded = [
        '    <g id="raknet" role="group" aria-label="RakNet transport">',
        f'        <text x="{midpoint}" y="-12" text-anchor="middle">RakNet</text>',
        f'        <g transform="translate({left:.3f} 4) scale({scale:.6f})">',
        transport_grid,
        '        </g>',
        f'        <text class="count" x="{midpoint}" y="{count_y}" text-anchor="middle" '
        f'style="font-size:14px">{len(raknet)} tested</text>',
    ]
    if native_only:
        embedded.append(
            f'        <text class="count" x="{midpoint}" y="122" text-anchor="middle" '
            f'style="font-size:14px">{len(native_only)} native</text>'
        )
    embedded.append('    </g>')
    return rak_svg, "\n".join(embedded), rak_summary, rak_note


def render(readme, catalog, game, raknet, reference=frozenset(), used=frozenset(), native=frozenset(),
           *, scenarios=(), source_paths=frozenset()):
    """Render acceptance checks and packet evidence, replacing only the marked README section."""
    version = catalog["version"]
    total = catalog["game_count"]
    if not game or not raknet:
        raise ValueError("Missing game or RakNet test results")
    if not (game | reference | used) <= set(range(total)) or not (raknet | native) <= set(range(256)):
        raise ValueError("Packet ID outside the target build")
    if readme.count(START) != 1 or readme.count(END) != 1 or readme.index(END) < readme.index(START):
        raise ValueError("Expected one ordered pair of README coverage markers")

    covered = len(game)
    # A real fixture always supersedes the reference-only marker for an ID.
    derived = reference - game
    untested = set(range(total)) - game - derived
    remaining = len(untested)
    if not source_paths <= game | reference:
        raise ValueError("A reviewed runtime path lacks a passing protocol test")
    active = game & (used | source_paths)
    routed = derived & source_paths
    tested = game - active
    handled = len(active | routed)
    route_summary = f"{handled}/{total} ({handled / total:.1%}) · {total-handled} without a handler"
    percent = f"{covered / total:.1%}"
    labels = catalog["game"]
    summary = f"{covered} of {total} covered ({percent})"
    if derived:
        summary = f"{covered} of {total} fixture-tested ({percent}), {len(derived)} source-only"
    if remaining:
        summary += f", {remaining} remaining"
    packet_note = f"{summary}. {len(active)} tested and used, {len(tested)} tested but unused."
    panel, extra, acceptance = readiness_panel(version, scenarios)
    columns = (total + 5) // 6
    width = max(836, 20 + columns * 16)
    game_left = 124
    span = width - game_left - 20
    scale = min(1, span / (columns * 16))
    rak_svg, transport, rak_summary, rak_note = transport_chart(catalog, raknet, native, scale)
    groups, legend = [], []
    categories = [
        (ACTIVE, active, "Routed + fixture"),
        (ROUTED, routed, "Routed + source"),
        (TESTED, tested, "Fixture only"),
        (SOURCE, derived - routed, "Source only"),
        (UNIMPLEMENTED, untested, "No test"),
    ]
    visible = [(style, ids, label) for style, ids, label in categories if ids]
    for n, (style, ids, status) in enumerate(visible):
        entries = [(i, labels.get(str(i), f"Packet {i}")) for i in sorted(ids)]
        groups.append(cells(entries, columns, 0, style))
        shape = "outlined" if style in (SOURCE, TESTED) else "cell"
        x = game_left + n * span // len(visible)
        size = 12 if len(visible) > 4 else 14
        legend.append(
            f'    <use href="#{shape}" x="{x}" y="108" {style}/>\n'
            f'    <text class="count" x="{x + 20}" y="122" style="font-size:{size}px">{status} · {len(ids)}</text>'
        )
    grid = "\n".join(groups)
    key = "\n".join(legend)
    game_svg = chart(
        f"Ruzoid server readiness, RakNet and game packets for Build {version}",
        f"{acceptance}RakNet · {rak_summary}. Game packet handlers {route_summary}. {packet_note}",
        width,
        f'''{transport}
    <path d="M106 -27V124" stroke="{GRAY}" stroke-opacity=".42"/>
    <g id="game" role="group" aria-label="Game packet handlers">
        <text x="{game_left}" y="-12">Game packet handlers</text>
        <text x="{width - 20}" y="-12" text-anchor="end" class="count">{route_summary}</text>
        <g transform="translate({game_left} 4) scale({scale:.6f})">
{grid}
        </g>
{key}
    </g>''',
        panel + "\n" if panel else "", extra,
    )

    section = f'''{START}
<img width="100%" src="./assets/packet_coverage.svg" alt="{acceptance}RakNet · {rak_summary}. Game packet handlers {route_summary}. {packet_note}">

[Scenario evidence](./docs/READINESS.md) · [Packet audit](./docs/protocol/REGISTRY.md#runtime-routing) · [RakNet chart](./assets/raknet_coverage.svg "{rak_summary}")

<sub>Only observed stock-client results count toward the scenario percentage. The [packet grid](./docs/protocol/VERSION.md#readme-packet-coverage) includes partial handlers and explicit refusals. [RakNet](./docs/protocol/packets/README.md#message-coverage) · {rak_note}.</sub>
{END}'''
    return {
        "assets/packet_coverage.svg": game_svg,
        "assets/raknet_coverage.svg": rak_svg,
        "README.md": readme.partition(START)[0] + section + readme.partition(END)[2],
    }


def main():
    """Update the public files only after the build and fixture checks pass."""
    with (ROOT / "docs/protocol/coverage.toml").open("rb") as source:
        catalog = tomllib.load(source)
    target = (ROOT / "docs/protocol/VERSION.md").read_text(encoding="utf-8")
    version = re.search(r"\*\*Build (\d+\.\d+\.\d+)\*\*", target)
    if not version or version[1] != catalog["version"]:
        raise ValueError("Review the packet catalog for the target game version")
    game, raknet, reference, native = collect()
    registry = (ROOT / "docs/protocol/REGISTRY.md").read_text(encoding="utf-8")
    used = server_ids(registry, catalog["game_count"])
    reviewed = source_routes(registry, catalog["game_count"])
    report = (ROOT / "docs/READINESS.md").read_text(encoding="utf-8")
    scenarios = readiness_rows(report, catalog["version"], server_tests())
    files = render((ROOT / "README.md").read_text(encoding="utf-8"), catalog, game, raknet,
                   reference, used, native, scenarios=scenarios, source_paths=reviewed)
    for name, content in files.items():
        path = ROOT / name
        if not path.exists() or path.read_text(encoding="utf-8") != content:
            path.write_text(content, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
