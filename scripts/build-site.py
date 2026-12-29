#!/usr/bin/env python3
"""Build the website into docs/ from docs/_src/, docs/ffi/ and docs/man/.

Needs pandoc and mandoc. The guides and the manual are converted from the
files the repository already keeps, so the site cannot disagree with them.
"""

import datetime
import html
import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
# GitHub Pages runs Jekyll, which does not publish folders that start with "_".
SITE = ROOT / "docs" / "_src"
OUT = ROOT / "docs"
BASE = "https://hydra.sensifai.com/"
REPO = "https://github.com/Sensifai-BV/hydra"

NAV = [
    ("install.html", "Install"),
    ("features.html", "Features"),
    ("cli.html", "CLI"),
    ("libhydra/", "libhydra"),
]

GUIDES = [
    ("README", "index", "libhydra", "Embed the Hydra download engine through a stable C ABI."),
    ("usage", "usage", "Using the engine", "A complete libhydra client, and how jobs, events, errors, memory and threads work."),
    ("recipes", "recipes", "Recipes", "Mirrors, checksums, headers, proxies, limits, resume and logging with libhydra."),
    ("reference", "reference", "Reference", "Every libhydra function, struct field, constant and default."),
    ("troubleshooting", "troubleshooting", "Troubleshooting", "Fix libhydra link errors, failed jobs and jobs that do not resume."),
    ("bindings", "bindings", "Language bindings", "Use libhydra from Python, Go, Swift, C++, C#, Dart and Zig."),
    ("ABI", "abi", "ABI specification", "What the libhydra C ABI guarantees, and what may change."),
    ("linux", "linux", "Linux", "Link libhydra on Linux: glibc, musl, pkg-config and CMake."),
    ("macos", "macos", "macOS", "Link libhydra on macOS: universal binaries, Xcode and notarisation."),
    ("windows", "windows", "Windows", "Link libhydra on Windows with MSVC."),
    ("android", "android", "Android", "Use libhydra from Android through JNI."),
    ("ios", "ios", "iOS", "Use libhydra from iOS with Hydra.xcframework."),
    ("other-platforms", "other-platforms", "Other platforms", "Build libhydra for any other Rust target."),
]


def pandoc(text):
    run = subprocess.run(
        ["pandoc", "-f", "gfm+attributes+smart", "-t", "html5", "--wrap=none"],
        input=text, capture_output=True, text=True, check=True,
    )
    # Pandoc wraps each highlighted line in a link to itself, for line numbers.
    text = re.sub(r'<a href="#cb\d+-\d+"[^>]*></a>', "", run.stdout)
    text = re.sub(r'<span id="cb\d+-\d+">(.*?)</span>(?=\n|</code>)', r"\1", text)
    return re.sub(r'<div class="sourceCode"[^>]*>(<pre.*?</pre>)</div>', r"\1", text, flags=re.S)


def front_matter(text):
    head, body = re.match(r"---\n(.*?)\n---\n(.*)", text, re.S).groups()
    return dict(line.split(": ", 1) for line in head.splitlines()), body


def contents(body):
    found = re.findall(r'<h2[^>]*\bid="([^"]+)"[^>]*>(.*?)</h2>', body, re.S)
    links = [f'<li><a href="#{i}">{re.sub("<[^>]+>", "", t).strip()}</a></li>' for i, t in found]
    return "\n".join(links) if len(links) > 2 else ""


def page(path, title, description, body, wide=False, side=""):
    up = "../" * path.count("/")
    canonical = BASE + re.sub(r"(^|/)index\.html$", r"\1", path)
    here = path.split("/")[0]
    nav = "".join(
        '<a href="{}"{}>{}</a>'.format(
            up + target,
            ' aria-current="page"' if target.rstrip("/") == here else "",
            name,
        )
        for target, name in NAV
    )
    toc = contents(body)
    if toc:
        side += f"<p>On this page</p><ul>{toc}</ul>"
    main = f'<main class="home">{body}</main>' if wide else (
        f'<div class="doc"><nav class="side" aria-label="Contents">{side}</nav><main>{body}</main></div>'
    )
    layout = (SITE / "layout.html").read_text()
    values = {
        "tab": html.escape(title if title.startswith("Hydra") else f"{title} | Hydra"),
        "title": html.escape(title), "description": html.escape(description),
        "canonical": canonical, "up": up, "nav": nav, "main": main,
    }
    text = re.sub(r"\{\{(\w+)\}\}", lambda m: values[m[1]], layout)
    target = OUT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(text)
    return canonical


def guide_links(current):
    items = "".join(
        '<li><a href="{}.html"{}>{}</a></li>'.format(
            slug, ' aria-current="page"' if slug == current else "", name if slug != "index" else "Getting started"
        )
        for _, slug, name, _ in GUIDES
    )
    return f"<p>Guides</p><ul>{items}</ul>"


def guide(source):
    """A guide's Markdown, with links to its siblings and to the sources fixed."""
    slugs = {src: slug for src, slug, _, _ in GUIDES}
    text = (OUT / "ffi" / f"{source}.md").read_text()
    text = re.sub(
        r"\]\((\w[\w-]*)\.md(#[^)]*)?\)",
        lambda m: f"]({slugs[m[1]]}.html{m[2] or ''})" if m[1] in slugs else m[0],
        text,
    )
    return pandoc(re.sub(r"\]\(\.\./\.\./([^)]+)\)", rf"]({REPO}/blob/main/\1)", text))


