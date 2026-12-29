#!/usr/bin/env python3
"""Draws the pictures of maps and diagrams with CyberMind's own exporter.

    cargo build --release -p cybermind-core --example convert --example diagram
    python3 -m pip install fonttools==4.69.1 brotli==1.2.1      # in a virtual environment
    python3 site/shared/pictures/make.py target/release/examples

Reads sources/, writes maps/, diagrams/, forms/, themes/, forms.json and README.md.
The .cybermind files open in the app, and so do the Mermaid ones (.mmd).
"""

import base64
import io
import json
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

HERE = Path(__file__).resolve().parent
SOURCES = HERE / "sources"
FONTS = HERE.parents[2] / "assets" / "fonts"
SVG = "{http://www.w3.org/2000/svg}"
MODES = ("light", "dark")

# folder, name, light and dark theme, what it shows
PICTURES = [
    ("maps", "reef", "aurora", "midnight", "Mind map of a coral reef survey with stickers, tasks, a frame, a summary, a formula and a relationship"),
    ("maps", "sourdough", "sunset", "forest", "Logic chart of a sourdough loaf, from starter to bake"),
    ("maps", "telescope", "ocean", "blueprint", "Brace map of the parts of a Newtonian telescope"),
    ("maps", "station", "ocean", "midnight", "Org chart of a polar research station"),
    ("maps", "garden", "candy", "forest", "Timeline of a year in the vegetable garden"),
    ("maps", "ferry", "aurora", "neon", "Fishbone diagram of why the 8:15 ferry leaves late"),
    ("maps", "radio", "aurora", "midnight", "Tree chart for starting a community radio, with tasks, dates, progress and labels"),
    ("maps", "bridges", "ocean", "midnight", "Matrix that compares four kinds of bridge"),
    ("maps", "waves", "aurora", "midnight", "Logic chart of wave formulas written in LaTeX"),
    ("diagrams", "library-flowchart", "aurora", "midnight", "Flowchart of what happens to a returned library book"),
    ("diagrams", "repair-swimlanes", "ocean", "midnight", "Swimlanes of a radio repair between visitor, front desk and workshop"),
    ("diagrams", "water-concept", "candy", "midnight", "Concept map of the water cycle"),
    ("diagrams", "kettle-state", "aurora", "midnight", "State diagram of an electric kettle"),
    ("diagrams", "seeds-database", "ocean", "blueprint", "Database diagram of a seed library with four entities"),
    ("diagrams", "weather-class", "aurora", "midnight", "Class diagram of a weather station and its sensors"),
]
FORMS = {
    "mind-map": "a mind map", "logic-right": "a logic chart to the right", "logic-left": "a logic chart to the left",
    "brace": "a brace map", "org-down": "an org chart downwards", "org-up": "an org chart upwards",
    "tree": "a tree chart", "timeline": "a timeline", "fishbone": "a fishbone", "table": "a table", "matrix": "a matrix",
}
THEMES = ["aurora", "midnight", "neon", "paper", "mono", "ocean", "sunset", "forest", "blueprint", "candy"]


class Exporter:
    """Runs the example programs of cybermind-core."""

    def __init__(self, programs: Path, folder: Path):
        self.programs = programs
        self.folder = folder

    def run(self, program: str, source: Path, result: str) -> Path:
        target = self.folder / result
        subprocess.run([self.programs / program, source, target], check=True)
        return target

    def document(self, source: Path) -> dict:
        return json.loads(self.run("convert", source, "in.cybermind").read_text())

    def svg(self, document: dict, theme: str) -> str:
        document["sheets"][0]["theme"] = theme
        source = self.folder / "out.cybermind"
        source.write_text(json.dumps(document))
        return self.run("convert", source, "out.svg").read_text()


def font_face(text: str, weight: int, file: str) -> str:
    """The glyphs of `text` as a font inside the picture: an <img> cannot use fonts of the page."""
    font = TTFont(FONTS / file, recalcTimestamp=False)
    options = subset.Options(flavor="woff2", layout_features=["kern", "mark", "ccmp"])
    options.drop_tables += ["meta"]
    subsetter = subset.Subsetter(options)
    subsetter.populate(text=text)
    subsetter.subset(font)
    data = io.BytesIO()
    font.flavor = "woff2"
    font.save(data)
    source = base64.b64encode(data.getvalue()).decode()
    return f'@font-face{{font-family:map;font-weight:{weight};src:url(data:font/woff2;base64,{source})}}'


def with_fonts(svg: str) -> str:
    texts = {400: "", 600: ""}
    for element in ET.fromstring(svg).iter(f"{SVG}text"):
        texts[int(element.get("font-weight", 400))] += element.text or ""
    files = {400: "IBMPlexSans-Regular.ttf", 600: "IBMPlexSans-SemiBold.ttf"}
    faces = [font_face(text, weight, files[weight]) for weight, text in texts.items() if text]
    svg = re.sub(r"(\d)\.0+(?=\D)", r"\1", svg)
    svg = svg.replace("font-family=\"'IBM Plex Sans'", "font-family=\"map, 'IBM Plex Sans'", 1)
    return svg.replace(">", f"><style>{''.join(faces)}</style>", 1)


