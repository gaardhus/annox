# /// script
# requires-python = ">=3.11"
# dependencies = ["markdown-it-py==4.0.0", "mdit-py-plugins==0.5.0", "pygments==2.19.2"]
# ///
"""Render the spec and the editor and agent READMEs as pages of the website.

Usage: uv run assets/docs/build.py SITE_DIR

`just site` runs this from the repository root. Each Markdown file becomes one page in
the site's style (page.html), with a sidebar: the spec's sections on spec pages, and the
page's own headings on the others. Links between the files become links between their
pages, links to other files in the repository go to GitHub, and the spec's section
references, such as §3.7, link to that section. A link to a file or a heading that
doesn't exist fails the build, like a section reference that doesn't, so a broken link
is caught before it's published.
"""

import html
import posixpath
import re
import sys
import unicodedata
from pathlib import Path

from markdown_it import MarkdownIt
from markdown_it.token import Token
from mdit_py_plugins.anchors import anchors_plugin
from pygments import highlight
from pygments.formatters import HtmlFormatter
from pygments.lexers import get_lexer_by_name
from pygments.lexers.shell import BashLexer
from pygments.token import Name
from pygments.util import ClassNotFound

REPO = "https://github.com/gaardhus/annox"
ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = Path(__file__).with_name("page.html")

# Each source, by its path in the repository: the page it becomes, the nav entry it's
# under, and, for spec pages, its label in the spec's sidebar.
SPEC_SECTIONS = sorted(p.name for p in (ROOT / "spec").glob("[0-9][0-9]-*.md"))
PAGES = {
    "spec/README.md": ("spec/index.html", "spec", "Introduction"),
    **{
        f"spec/{name}": (f"spec/{name[:-3]}.html", "spec", None)
        for name in SPEC_SECTIONS
    },
    "spec/decisions.md": ("spec/decisions.html", "spec", "Design decisions"),
    "spec/CHANGELOG.md": ("spec/changelog.html", "spec", "Changelog"),
    "editors/nvim/README.md": ("neovim.html", "neovim", None),
    "editors/vscode/README.md": ("vscode.html", "vscode", None),
    "editors/zed/README.md": ("zed.html", "zed", None),
    "harnesses/README.md": ("agents.html", "agents", None),
}

# The site's navigation, as on its hand-written pages: (key, label, path or URL).
NAV = [
    ("how", "How it works", "how-it-works.html"),
    ("releases", "Releases", "releases.html"),
    ("spec", "Spec", "spec/"),
    ("neovim", "Neovim", "neovim.html"),
    ("vscode", "VS Code", "vscode.html"),
    ("zed", "Zed", "zed.html"),
    ("agents", "Agents", "agents.html"),
    ("github", "GitHub", REPO),
]

SECTION_REF = re.compile(r"§(\d+(?:\.\d+)*)")
NUMBERED = re.compile(r"(\d+(?:\.\d+)*)\.?\s")


def slug(text):
    """A heading's id as GitHub makes it, so links to headings on GitHub work here too."""
    kept = (
        c
        for c in text.lower()
        if c in " -_" or unicodedata.category(c)[0] in "LMN"
    )
    return "".join(kept).replace(" ", "-")


class ShellLexer(BashLexer):
    """Bash, with options such as --quote marked too, as site/highlight.js marks them on
    the site's hand-written pages: in CLI examples they carry most of the meaning."""

    tokens = {
        **BashLexer.tokens,
        "basic": [(r"(?<![\w-])--?[A-Za-z][\w-]*", Name.Attribute), *BashLexer.tokens["basic"]],
    }


def highlight_code(code, lang, _attrs):
    """Code blocks with a language, as Pygments' spans; style.css colors them."""
    if not lang or lang == "text":
        return ""  # markdown-it escapes it as is
    try:
        lexer = get_lexer_by_name(lang)
    except ClassNotFound:
        return ""
    if isinstance(lexer, BashLexer):
        lexer = ShellLexer()
    return highlight(code, lexer, HtmlFormatter(nowrap=True))


def markdown():
    md = MarkdownIt("commonmark", {"html": False, "highlight": highlight_code})
    md.enable(["table", "strikethrough"])
    anchors_plugin(md, min_level=1, max_level=4, slug_func=slug, permalink=True, permalinkSymbol="#")
    return md


def inline_text(token):
    """The plain text of an inline token, up to a heading's permalink."""
    text = []
    for child in token.children or []:
        if child.type == "link_open" and child.attrs.get("class") == "header-anchor":
            break
        if child.type in ("text", "code_inline"):
            text.append(child.content)
    return "".join(text).strip()


class Page:
    def __init__(self, md, source):
        self.source = source
        self.out, self.nav, self.label = PAGES[source]
        self.tokens = md.parse((ROOT / source).read_text())
        self.headings = []  # (level, id, text)
        self.description = ""
        for i, token in enumerate(self.tokens):
            if token.type == "heading_open":
                level = int(token.tag[1])
                self.headings.append((level, token.attrs["id"], inline_text(self.tokens[i + 1])))
            elif token.type == "paragraph_open" and not self.description:
                self.description = inline_text(self.tokens[i + 1])
        self.title = self.headings[0][2]
        self.label = self.label or self.title
        self.ids = {id for _, id, _ in self.headings}

    def href_to(self, target, fragment=""):
        """A relative link from this page to the page or file `target` in the site."""
        if target == self.out:
            path = ""
        else:
            path = posixpath.relpath(target, posixpath.dirname(self.out) or ".")
            if path.endswith("index.html"):
                path = path[: -len("index.html")] or "./"
        return path + (f"#{fragment}" if fragment else "") or "#"


