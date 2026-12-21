"""Group release commits since the previous version tag for GitHub Releases."""

import os
import re
import subprocess


def git(*args):
    """Return UTF-8 output from a successful Git command."""
    return subprocess.check_output(["git", *args], encoding="utf-8").strip()


def notes(subjects):
    """Format non-merge commit subjects in Conventional Commits groups."""
    headings = {
        "feat": "🚀 What's New",
        "fix": "🐛 Bug Fixes",
        "perf": "⚡ Performance",
        "refactor": "♻️ Refactoring",
        "test": "✅ Tests",
        "ci": "🤖 CI",
        "docs": "📝 Documentation",
        "build": "📦 Build",
        "chore": "🔧 Chores",
        "other": "📦 Other Changes",
    }
    groups = {key: [] for key in headings}
    for subject in subjects:
        match = re.fullmatch(r"([a-z]+)(?:\(([^)]+)\))?!?:\s+(.+)", subject)
        kind, scope, text = match.groups() if match else ("other", None, subject)
        if (kind, scope) == ("chore", "deps") or subject.lower().startswith("bump "):
            continue
        prefix = f"**{scope}** — " if scope else ""
        groups.get(kind, groups["other"]).append(f"- {prefix}{text[0].upper()}{text[1:]}")
    sections = [
        f"## {headings[key]}\n\n" + "\n".join(items)
        for key, items in groups.items() if items
    ]
    return "\n\n".join(sections) or "## 🔧 Maintenance\n\n- Dependency updates"


if __name__ == "__main__":
    tag = os.environ["GITHUB_REF_NAME"]
    previous = ""
    if git("show", "-s", "--format=%P", "HEAD"):
        previous = git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*", "--always", "HEAD^")
        if not previous.startswith("v"):
            previous = ""
    commits = f"{previous}..HEAD" if previous else "HEAD"
    print(notes(git("log", "--no-merges", "--format=%s", commits).splitlines()))
    if previous:
        repo = os.environ["GITHUB_REPOSITORY"]
        print(f"\n---\n\n[Full changelog](https://github.com/{repo}/compare/{previous}...{tag})")
