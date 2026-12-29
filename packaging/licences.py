#!/usr/bin/env python3
"""Collects the licence texts of everything that is inside CyberMind.

    python3 packaging/licences.py write FOLDER            # for the system it runs on
    python3 packaging/licences.py web                     # run by Trunk, for the web app
    python3 packaging/licences.py check                   # all systems; writes nothing

FOLDER gets index.html, with the crates, fonts and icons, and rust-library.html. The crates and their
versions are those of Cargo.lock. It stops when a text is missing or a licence does not fit.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from fnmatch import fnmatch
from html import escape
from pathlib import Path

if sys.version_info < (3, 11):
    sys.exit("The scripts in packaging/ need Python 3.11 or newer.")
import tomllib

ROOT = Path(__file__).resolve().parent.parent
RECORDED = ROOT / "packaging" / "licences"
WEB = "wasm32-unknown-unknown"
TARGETS = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "aarch64-unknown-linux-gnu",
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    WEB,
]

# They ask for a notice. MPL-2.0 also asks where the source is, which the page says for every crate.
FITTING = {
    "0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0",
    "CC0-1.0", "FTL", "ISC", "MIT", "MIT-0", "MPL-2.0", "OFL-1.1", "Unicode-3.0", "Unlicense", "Zlib",
}
# FTL is the licence of FreeType, OFL that of many fonts.
TEXT_NAME = re.compile(r"^(licen[cs]e|unlicen[cs]e|copying|copyright|notice|ftl\.|ofl\.)", re.IGNORECASE)
# A file that source code refers to, such as LICENSE.chromium.
NAMED_FILE = re.compile(r"\bLICEN[CS]E[.-][A-Za-z]\w*")
# Of licences that a crate offers as a choice, or whose texts most crates contain.
USUAL_NAMES = {"LICENSE-MIT", "LICENSE-APACHE", "LICENSE-BOOST"}
SOURCES = {".rs", ".c", ".cc", ".cpp", ".h", ".hpp", ".m", ".S", ".wgsl", ".xml"}
# Not in the program.
SKIPPED_FOLDERS = {"tests", "autotests", "scripts", "examples", "benches"}


class Problem(Exception):
    """A licence that is missing or does not fit."""


@dataclass
class Part:
    name: str
    version: str
    licence: str
    source: str
    texts: list[str]
    accepted: frozenset[str] = frozenset()
    missing: list[str] = field(default_factory=list)


def output(*command: str) -> str:
    done = subprocess.run(command, check=True, cwd=ROOT, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
    return done.stdout.decode("utf-8")


# ---- licences --------------------------------------------------------------


def fits(expression: str, accepted: frozenset[str] = frozenset()) -> bool:
    """Whether a licence such as `MIT OR (Apache-2.0 AND ISC)` allows to give the program to others."""
    tokens = re.findall(r"[()]|[\w.+-]+(?: WITH [\w.-]+)?", expression.replace("/", " OR "))

    def one_of() -> bool:
        result = all_of()
        while tokens and tokens[0] == "OR":
            tokens.pop(0)
            result |= all_of()
        return result

    def all_of() -> bool:
        result = single()
        while tokens and tokens[0] == "AND":
            tokens.pop(0)
            result &= single()
        return result

    def single() -> bool:
        token = tokens.pop(0) if tokens else ""
        if token != "(":
            return token in FITTING or token in accepted
        result = one_of()
        return bool(tokens) and tokens.pop(0) == ")" and result

    return one_of() and not tokens


def files_of(folder: Path) -> list[Path]:
    """The files of a crate that may be in the program."""
    # Windows compares paths in another way, and the page must be the same.
    paths = sorted(folder.rglob("*"), key=Path.as_posix)
    return [p for p in paths if p.is_file() and not SKIPPED_FOLDERS.intersection(p.relative_to(folder).parts)]


def is_text(path: Path) -> bool:
    named = TEXT_NAME.search(path.name) or path.parent.name == "LICENSES"
    return bool(named) and path.suffix != ".rs"


def read_text(path: Path) -> str:
    text = path.read_bytes().decode("utf-8", errors="replace")
    return "\n".join(line.rstrip() for line in text.strip().splitlines())


def own_texts(folder: Path) -> list[str]:
    """The texts in a crate, also those of libraries that it contains."""
    return [read_text(path) for path in files_of(folder) if is_text(path)]


def missing_files(folder: Path) -> set[str]:
    """Licence files that the first lines of the source code refer to and that the crate does not contain."""
    files = files_of(folder)
    named = set()
    for path in files:
        if path.suffix in SOURCES:
            with path.open("rb") as source:
                named.update(NAMED_FILE.findall(source.read(3000).decode("utf-8", errors="replace")))
    return {name for name in named if name.upper() not in USUAL_NAMES} - {path.name for path in files}


# ---- parts -----------------------------------------------------------------


def linked(target: str) -> list[tuple[str, str]]:
    """Names and versions of the crates in the programs, without build tools and procedural macros."""
    programs = ["cybermind-app"] if target == WEB else ["cybermind-app", "cybermind-mcp"]
    packages = [word for program in programs for word in ("-p", program)]
    tree = output(
        "cargo", "tree", "--locked", *packages, "--target", target,
        "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}",
    )
    crates = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    return sorted((name, version.removeprefix("v")) for name, version in crates)


class Library:
    """What is known about all crates in Cargo.lock."""

    def __init__(self) -> None:
        metadata = json.loads(output("cargo", "metadata", "--locked", "--format-version", "1"))
        self.packages = {(p["name"], p["version"]): p for p in metadata["packages"]}
        self.recorded = tomllib.loads((RECORDED / "texts.toml").read_text(encoding="utf-8"))
        self.unneeded = [entry for entries in self.recorded.values() for entry in entries]

    def crate(self, name: str, version: str) -> Part | None:
        package = self.packages[name, version]
        if package["source"] is None:
            return None  # CyberMind itself
        folder = Path(package["manifest_path"]).parent
        recorded = self.entries("text", name)
        corrected = next(iter(self.entries("licence", name)), {})
        return Part(
            name,
            version,
            corrected.get("licence") or package["license"] or "",
            f"https://crates.io/crates/{name}/{version}",
            own_texts(folder) + [read_text(RECORDED / entry["file"]) for entry in recorded],
            frozenset(corrected.get("accepted", [])),
            sorted(missing_files(folder) - {entry.get("named") for entry in recorded}),
        )

    def entries(self, kind: str, name: str) -> list[dict]:
        """What texts.toml says about a crate."""
        found = [entry for entry in self.recorded[kind] if any(fnmatch(name, c) for c in entry["crates"])]
        self.unneeded = [entry for entry in self.unneeded if entry not in found]
        return found


def bundled() -> list[Part]:
    """What is in the program and not from a crate. The KaTeX fonts come with ratex-katex-fonts."""
    icons = ROOT / "crates/cybermind-app/assets/icons/LICENSE"
    fonts = ROOT / "assets/fonts/license.txt"
    return [
        Part("IBM Plex Sans, a font", "", "OFL-1.1", "https://github.com/IBM/plex", [read_text(fonts)]),
        Part("Lucide, the icons", "", "ISC AND MIT", "https://lucide.dev", [read_text(icons)]),
    ]


def parts(target: str, library: Library) -> list[Part]:
    crates = [library.crate(name, version) for name, version in linked(target)]
    found = bundled() + [crate for crate in crates if crate]
    problems = [f"{part.name} {part.version}: {what}" for part in found for what in problems_of(part)]
    if problems:
        raise Problem(f"For {target}:\n  " + "\n  ".join(problems))
    return found


def problems_of(part: Part) -> list[str]:
    problems = []
    if not part.texts or not all(part.texts):
        problems.append("no licence text; see packaging/licences/texts.toml")
    for name in part.missing:
        problems.append(f"the source code names {name}, which is not there; see packaging/licences/texts.toml")
    if not fits(part.licence, part.accepted):
        problems.append(f"the licence {part.licence or '(none)'} does not fit; see FITTING in licences.py")
    return problems


# ---- the pages -------------------------------------------------------------

PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Licences of CyberMind</title>
<link rel="icon" href="data:,">
<style>
:root {{ color-scheme: light dark; }}
html {{ background: light-dark(#ffffff, #16181f); color: light-dark(#23262f, #e4e6ee); }}
body {{ max-width: 52rem; margin: 2rem auto; padding: 0 1rem; font: 16px/1.5 system-ui, sans-serif;
  overflow-wrap: anywhere; }}
a {{ color: light-dark(#2342ad, #a9bcff); }}
td:last-child a {{ display: inline-block; min-width: 1.5rem; line-height: 1.5rem; }}
table {{ border-collapse: collapse; width: 100%; }}
td, th {{ text-align: left; vertical-align: top; padding: .2rem 1rem .2rem 0; }}
pre {{ white-space: pre-wrap; font-size: .85rem; }}
</style>
</head>
<body>
<h1>Licences of CyberMind {version}</h1>
<p>CyberMind is free to use, change and share under the MIT License. It contains the libraries, fonts and
icons in this list, and the <a href="rust-library.html">Rust standard library</a>.
The names lead to the source, the numbers to the texts below.</p>
<h2>CyberMind</h2>
<pre>{own}</pre>
<h2>Parts</h2>
<table>
<tr><th>Name</th><th>Licence</th><th>Texts</th></tr>
{rows}
</table>
<h2>Texts</h2>
{texts}
</body>
</html>
"""


