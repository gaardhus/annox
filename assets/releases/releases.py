#!/usr/bin/env python3
"""Render CHANGELOG.md into the site's release notes page.

`just site` runs this. git-cliff writes CHANGELOG.md (see cliff.toml), so it uses only
a little Markdown: release and group headings, list items with an optional scope, links,
and code. This handles exactly that and stops at any other line, so that a change to the
changelog's format fails the site build instead of publishing a garbled page.
"""

import datetime
import html
import re
import sys
from pathlib import Path

REPO = "https://github.com/gaardhus/annox"
USAGE = "usage: releases.py CHANGELOG.md OUT.html"
TEMPLATE = Path(__file__).with_name("releases.html")
PLACEHOLDER = "<!-- releases -->\n"

RELEASE = re.compile(r"## \[(\d+\.\d+\.\d+)\]\((\S+)\) - (\d{4}-\d{2}-\d{2})")
GROUP = re.compile(r"### (\S.*)")
ITEM = re.compile(r"- (?:\*\(([^)]+)\)\* )?(\S.*)")
LINK = re.compile(r"\[([^\]]+)\]\(([^)\s]+)\)")

# What each commit scope is called on the page, in the order the scopes are shown within
# a group. A scope that isn't listed is shown as it is, after these.
SCOPES = {
    "cli": "CLI",
    "core": "Core",
    "lsp": "Language server",
    "mcp": "MCP server",
    "sync": "Sync",
    "nvim": "Neovim",
    "vscode": "VS Code",
    "zed": "Zed",
    "editors": "Editors",
    "skill": "Agent skill",
    "install": "Installer",
    "spec": "Spec",
    "anchoring": "Anchoring",
    "examples": "Examples",
    "readme": "README",
    "intro": "Intro",
    "site": "Website",
}


def parse(text):
    """Return the releases, newest first, as (version, diff, date, groups) tuples,
    with each group a (name, items) pair and each item a (scope, message) pair."""
    lines = text.splitlines()
    try:
        # Everything up to the Unreleased heading is the file's own header.
        start = lines.index("## [Unreleased]") + 1
    except ValueError:
        sys.exit("CHANGELOG.md has no '## [Unreleased]' heading")

    releases = []
    for number, line in enumerate(lines[start:], start + 1):
        groups = releases[-1][3] if releases else None
        items = groups[-1][1] if groups else None
        if not line.strip():
            continue
        if m := RELEASE.fullmatch(line):
            releases.append((m[1], m[2], datetime.date.fromisoformat(m[3]), []))
        elif groups is not None and (m := GROUP.fullmatch(line)):
            groups.append((m[1], []))
        elif items is not None and (m := ITEM.fullmatch(line)):
            items.append((m[1], m[2]))
        elif items and not line.startswith(("#", "-")):
            # A breaking change's description can wrap onto the next line.
            scope, message = items[-1]
            items[-1] = (scope, f"{message} {line.strip()}")
        else:
            sys.exit(f"CHANGELOG.md:{number}: can't render this line: {line}")
    if not releases:
        sys.exit("CHANGELOG.md has no releases")
    return releases


def inline(text):
    """Markdown code spans and links to HTML, escaping everything else."""
    parts = re.split(r"(`[^`]+`)", text)
    out = []
    for i, part in enumerate(parts):
        if i % 2:
            out.append(f"<code>{html.escape(part[1:-1])}</code>")
        else:
            out.append(LINK.sub(r'<a href="\2">\1</a>', html.escape(part)))
    return "".join(out)


def by_scope(items):
    """The messages of one group by scope: unscoped first, then in SCOPES order."""
    scopes = {}
    for scope, message in items:
        scopes.setdefault(scope, []).append(message)
    order = list(SCOPES)
    return sorted(
        scopes.items(),
        key=lambda pair: (
            pair[0] is not None,
            order.index(pair[0]) if pair[0] in SCOPES else len(order),
            pair[0] or "",
        ),
    )


def render(releases):
    out = []
    for version, diff, date, groups in releases:
        tag = f"v{version}"
        download = f"{REPO}/releases/tag/{tag}"
        links = [f'<a href="{download}">Downloads</a>']
        # The first release links to itself rather than to a diff.
        if diff != download:
            links.append(f'<a href="{html.escape(diff)}">Diff</a>')
        out.append(f'        <article class="release" id="{tag}">')
        out.append("          <header>")
        out.append(f'            <h2><a href="#{tag}">{version}</a></h2>')
        out.append(
            f'            <p><time datetime="{date.isoformat()}">'
            f"{date.day} {date:%B %Y}</time></p>"
        )
        out.append(f'            <p class="links">{"<span>·</span>".join(links)}</p>')
        out.append("          </header>")
        out.append("          <div>")
        for name, items in groups:
            breaking = ' class="breaking"' if name == "Breaking changes" else ""
            out.append(f"            <h3{breaking}>{html.escape(name)}</h3>")
            for scope, messages in by_scope(items):
                if scope:
                    title = SCOPES.get(scope, scope)
                    out.append(f"            <h4>{html.escape(title)}</h4>")
                out.append("            <ul>")
                for message in messages:
                    out.append(f"              <li>{inline(message)}</li>")
                out.append("            </ul>")
        out.append("          </div>")
        out.append("        </article>")
    return "\n".join(out) + "\n"


def main():
    if len(sys.argv) != 3:
        sys.exit(USAGE)
    changelog, target = map(Path, sys.argv[1:])
    template = TEMPLATE.read_text()
    if template.count(PLACEHOLDER) != 1:
        sys.exit(f"{TEMPLATE} needs exactly one {PLACEHOLDER.strip()} line")
    page = template.replace(PLACEHOLDER, render(parse(changelog.read_text())))
    target.write_text(page)


if __name__ == "__main__":
    main()