def write(folder: str, name: str, svg: str) -> str:
    path = HERE / folder / f"{name}.svg"
    path.parent.mkdir(exist_ok=True)
    path.write_text(with_fonts(svg))
    return f"{folder}/{name}.svg"


def source_of(name: str) -> Path:
    return next(SOURCES.glob(f"{name}.*"))


def draw_pictures(exporter: Exporter) -> list[tuple[str, str]]:
    rows = []
    for folder, name, light, dark, words in PICTURES:
        document = exporter.document(source_of(name))
        if name == "water-concept":
            # Mermaid has no concept maps; the app makes them from flowcharts.
            document["sheets"][0]["diagram"]["kind"] = "concept-map"
        for mode, theme in zip(MODES, (light, dark)):
            rows.append((write(folder, f"{name}-{mode}", exporter.svg(document, theme)), words))
    return rows


def number(element: ET.Element, name: str) -> float:
    return float(element.get(name, 0))


def boxes(root: ET.Element) -> dict[str, list[float]]:
    """Where each topic is: every text belongs to the smallest box around it."""
    rects = [[number(r, k) for k in ("x", "y", "width", "height")] for r in root.iter(f"{SVG}rect")]
    titles: dict[int, list[str]] = {}
    for text in root.iter(f"{SVG}text"):
        x, y = number(text, "x"), number(text, "y")
        around = [i for i, (left, top, w, h) in enumerate(rects) if left <= x <= left + w and top <= y <= top + h]
        titles.setdefault(min(around, key=lambda i: rects[i][2] * rects[i][3]), []).append(text.text.strip())
    return {" ".join(lines): rects[i] for i, lines in titles.items()}


def form(svg: str, titles: list[str]) -> dict:
    root = ET.fromstring(svg)
    found = boxes(root)
    lines = [
        {"d": path.get("d"), "width": number(path, "stroke-width"), "color": path.get("stroke")}
        for path in root.iter(f"{SVG}path")
        if path.get("fill") == "none"
    ]
    view = [float(v) for v in root.get("viewBox").split()]
    return {"view": view, "boxes": [found[title] for title in titles], "lines": lines}


def topics_of(document: dict) -> list[dict]:
    """The outline in reading order, with the place of each topic's parent in this list."""
    topics = {topic["id"]: topic for topic in document["sheets"][0]["topics"]}
    result: list[dict] = []

    def visit(topic_id: int, parent: int | None, branch: int | None) -> None:
        topic, index = topics[topic_id], len(result)
        depth = 0 if parent is None else result[parent]["depth"] + 1
        result.append({"title": topic["title"], "parent": parent, "depth": depth, "branch": branch})
        for order, child in enumerate(topic.get("children", [])):
            visit(child, index, order if branch is None else branch)

    visit(document["sheets"][0]["root"], None, None)
    return result


def draw_forms(exporter: Exporter) -> list[tuple[str, str]]:
    """One document in every structure, as pictures and as positions for forms.json."""
    source = source_of("lighthouse")
    document = exporter.document(source)
    topics = topics_of(document)
    titles = [topic["title"] for topic in topics]
    documents = {name: ({**document, "sheets": [{**document["sheets"][0], "structure": name}]}, words) for name, words in FORMS.items()}
    flowchart = exporter.run("diagram", source, "flowchart.mmd")
    documents["flowchart"] = (exporter.document(flowchart), "a flowchart")
    rows, forms = [], {}
    for name, (variant, words) in documents.items():
        for mode, theme in zip(MODES, ("aurora", "midnight")):
            svg = exporter.svg(variant, theme)
            rows.append((write("forms", f"{name}-{mode}", svg), f"The lighthouse map as {words}"))
            if mode == "light":
                forms[name] = form(svg, titles)
    (HERE / "forms.json").write_text(json.dumps({"topics": topics, "forms": forms}, separators=(",", ":")) + "\n")
    return rows


def draw_themes(exporter: Exporter) -> list[tuple[str, str]]:
    document = exporter.document(source_of("lighthouse"))
    return [(write("themes", name, exporter.svg(document, name)), f"The lighthouse map in the theme {name}") for name in THEMES]


def table(rows: list[tuple[str, str]]) -> str:
    lines = ["| Picture | Size | Bytes | What it shows |", "|---|---|---|---|"]
    for name, words in rows:
        path = HERE / name
        root = ET.parse(path).getroot()
        lines.append(f"| `{name}` | {root.get('width')} x {root.get('height')} | {path.stat().st_size} | {words} |")
    return "\n".join(lines)


def main() -> None:
    with tempfile.TemporaryDirectory() as folder:
        exporter = Exporter(Path(sys.argv[1]).resolve(), Path(folder))
        rows = draw_pictures(exporter) + draw_forms(exporter) + draw_themes(exporter)
    readme = HERE / "README.md"
    intro = readme.read_text().split("<!-- table -->")[0]
    readme.write_text(f"{intro}<!-- table -->\n{table(rows)}\n")


if __name__ == "__main__":
    main()