def build(site):
    md = markdown()
    pages = {source: Page(md, source) for source in PAGES}
    sections = section_index(pages)
    errors = []
    for page in pages.values():
        rewrite(page, pages, sections, errors)
    if errors:
        sys.exit("\n".join(errors))
    template = TEMPLATE.read_text()
    for page in pages.values():
        body = md.renderer.render(page.tokens, md.options, {})
        # Wide tables scroll on their own instead of widening the page.
        body = body.replace("<table>", '<div class="table"><table>')
        body = body.replace("</table>", "</table></div>")
        root = "../" * page.out.count("/")
        values = {
            "title": html.escape(f"{page.title}: annox"),
            "description": html.escape(summary(page.description)),
            "path": page.out.removesuffix("index.html"),
            "root": root,
            "home": root or "./",
            "nav": nav(page, root),
            "toc_label": "Spec" if page.nav == "spec" else "On this page",
            "toc": toc(page, pages),
            "body": body.rstrip("\n"),
            "source": page.source,
        }
        text = template
        for key, value in values.items():
            text = text.replace("{{" + key + "}}", value)
        target = site / page.out
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)


def section_index(pages):
    """Where each spec section number, such as 3.7, is: (page source, heading id)."""
    sections = {}
    for name in SPEC_SECTIONS:
        page = pages[f"spec/{name}"]
        for level, id, text in page.headings:
            if m := NUMBERED.match(text):
                sections[m[1]] = (page.source, None if level == 1 else id)
    return sections


def rewrite(page, pages, sections, errors):
    """Point the page's links at the site, and link its section references."""
    for token in page.tokens:
        if token.type != "inline":
            continue
        children = []
        in_link = 0
        for child in token.children or []:
            if child.type == "link_open":
                in_link += 1
                child.attrs["href"] = link(page, child.attrs["href"], pages, errors)
            elif child.type == "link_close":
                in_link -= 1
            elif child.type == "image":
                child.attrs["src"] = link(page, child.attrs["src"], pages, errors)
                child.attrs["loading"] = "lazy"
            elif child.type == "text" and not in_link and "§" in child.content:
                children.extend(section_links(page, child.content, pages, sections, errors))
                continue
            children.append(child)
        token.children = children


def section_links(page, text, pages, sections, errors):
    out = []
    last = 0
    for m in SECTION_REF.finditer(text):
        if m[1] not in sections:
            errors.append(f"{page.source}: there's no section {m[0]}")
            continue
        source, id = sections[m[1]]
        out.append(Token("text", "", 0, content=text[last : m.start()]))
        out.append(Token("link_open", "a", 1, attrs={"href": page.href_to(pages[source].out, id)}))
        out.append(Token("text", "", 0, content=m[0]))
        out.append(Token("link_close", "a", -1))
        last = m.end()
    out.append(Token("text", "", 0, content=text[last:]))
    return out


def link(page, href, pages, errors):
    if re.match(r"[a-z][a-z0-9+.-]*:|//", href):
        return href
    path, _, fragment = href.partition("#")
    if not path:
        if fragment not in page.ids:
            errors.append(f"{page.source}: no heading #{fragment}")
        return href
    target = posixpath.normpath(posixpath.join(posixpath.dirname(page.source), path))
    if target in pages:
        if fragment and fragment not in pages[target].ids:
            errors.append(f"{page.source}: {target} has no heading #{fragment}")
        return page.href_to(pages[target].out, fragment)
    file = ROOT / target
    if not file.exists():
        errors.append(f"{page.source}: no file {target}")
        return href
    # `just site` copies the top-level images in assets/ to the site.
    if posixpath.dirname(target) == "assets" and file.suffix in (".svg", ".gif", ".png"):
        return page.href_to(target)
    kind = "tree" if file.is_dir() else "blob"
    return f"{REPO}/{kind}/main/{target.rstrip('/')}" + (f"#{fragment}" if fragment else "")


def summary(text, limit=160):
    text = " ".join(text.split())
    if len(text) <= limit:
        return text
    return text[: text.rfind(" ", 0, limit)].rstrip(",;:") + "…"


def nav(page, root):
    lines = []
    for key, label, href in NAV:
        if not href.startswith("https:"):
            href = root + href
        current = ' aria-current="page"' if key == page.nav else ""
        if href.startswith("https:"):
            current = f' target="_blank" rel="noopener" aria-label="{label} (opens in a new tab)"'
        lines.append(f'        <a href="{href}"{current}>{label}</a>')
    return "\n".join(lines)


def toc(page, pages):
    """The spec's pages, with the current one's sections; elsewhere the page's headings."""
    def headings(p):
        items = [
            f'            <li><a href="#{id}">{html.escape(text)}</a></li>'
            for level, id, text in p.headings
            if level == 2
        ]
        return ["          <ul>", *items, "          </ul>"] if items else []

    if page.nav != "spec":
        return "\n".join(line[4:] for line in headings(page))
    lines = ["        <ul>"]
    for p in pages.values():
        if p.nav != "spec":
            continue
        current = ' aria-current="page"' if p is page else ""
        lines.append(f'          <li><a href="{page.href_to(p.out)}"{current}>{html.escape(p.label)}</a>')
        # Decisions and changelog entries are too many to list.
        if p is page and p.source.removeprefix("spec/") in SPEC_SECTIONS:
            lines.extend("  " + line for line in headings(p))
        lines.append("          </li>")
    lines.append("        </ul>")
    return "\n".join(lines)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: build.py SITE_DIR")
    build(Path(sys.argv[1]))
