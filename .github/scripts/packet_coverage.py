"""Rebuild the README charts from successful protocol fixture tests."""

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
GREEN, GRAY, AMBER = "#26a641", "#9299a3", "#d59216"


def collect():
    """Run the tests in a fresh collection session, discarding partial runs."""
    with tempfile.TemporaryDirectory() as output:
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "protocol", "--tests"],
            cwd=ROOT, env=dict(os.environ, RUZOID_PACKET_COVERAGE=output), check=True,
        )
        ids = {"game": set(), "raknet": set()}
        for marker in Path(output).iterdir():
            kind, number = marker.name.split("-")
            ids[kind].add(int(number))
        return ids["game"], ids["raknet"]


def cells(entries, columns, left=0):
    """Place each (position, label) in a 16-unit square on the grid."""
    lines = []
    for index, label in entries:
        row, col = divmod(index, columns)
        lines.append(
            f'        <use href="#cell" x="{left + col * 16}" y="{row * 16}">'
            f'<title>{escape(label)}</title></use>'
        )
    return "\n".join(lines)


def chart(title, description, width, body):
    """Return a self-contained SVG with a shared baseline in both themes."""
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -34 {width} 130" width="{width}" height="130" role="img" aria-labelledby="title description">
    <title id="title">{escape(title)}</title>
    <desc id="description">{escape(description)}</desc>
    <defs>
        <rect id="cell" x="2" y="2" width="12" height="12" rx="2"/>
        <pattern id="grid" width="16" height="16" patternUnits="userSpaceOnUse">
            <use href="#cell" fill="{GRAY}" fill-opacity=".4"/>
        </pattern>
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


def render(readme, catalog, game, raknet):
    """Render the two grids and replace only the marked README section."""
    version = catalog["version"]
    total = catalog["game_count"]
    if not game or not raknet:
        raise ValueError("Missing game or RakNet test results")
    if not game <= set(range(total)) or not raknet <= set(range(256)):
        raise ValueError("Packet ID outside the target build")
    if readme.count(START) != 1 or readme.count(END) != 1 or readme.index(END) < readme.index(START):
        raise ValueError("Expected one ordered pair of README coverage markers")

    covered = len(game)
    remaining = total - covered
    percent = f"{covered / total:.1%}"
    labels = catalog["game"]
    vanilla = [(i, labels.get(str(i), f"Packet {i}")) for i in sorted(game)]
    columns = (total + 5) // 6
    width = 20 + columns * 16
    full_rows, tail = divmod(total, columns)
    game_svg = chart(
        f"Vanilla packet coverage for Project Zomboid Build {version}",
        f"{covered} packet types with at least one supported variant, {remaining} remaining.",
        width,
        f'''    <path d="M1 -28V94" stroke="{GRAY}" stroke-opacity=".4"/>
    <text x="22" y="-12">Vanilla</text>
    <text x="{width - 2}" y="-12" text-anchor="end" class="count">{covered} / {total} · {percent}</text>
    <g transform="translate(20)">
        <rect width="{columns * 16}" height="{full_rows * 16}" fill="url(#grid)"/>
        <rect y="{full_rows * 16}" width="{tail * 16}" height="16" fill="url(#grid)"/>
    </g>
    <g fill="{GREEN}">
{cells(vanilla, columns, 20)}
    </g>''',
    )

    names = {int(k, 16): v for k, v in catalog["raknet"].items()}
    pending = {int(k, 16): v for k, v in catalog["unverified"].items()}
    if names.keys() & pending.keys():
        raise ValueError("Conflicting RakNet ID categories")
    missing = names.keys() - raknet
    unknown = pending.keys() - raknet
    names.update(pending)
    columns = max(4, (len(names.keys() | raknet) + 5) // 6)
    rak_width = columns * 16 + 50
    groups = []
    offset = 0
    for color, ids in ((GREEN, raknet), (GRAY, missing), (AMBER, unknown)):
        if ids:
            entries = [(i, f"{n:02x} {names.get(n, 'RakNet message')}") for i, n in enumerate(sorted(ids), offset)]
            groups.append(f'    <g fill="{color}">\n{cells(entries, columns, 16)}\n    </g>')
            offset += len(ids)
    rak_summary = f"{len(raknet)} covered, {len(unknown)} unverified"
    if missing:
        rak_summary += f", {len(missing)} uncovered"
    rak_svg = chart(
        f"RakNet message coverage for Project Zomboid Build {version}",
        rak_summary + ".",
        rak_width,
        f'    <text x="{16 + columns * 8}" y="-12" text-anchor="middle">RakNet</text>\n' + "\n".join(groups),
    )

    left = round(100 * rak_width / (width + rak_width), 3)
    gap = f"{remaining} vanilla" + (f", {len(missing)} RakNet" if missing else "")
    section = f'''{START}
<p><img width="{left:g}%" src="./assets/raknet_coverage.svg" alt="RakNet — {rak_summary}"><img width="{100-left:g}%" src="./assets/packet_coverage.svg" alt="Vanilla — {covered} of {total} covered ({percent}), {remaining} remaining"></p>

<sub>🟩 At least one variant supported ({len(raknet)} RakNet, {covered} vanilla) &nbsp; ⬜ Uncovered ({gap}) &nbsp; 🟨 [{len(unknown)} unverified RakNet IDs](./docs/protocol/packets/README.md#message-coverage)</sub>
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
    game, raknet = collect()
    files = render((ROOT / "README.md").read_text(encoding="utf-8"), catalog, game, raknet)
    for name, content in files.items():
        path = ROOT / name
        if not path.exists() or path.read_text(encoding="utf-8") != content:
            path.write_text(content, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
