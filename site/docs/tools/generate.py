#!/usr/bin/env python3
"""Writes the lists of the documentation from the source code of CyberMind.

    python3 site/docs/tools/generate.py           # writes src/generated
    python3 site/docs/tools/generate.py --check   # fails if something there is out of date

Pages show the results with {{#include generated/NAME.md}}. Pictures are listed in figures.toml.
"""

import argparse
import re
import sys
import tomllib
import xml.etree.ElementTree as ET
from html import escape
from pathlib import Path

DOCS = Path(__file__).resolve().parents[1]
CRATES = DOCS.parents[1] / "crates"
CORE = CRATES / "cybermind-core" / "src"
GENERATED = DOCS / "src" / "generated"

STRING = r'"((?:[^"\\]|\\.)*)"'


def source(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def part(text: str, start: str, end: str) -> str:
    """What is between two pieces of code. Fails loudly when the code has changed."""
    if start not in text:
        sys.exit(f"The source has no {start!r} any more. Change generate.py.")
    rest = text.split(start, 1)[1]
    if end not in rest:
        sys.exit(f"The source has no {end!r} after {start!r}. Change generate.py.")
    return rest.split(end, 1)[0]


def match_arms(text: str, function: str) -> dict[str, str]:
    """The arms `Type::Name => "text"` of a function, by name."""
    body = part(text + "\n", function, "\n    }\n")
    arms = {}
    for names, value in re.findall(rf"((?:\w+::\w+[\s|]*)+)=> {STRING}", body):
        for name in re.findall(r"::(\w+)", names):
            arms[name] = value
    return arms


def matched(text: str, function: str) -> list[str]:
    """The names in the first `matches!(self, A | B)` of a function."""
    return re.findall(r"\w+", part(part(text, function, "\n    }\n"), "matches!(", ")"))


def kebab(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "-", name).lower()


def table(head: list[str], rows: list[list[str]]) -> str:
    lines = [head, ["---"] * len(head), *rows]
    return "".join("| " + " | ".join(line) + " |\n" for line in lines)


# ---- shortcuts -------------------------------------------------------------

GROUPS = {
    "File": "File",
    "Edit": "Edit",
    "Topic": "Topics",
    "Diagram": "Diagrams",
    "View": "View",
    "Sheet": "Sheets",
    "Navigate": "Moving around",
}
MODIFIERS = ("secondary", "ctrl", "alt", "shift")
MAC = {"secondary": "Cmd", "ctrl": "Ctrl", "alt": "Option", "shift": "Shift"}
OTHER = {"secondary": "Ctrl", "ctrl": "Ctrl", "alt": "Alt", "shift": "Shift"}
KEYS = {
    "up": "Up", "down": "Down", "left": "Left", "right": "Right", "enter": "Enter", "escape": "Esc",
    "space": "Space", "tab": "Tab", "home": "Home", "insert": "Insert", "delete": "Delete",
    "backspace": "Backspace",
}


def keys_html(binding: str, modifiers: dict[str, str]) -> str:
    """`secondary-shift--` becomes one <kbd> for each key."""
    names = []
    while binding.split("-", 1)[0] in MODIFIERS and "-" in binding:
        modifier, binding = binding.split("-", 1)
        names.append(modifiers[modifier])
    names.append(KEYS.get(binding, binding.upper()))
    keys = "+".join(f"<kbd>{escape(name)}</kbd>" for name in names)
    return f'<span class="keys">{keys}</span>'


def commands(text: str) -> list[dict]:
    entry = re.compile(
        rf"(?:on_map|global)\(\s*C::([\w:()]+),\s*{STRING},\s*G::(\w+),\s*&\[(.*?)\],?\s*\)", re.S
    )
    body = part(text, "COMMANDS: &[Entry] = &[", "\n];")
    found = [
        {"id": command, "name": name, "group": group, "keys": re.findall(STRING, keys)}
        for command, name, group, keys in entry.findall(body)
    ]
    expected = len(re.findall(r"\b(?:on_map|global)\(", body))
    if len(found) != expected:
        sys.exit(f"Read {len(found)} of {expected} commands. Change generate.py.")
    return without_overridden(found)


def without_overridden(found: list[dict]) -> list[dict]:
    """Where two commands have the same key, the app runs the later one, so only that one is listed with it."""
    last = {key: command["id"] for command in found for key in command["keys"]}
    return [
        command | {"keys": [key for key in command["keys"] if last[key] == command["id"]]} for command in found
    ]


def shortcuts() -> str:
    text = source(CRATES / "cybermind-app" / "src" / "commands.rs")
    in_diagrams = dict(re.findall(rf"\(C::(\w+), _\) => {STRING}", text))
    in_sequences = dict(re.findall(rf"C::(\w+) => {STRING}", part(text, "fn name_in_sequence(self)", "\n    }\n")))
    if not (in_diagrams and in_sequences):
        sys.exit("The names of commands in diagrams are written in another way now. Change generate.py.")
    taken = re.findall(STRING, part(text, "TAKEN_BY_BROWSERS: [&str; ", ";"))
    only_maps = set(re.findall(r"C::(\w+)", part(text, "let only_map = matches!(", ");")))
    result = []
    for group, title in GROUPS.items():
        rows = []
        for command in (c for c in commands(text) if c["group"] == group):
            name = command["name"]
            for place, names in (("diagrams", in_diagrams), ("sequence diagrams", in_sequences)):
                if command["id"] in names:
                    name += f"<br>in {place}: {names[command['id']]}"
            if command["id"] in only_maps:
                name += "<br>only in maps"
            rows.append([name, *(shown_keys(command["keys"], system, taken) for system in (MAC, OTHER))])
        result.append(f"## {title}\n\n{table(['Command', 'Mac', 'Windows and Linux'], rows)}")
    return "\n".join(result)


def shown_keys(bindings: list[str], modifiers: dict[str, str], taken: list[str]) -> str:
    shown = [keys_html(b, modifiers) + (" (not in browsers)" if b in taken else "") for b in bindings]
    return "<br>".join(shown) or "in the menus and the command palette"


# ---- formats ---------------------------------------------------------------


def yes(condition: bool) -> str:
    return "yes" if condition else "no"


def formats() -> str:
    text = source(CORE / "export" / "mod.rs")
    names = match_arms(text, "pub fn name(self)")
    extensions = match_arms(text, "pub fn extension(self)")
    order = re.findall(r"Format::(\w+)", part(text, "const ALL: [Format; ", "];"))
    images = matched(text, "pub fn has_images")
    outline = matched(text, "pub fn fits")
    whole = re.findall(r"Format::(\w+)", part(text, "pub fn whole_document", "\n    }\n"))
    rows = [
        [
            names[name],
            f"`.{extensions[name]}`",
            "all sheets" if name in whole else "one sheet or branch",
            yes(name in images),
            yes(name not in outline),
        ]
        for name in order
    ]
    return table(["Format", "File", "Contains", "Images", "Diagram sheets"], rows)


def mermaid_shapes() -> str:
    """The brackets and names of flowchart shapes."""
    text = source(CORE / "mermaid" / "scan.rs")
    model = source(CORE / "model.rs")
    diagram = source(CORE / "diagram" / "mod.rs")
    names = match_arms(part(model, "impl Shape {", "\n}\n"), "pub fn name(self)")
    names |= match_arms(diagram, "pub fn step_name(self)")
    steps = re.findall(r"Shape::(\w+)", part(diagram, "const STEPS: [Shape; ", "];"))
    brackets: dict[str, list[str]] = {}
    for opening, closing, shape in re.findall(
        rf"\({STRING}, {STRING}, Shape::(\w+)\)", part(text, "const BRACKETS", "\n];")
    ):
        written = f"a{opening}text{closing}".replace("\\\\", "\\").replace("|", "&#124;")
        brackets.setdefault(shape, []).append(f"<code>{written}</code>")
    words: dict[str, list[str]] = {}
    for word, shape in re.findall(rf"\({STRING}, Shape::(\w+)\)", part(text, "const NAMES", "\n];")):
        words.setdefault(shape, []).append(f"`{word}`")
    order = steps + [shape for shape in words if shape not in steps]
    rows = [
        [names[shape], "<br>".join(brackets.get(shape, [])), ", ".join(words.get(shape, []))]
        for shape in order
    ]
    return table(["Shape in CyberMind", "Brackets", "Names in `@{ shape: … }`"], rows)


# ---- lists of the app ------------------------------------------------------


def structures() -> str:
    text = part(source(CORE / "model.rs"), "impl Structure {", "\n}\n")
    names = match_arms(text, "pub fn name(self)")
    order = re.findall(r"Structure::(\w+)", part(text, "const ALL: [Structure; ", "];"))
    figures = [
        figure(
            {
                "file": f"../shared/pictures/forms/{kebab(name)}",
                "alt": f"The map about restoring a lighthouse as {names[name]}",
                "caption": names[name],
            }
        )
        for name in order
    ]
    return f'<div class="gallery">\n{"".join(figures)}</div>\n'


def templates() -> str:
    text = part(source(CORE / "templates.rs"), "TEMPLATES: [Template; ", "\n];")
    found = re.findall(rf"name: {STRING},\s*description: {STRING},\s*start: Start::(\w+)", text)
    rows = [[name, words, "diagram" if kind == "Diagram" else "mind map"] for name, words, kind in found]
    return table(["Template", "For", "Kind"], rows)


def themes() -> str:
    text = part(source(CORE / "theme.rs"), "THEMES: [Theme; ", "\n];")
    found = re.findall(rf"id: Cow::Borrowed\({STRING}\),\s*name: Cow::Borrowed\({STRING}\)", text)
    figures = []
    for theme, name in found:
        file = f"../shared/pictures/themes/{theme}.svg"
        width, height = size_of(file)
        figures.append(
            f'<figure><img src="{file}" width="{width}" height="{height}" loading="lazy" '
            f'alt="A map about restoring a lighthouse in the theme {name}"><figcaption>{name}</figcaption></figure>\n'
        )
    return f'<div class="gallery">\n{"".join(figures)}</div>\n'


def models() -> str:
    text = part(source(CRATES / "cybermind-agent" / "src" / "lib.rs"), "MODELS: [Model; ", "\n];")
    found = re.findall(rf"name: {STRING},\s*hint: {STRING}", text)
    return table(["Model", "What the app says about it"], [list(row) for row in found])


def tools() -> str:
    core = part(source(CORE / "tools.rs"), "pub fn all()", "\n}\n")
    found = [
        (name, words, changes == "true")
        for name, changes, words in re.findall(rf"tool\(\s*{STRING},\s*(true|false),\s*{STRING}", core)
    ]
    files = part(source(CRATES / "cybermind-mcp" / "src" / "files.rs"), "pub fn tools", "fn file_hint")
    only_files = [(name, words) for name, words in re.findall(rf"all\.push\(tool\(\s*{STRING},\s*{STRING}", files)]
    if len(found) != core.count("tool(\n") or len(only_files) != files.count("all.push("):
        sys.exit("Not every tool was read. Change generate.py.")
    plain = [[f"`{name}`", words, yes(changes)] for name, words, changes in found]
    head = ["Tool", "What it does", "Changes the map"]
    return (
        f"{table(head, plain)}\nWith folders, there are three more:\n\n"
        f"{table(head[:2], [[f'`{name}`', words] for name, words in only_files])}"
    ).replace("\\\"", '"')


# ---- pictures --------------------------------------------------------------


def size_of(file: str) -> tuple[int, int]:
    """Width and height of a picture, given by its address in the built book."""
    path = DOCS.parent / file.removeprefix("../") if file.startswith("../") else DOCS / "src" / file
    if path.suffix == ".svg":
        root = ET.parse(path).getroot()
        return round(float(root.get("width"))), round(float(root.get("height")))
    data = path.read_bytes()
    if data[12:16] != b"VP8 ":
        sys.exit(f"{path} is not a lossy WebP picture.")
    return int.from_bytes(data[26:28], "little"), int.from_bytes(data[28:30], "little")


def figure(options: dict) -> str:
    """One picture for each mode. Browsers load only the one that is shown."""
    links = []
    for mode in ("light", "dark"):
        file = f"{options['file']}-{mode}.{options.get('type', 'svg')}"
        width, height = size_of(file)
        links.append(
            f'<a class="for-{mode}" href="{file}"><img src="{file}" width="{width}" height="{height}" '
            f'alt="{escape(options["alt"])}" loading="lazy"></a>\n'
        )
    window = " window" if "/app/" in options["file"] else ""
    caption = options.get("caption")
    end = f"<figcaption>{escape(caption)}</figcaption>\n" if caption else ""
    return f'<figure class="picture{window}">\n{"".join(links)}{end}</figure>\n'


# ---- files -----------------------------------------------------------------


def pages() -> dict[str, str]:
    lists = [shortcuts, formats, mermaid_shapes, structures, templates, themes, models, tools]
    result = {f"{make.__name__.replace('_', '-')}.md": make() for make in lists}
    figures = tomllib.loads(source(DOCS / "tools" / "figures.toml"))
    return result | {f"figure-{name}.md": figure(options) for name, options in figures.items()}


def outdated(wanted: dict[str, str]) -> list[str]:
    present = {path.name: source(path) for path in GENERATED.glob("*.md")}
    return sorted(name for name in wanted.keys() | present.keys() if wanted.get(name) != present.get(name))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="change nothing, only compare")
    options = parser.parse_args()
    wanted = pages()
    changed = outdated(wanted)
    if options.check:
        if changed:
            sys.exit(f"Out of date: {', '.join(changed)}. Run site/docs/tools/generate.py.")
        print(f"All {len(wanted)} generated files are up to date.")
        return
    GENERATED.mkdir(exist_ok=True)
    for name in changed:
        if name in wanted:
            (GENERATED / name).write_text(wanted[name], encoding="utf-8")
        else:
            (GENERATED / name).unlink()
    print(f"Wrote {len(changed)} of {len(wanted)} files.")


if __name__ == "__main__":
    main()
