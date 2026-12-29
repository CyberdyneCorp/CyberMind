#!/usr/bin/env python3
"""Checks the links, anchors and pictures of the documentation in a built site.

    python3 site/build.py --app none
    python3 site/docs/tools/check.py site/public

Prints the addresses outside the site, which it does not visit.
"""

import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

SOURCES = {"img": "src", "script": "src", "iframe": "src", "source": "srcset", "a": "href", "link": "href"}
# Built by other parts of the site, and left out of quick builds.
OTHER_PARTS = ("app", "presentation", "index.html")


class Page(HTMLParser):
    """The addresses a page refers to, and the names that others can refer to."""

    def __init__(self, path: Path):
        super().__init__()
        self.addresses: list[tuple[str, str]] = []
        self.names: set[str] = set()
        self.problems: list[str] = []
        self.feed(path.read_text(encoding="utf-8"))

    def handle_starttag(self, tag: str, attributes: list[tuple[str, str | None]]) -> None:
        values = dict(attributes)
        self.names.update(filter(None, (values.get("id"), values.get("name"))))
        if address := values.get(SOURCES.get(tag, "")):
            self.addresses.append((tag, address))
        if tag == "img" and "alt" not in values:
            self.problems.append(f"no alternative text: {values.get('src')}")


class Checker:
    def __init__(self, site: Path):
        self.site = site
        self.pages = {path: Page(path) for path in sorted((site / "docs").glob("*.html"))}
        self.outside: set[str] = set()

    def problem(self, path: Path, tag: str, address: str) -> str | None:
        parts = urlsplit(address)
        if parts.scheme or parts.netloc:
            self.outside.add(address)
            return None if tag == "a" else f"loaded from outside: {address}"
        if parts.path.startswith("/"):
            return f"not relative: {address}"
        target = (path.parent / unquote(parts.path)).resolve() if parts.path else path
        return self.missing(target, address) or self.no_such_place(target, parts.fragment, address)

    def missing(self, target: Path, address: str) -> str | None:
        if not target.is_relative_to(self.site):
            return f"leaves the site: {address}"
        inside = target.relative_to(self.site).parts
        if target.exists() or (inside and inside[0] in OTHER_PARTS):
            return None
        return f"missing: {address}"

    def no_such_place(self, target: Path, name: str, address: str) -> str | None:
        page = self.pages.get(target / "index.html" if target.is_dir() else target)
        if not name or not page or unquote(name) in page.names:
            return None
        return f"no such place on the page: {address}"

    def problems(self) -> list[str]:
        found = []
        for path, page in self.pages.items():
            links = (self.problem(path, tag, address) for tag, address in page.addresses)
            found += [f"{path.name}: {text}" for text in [*page.problems, *filter(None, links)]]
        return found


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    checker = Checker(Path(sys.argv[1]).resolve())
    problems = checker.problems()
    print("\n".join(sorted(checker.outside)))
    if not checker.pages or problems:
        sys.exit("\n".join(problems) or "There are no pages.")
    links = sum(len(page.addresses) for page in checker.pages.values())
    print(f"{len(checker.pages)} pages with {links} addresses are fine.")


if __name__ == "__main__":
    main()
