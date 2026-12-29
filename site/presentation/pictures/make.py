#!/usr/bin/env python3
"""Draws the map of the talk and the pictures of the architecture slides with CyberMind itself.

Needs the same programs and packages as site/shared/pictures/make.py:

    python3 site/presentation/pictures/make.py target/release/examples
"""

import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE.parents[1] / "shared" / "pictures"))

from make import Exporter, with_fonts  # noqa: E402

THEMES = {"light": "aurora", "dark": "midnight"}


def main(programs: Path) -> None:
    with tempfile.TemporaryDirectory() as folder:
        exporter = Exporter(programs, Path(folder))
        for source in sorted((HERE / "sources").iterdir()):
            document = exporter.document(source)
            for mode, theme in THEMES.items():
                svg = with_fonts(exporter.svg(document, theme))
                (HERE / f"{source.stem}-{mode}.svg").write_text(svg)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