def manual():
    run = subprocess.run(
        ["mandoc", "-Thtml", "-Ofragment", str(OUT / "man" / "hydra.1")],
        capture_output=True, text=True, check=True,
    )
    body = re.search(r"<main[^>]*>(.*)</main>", run.stdout, re.S)[1]
    body = re.sub(r' style="[^"]*"', "", body)
    body = re.sub(r'<a class="permalink" href="[^"]*">(.*?)</a>', r"\1", body, flags=re.S)
    return re.sub(
        r"(<h2[^>]*>)(.*?)(</h2>)",
        lambda m: m[1] + " ".join(m[2].split()).capitalize() + m[3], body, flags=re.S,
    )


def option_table():
    """Every option the command knows: name to (letter, value placeholder, class)."""
    text = (ROOT / "crates/hydra-cli/src/curl/table.rs").read_text()
    curl, own = text.split("pub const HYDRA")
    row = re.compile(r'opt\("([^"]+)", (NONE|\'.\'), (\w+), (\w+), "([^"]*)", "[^"]*"\)')
    found = {}
    for part, is_own in ((curl, False), (own, True)):
        for name, letter, _, kind, value in row.findall(part):
            found[name] = (letter.strip("'") if letter != "NONE" else "", value, "Own" if is_own else kind)
    return found


NOTES = {
    "Own": "Hydra only",
    "Inert": "Accepted, no effect",
    "Ftp": "Refused with ftp://, otherwise ignored",
    "Refused": "Refused",
}


def options():
    """The option reference: docs/_src/options.md, with names and values from the table."""
    table = option_table()
    seen = []

    def entry(match):
        names = match[1].split()
        unknown = [n for n in names if n not in table]
        if unknown:
            raise SystemExit(f"docs/_src/options.md: no such option: {', '.join(unknown)}")
        seen.extend(names)
        titles = []
        for name in names:
            letter, value, _ = table[name]
            both = f"-{letter}, --{name}" if letter else f"--{name}"
            titles.append(f'<span id="{name}"><code>{both}</code> <var>{html.escape(value)}</var></span>')
        notes = {NOTES[table[n][2]] for n in names if table[n][2] in NOTES}
        if len({table[n][2] for n in names}) > 1:
            raise SystemExit(f"docs/_src/options.md: {' '.join(names)} do not behave alike")
        note = "".join(f"<small>{n}</small>" for n in notes)
        return f'<h3 class="opt">{" ".join(titles)}{note}</h3>\n'

    text = re.sub(r"^### (.+)$", entry, (SITE / "options.md").read_text(), flags=re.M)
    missing = sorted(set(table) - set(seen))
    twice = sorted({n for n in seen if seen.count(n) > 1})
    if missing or twice:
        raise SystemExit(f"docs/_src/options.md: missing {missing}, described twice {twice}")
    return pandoc(text)


def check_reference():
    """Fail when docs/ffi/reference.md and include/hydra.h do not agree."""
    source = (ROOT / "include/hydra.h").read_text()
    header = re.sub(r"/\*.*?\*/", "", source, flags=re.S)
    text = (OUT / "ffi/reference.md").read_text()
    flat = re.sub(r"\s", "", text)
    sections = dict(re.findall(r"^### (hydra_\w+)$(.*?)(?=^##|\Z)", text, re.M | re.S))

    missing = [
        name for declaration, name in re.findall(r"HYDRA_API\s+([^;(]*?(hydra_\w+)\([^;]*;)", header)
        if re.sub(r"\s", "", declaration) not in flat
    ]
    missing += [n for n, value in re.findall(r"^  (HYDRA_\w+) = (\d+)", header, re.M) if f"| `{n}` | {value} |" not in text]
    for fields, struct in re.findall(r"typedef struct \{(.*?)\} (hydra_\w+);", header, re.S):
        missing += [
            f"{struct}.{field}" for kind, field in re.findall(r"^\s+(.+?)(\w+(?:\[\d+\])?);", fields, re.M)
            if f"| `{field}` | `{kind.strip()}` |" not in sections.get(struct, "")
        ]
    name = re.compile(r"\bhydra_\w+|\bHYDRA_\w+")
    named = set(name.findall(text))
    internal = {"HYDRA_H", "HYDRA_API", "HYDRA_BUILD_SHARED"}
    missing += sorted(n for n in set(name.findall(header)) - named - internal if "static_assert" not in n.lower())
    unknown = sorted(named - set(name.findall(source)))
    if missing or unknown:
        raise SystemExit(f"docs/ffi/reference.md: missing or different {missing}, not in hydra.h {unknown}")


def build():
    check_reference()
    urls = []
    for source in sorted((SITE / "pages").glob("*.md")):
        meta, text = front_matter(source.read_text())
        name = source.stem + ".html"
        body = pandoc(text) + (options() if name == "cli.html" else "")
        urls.append(page(name, meta["title"], meta["description"], body, wide=name == "index.html"))
    for source, slug, name, description in GUIDES:
        title = "libhydra" if slug == "index" else f"{name}: libhydra"
        urls.append(page(f"libhydra/{slug}.html", title, description, guide(source), side=guide_links(slug)))
    urls.append(page(
        "manual.html", "hydra(1): the manual", "Every option of the hydra command.",
        "<h1>hydra(1)</h1>" + manual(),
    ))
    (OUT / "assets").mkdir(exist_ok=True)
    for asset in ("site.css", "site.js", "hydra.js"):
        (OUT / "assets" / asset).write_text((SITE / asset).read_text())
    today = datetime.date.today().isoformat()
    entries = "".join(f"  <url><loc>{u}</loc><lastmod>{today}</lastmod></url>\n" for u in sorted(urls))
    (OUT / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{entries}</urlset>\n'
    )
    print(f"{len(urls)} pages")


if __name__ == "__main__":
    build()