def page(found: list[Part]) -> str:
    """One table of all parts, and each text once."""
    numbers: dict[str, int] = {}
    rows = []
    for part in found:
        own = sorted({numbers.setdefault(text, len(numbers) + 1) for text in part.texts})
        links = " ".join(f'<a href="#text-{number}">{number}</a>' for number in own)
        name = f'<a href="{escape(part.source)}">{escape(f"{part.name} {part.version}".strip())}</a>'
        rows.append(f"<tr><td>{name}</td><td>{escape(part.licence)}</td><td>{links}</td></tr>")
    texts = [
        f'<h3 id="text-{number}">{number}</h3>\n<pre>{escape(text)}</pre>' for text, number in numbers.items()
    ]
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    own = escape(read_text(ROOT / "LICENSE"))
    return PAGE.format(version=version, own=own, rows="\n".join(rows), texts="\n".join(texts))


def rust_library() -> Path:
    path = Path(output("rustc", "--print", "sysroot").strip()) / "share/doc/rust/COPYRIGHT-library.html"
    if not path.is_file():
        raise Problem(f"The Rust toolchain has no {path}. Install it with rustup.")
    return path


def host() -> str:
    return re.search(r"^host: (\S+)$", output("rustc", "-vV"), re.MULTILINE)[1]


def write(folder: Path, target: str) -> None:
    text = page(parts(target, Library()))
    library = rust_library()
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "index.html").write_text(text, encoding="utf-8", newline="\n")
    shutil.copyfile(library, folder / "rust-library.html")


def check() -> None:
    rust_library()
    library = Library()
    for target in TARGETS:
        print(f"{target}: {len(parts(target, library))} parts")
    if library.unneeded:
        entries = "\n  ".join(str(entry) for entry in library.unneeded)
        raise Problem(f"No crate needs these entries of packaging/licences/texts.toml any more:\n  {entries}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check")
    writing = commands.add_parser("write")
    writing.add_argument("folder", type=Path)
    commands.add_parser("web")
    args = parser.parse_args()
    try:
        if args.command == "check":
            check()
        elif args.command == "web":
            write(Path(os.environ["TRUNK_STAGING_DIR"]) / "licences", WEB)
        else:
            write(args.folder, host())
    except Problem as problem:
        sys.exit(str(problem))


if __name__ == "__main__":
    main()
