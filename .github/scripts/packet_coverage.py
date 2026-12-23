"""Rebuild README charts from distinct captured and source-derived test results."""

import os
import re
import subprocess
import tempfile
import tomllib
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
        lines.append(
            f'        <use href="#{shape}" x="{left + col * 16}" y="{row * 16}">'
            f'<title>{escape(label)}</title></use>'
        )
    if not lines:
        return ""
    return f'    <g {style}>\n' + "\n".join(lines) + "\n    </g>"


def chart(title, description, width, body):
    """Return a self-contained SVG with a shared baseline in both themes."""
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -34 {width} 164" width="{width}" height="164" role="img" aria-labelledby="title description">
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
{body}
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


def render(readme, catalog, game, raknet, reference=frozenset(), used=frozenset(), native=frozenset()):
    """Render the two grids and replace only the marked README section."""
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
    active = game & used
    tested = game - used
    percent = f"{covered / total:.1%}"
    labels = catalog["game"]
    summary = f"{covered} of {total} covered ({percent}), {remaining} remaining"
    if derived:
        summary = f"{covered} of {total} fixture-tested ({percent}), {len(derived)} source-only, {remaining} remaining"
    columns = (total + 5) // 6
    width = 20 + columns * 16
    groups, legend = [], []
    for x, style, ids, status in (
        (20, UNIMPLEMENTED, untested, "Not implemented"),
        (244, SOURCE, derived, "Source only"),
        (432, TESTED, tested, "Tested, unused"),
        (636, ACTIVE, active, "Tested and used"),
    ):
        entries = [(i, labels.get(str(i), f"Packet {i}")) for i in sorted(ids)]
        if entries:
            groups.append(cells(entries, columns, 20, style))
        shape = "outlined" if style in (SOURCE, TESTED) else "cell"
        legend.append(
            f'    <use href="#{shape}" x="{x}" y="108" {style}/>\n'
            f'    <text class="count" x="{x + 22}" y="122">{status} · {len(ids)}</text>'
        )
    grid = "\n".join(groups + legend)
    game_svg = chart(
        f"Vanilla packet coverage for Project Zomboid Build {version}",
        f"{summary}. {len(active)} tested and used, {len(tested)} tested but unused.",
        width,
        f'''    <path d="M1 -28V94" stroke="{GRAY}" stroke-opacity=".4"/>
    <text x="22" y="-12">Game packets</text>
    <text x="{width - 2}" y="-12" text-anchor="end" class="count">{covered}/{total} tested on captured bytes ({percent})</text>
{grid}''',
    )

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
    rak_svg = chart(
        f"RakNet message coverage for Project Zomboid Build {version}",
        rak_summary + ".",
        rak_width,
        f'    <text x="{center}" y="-12" text-anchor="middle">RakNet</text>\n'
        f'    <text x="{center}" y="122" text-anchor="middle" class="count">{len(raknet)} tested</text>\n'
        + "\n".join(groups),
    )

    left = round(100 * rak_width / (width + rak_width), 3)
    section = f'''{START}
<p><img width="{left:g}%" src="./assets/raknet_coverage.svg" alt="RakNet — {rak_summary}"><img width="{100-left:g}%" src="./assets/packet_coverage.svg" alt="Game packets — {summary}. {len(active)} tested and used, {len(tested)} tested but unused."></p>

<sub>One square per ID. **{len(active)}/{total} ({len(active) / total:.1%})** game IDs have both [captured tests](./docs/protocol/VERSION.md#readme-packet-coverage) and a [server path](./docs/protocol/REGISTRY.md#all-registry-entries), including partial handling. [RakNet](./docs/protocol/packets/README.md#message-coverage) · {rak_note}.</sub>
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
    files = render((ROOT / "README.md").read_text(encoding="utf-8"), catalog, game, raknet, reference, used, native)
    for name, content in files.items():
        path = ROOT / name
        if not path.exists() or path.read_text(encoding="utf-8") != content:
            path.write_text(content, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
