#!/usr/bin/env python3
"""Draws the examples of the documentation with CyberMind's own exporter.

    cargo build --release -p cybermind-core --example convert
    python3 -m pip install fonttools==4.69.1 brotli==1.2.1      # in a virtual environment
    python3 site/docs/tools/draw.py target/release/examples

The pages show the same files as text, so text and picture always agree. Every example goes
through CyberMind's importer: one that it cannot read stops this script.
"""

import sys
import tempfile
from pathlib import Path

DOCS = Path(__file__).resolve().parents[1]
sys.path.append(str(DOCS.parent / "shared" / "pictures"))

from make import Exporter, with_fonts  # noqa: E402

THEMES = {"light": "aurora", "dark": "midnight"}
# Mermaid has no concept maps; the app makes them from flowcharts.
KINDS = {"concept": "concept-map"}


def draw(exporter: Exporter, source: Path) -> None:
    document = exporter.document(source)
    if source.stem in KINDS:
        document["sheets"][0]["diagram"]["kind"] = KINDS[source.stem]
    for mode, theme in THEMES.items():
        target = DOCS / "src" / "pictures" / f"{source.stem}-{mode}.svg"
        target.write_text(with_fonts(exporter.svg(document, theme)), encoding="utf-8")


def main() -> None:
    (DOCS / "src" / "pictures").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        exporter = Exporter(Path(sys.argv[1]).resolve(), Path(folder))
        for source in sorted((DOCS / "examples").iterdir()):
            draw(exporter, source)


if __name__ == "__main__":
    main()
