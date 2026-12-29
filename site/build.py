#!/usr/bin/env python3
"""Puts the project site together in site/public: pages, docs and the web app.

    python3 site/build.py                       # everything; compiles the app, which takes minutes
    python3 site/build.py --app reuse --serve   # the app from the last build, then serve the result
    python3 site/build.py --app none            # only the pages and the docs
    python3 site/build.py --no-build --serve    # serve what is there

Needs mdBook for the docs, and Trunk with the toolchain of rust-toolchain.toml for the app.
"""

import argparse
import mimetypes
import shutil
import subprocess
import sys
from functools import partial
from http import HTTPStatus
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlsplit

SITE = Path(__file__).resolve().parent
APP = SITE.parent / "crates" / "cybermind-app"
PUBLIC = SITE / "public"

# The folder of the site on GitHub Pages.
BASE = "/CyberMind/"
PORT = 8790
STATIC = ["index.html", "landing", "shared", "vendor", "presentation"]
# Tools and notes for people who work on the site.
PRIVATE = shutil.ignore_patterns("*.py", "*.md", "__pycache__", ".*", "social.js")

# Windows and some Linux systems have no or other types for these.
TYPES = {
    ".js": "text/javascript",
    ".json": "application/json",
    ".mjs": "text/javascript",
    ".svg": "image/svg+xml",
    ".wasm": "application/wasm",
    ".webp": "image/webp",
    ".woff2": "font/woff2",
}


def copy_static(public: Path) -> None:
    for name in STATIC:
        source = SITE / name
        if source.is_dir():
            shutil.copytree(source, public / name, ignore=PRIVATE)
        else:
            shutil.copy2(source, public / name)
    # Only the source of social.png.
    (public / "shared" / "social" / "index.html").unlink()


def build_docs(public: Path) -> None:
    command = ["mdbook", "build", str(SITE / "docs"), "--dest-dir", str(public / "docs")]
    subprocess.run(command, check=True)
    # GitHub Pages shows only the one at the root. Its links are absolute, so they work from everywhere.
    (public / "docs" / "404.html").rename(public / "404.html")


def build_app(dist: Path) -> None:
    command = ["trunk", "build", "--release", "--locked", "--dist", str(dist)]
    subprocess.run(command, cwd=APP, check=True)


def add_app(dist: Path, public: Path) -> None:
    """Copies the app and puts the bar that leads back to the site above it."""
    target = public / "app"
    shutil.copytree(dist, target, ignore=shutil.ignore_patterns(".*"))
    shutil.copy2(SITE / "app" / "bar.css", target)
    page = target / "index.html"
    html = page.read_text(encoding="utf-8")
    bar = (SITE / "app" / "bar.html").read_text(encoding="utf-8")
    html = replace_once(html, "</head>", '<link rel="stylesheet" href="bar.css">\n  </head>')
    html = replace_once(html, "<body>", f"<body>\n{bar}")
    page.write_text(html, encoding="utf-8")


def replace_once(text: str, old: str, new: str) -> str:
    if text.count(old) != 1:
        sys.exit(f"The page of the app should contain {old} once.")
    return text.replace(old, new)


def build(public: Path, app: str, dist: Path) -> None:
    if app == "build":
        build_app(dist)
    if app != "none" and not (dist / "index.html").exists():
        sys.exit(f"There is no build of the app in {dist}. Use --app build.")
    shutil.rmtree(public, ignore_errors=True)
    public.mkdir(parents=True)
    copy_static(public)
    build_docs(public)
    if app != "none":
        add_app(dist, public)
    size = sum(file.stat().st_size for file in public.rglob("*") if file.is_file())
    print(f"{public}: {size / 1e6:.1f} MB")


class Handler(SimpleHTTPRequestHandler):
    """Serves the site in its folder, as GitHub Pages does."""

    # Keeps connections open, like every real server.
    protocol_version = "HTTP/1.1"
    extensions_map = {**mimetypes.types_map, **TYPES}

    def send_head(self):
        path = unquote(urlsplit(self.path).path)
        if path == "/":
            self.send_response(HTTPStatus.FOUND)
            self.send_header("Location", BASE)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return None
        if not path.startswith(BASE):
            self.send_error(HTTPStatus.NOT_FOUND, f"The site is at {BASE}")
            return None
        return super().send_head()

    def translate_path(self, path: str) -> str:
        return super().translate_path(path.removeprefix(BASE.rstrip("/")))

    def list_directory(self, path):
        self.send_error(HTTPStatus.NOT_FOUND)

    def end_headers(self) -> None:
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def log_request(self, code="-", size="-") -> None:
        """Only errors are of interest."""


class Server(ThreadingHTTPServer):
    # The default, 5, turns browsers away that ask for many files at once.
    request_queue_size = 128

    def handle_error(self, request, client_address) -> None:
        """Browsers drop connections all the time, for example when a page is left."""
        if not isinstance(sys.exception(), ConnectionError):
            super().handle_error(request, client_address)


def serve(public: Path, port: int) -> None:
    server = Server(("127.0.0.1", port), partial(Handler, directory=str(public)))
    print(f"http://127.0.0.1:{port}{BASE}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--app", choices=["build", "reuse", "none"], default="build")
    parser.add_argument("--app-dist", type=Path, default=APP / "dist", help="folder of the built app")
    parser.add_argument("--out", type=Path, default=PUBLIC, help="folder of the site, replaced")
    parser.add_argument("--no-build", action="store_true", help="use what is in the folder")
    parser.add_argument("--serve", action="store_true", help=f"serve the site under {BASE}")
    parser.add_argument("--port", type=int, default=PORT)
    options = parser.parse_args()
    if not options.no_build:
        build(options.out.resolve(), options.app, options.app_dist.resolve())
    if options.serve:
        serve(options.out.resolve(), options.port)


if __name__ == "__main__":
    main()
