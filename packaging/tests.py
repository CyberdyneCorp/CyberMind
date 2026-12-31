#!/usr/bin/env python3
"""Tests of the scripts in this folder: python3 packaging/tests.py"""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import licences
import package
from licences import Part, fits, missing_files, own_texts, page, problems_of


class Licences(unittest.TestCase):
    def test_one_fitting_choice_is_enough(self):
        for expression in ["MIT", "MIT/Apache-2.0", "Apache-2.0 OR GPL-2.0-only", "GPL-3.0 OR (MIT AND ISC)",
                           "Apache-2.0 WITH LLVM-exception OR GPL-2.0"]:
            self.assertTrue(fits(expression), expression)

    def test_every_required_licence_has_to_fit(self):
        for expression in ["", "GPL-3.0-only", "MIT AND GPL-3.0-only", "(MIT OR ISC) AND AGPL-3.0",
                           "(MIT", "MIT MIT", "GPL-2.0 WITH Classpath-exception-2.0"]:
            self.assertFalse(fits(expression), expression)

    def test_missing_texts_and_bad_licences_are_problems(self):
        self.assertEqual(problems_of(Part("a", "1", "MIT", "", ["text"])), [])
        self.assertIn("no licence text", problems_of(Part("a", "1", "MIT", "", []))[0])
        self.assertIn("GPL-3.0", problems_of(Part("a", "1", "GPL-3.0", "", ["text"]))[0])

    def test_texts_of_libraries_inside_a_crate_are_found(self):
        with tempfile.TemporaryDirectory() as folder:
            for name in ["LICENSE", "c/COPYING.LIB", "c/LICENSES/BSD.txt", "tests/LICENSE", "src/licence.rs"]:
                path = Path(folder, name)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(name)
            self.assertEqual(own_texts(Path(folder)), ["LICENSE", "c/COPYING.LIB", "c/LICENSES/BSD.txt"])

    def test_equal_texts_are_shown_once_and_escaped(self):
        html = page([Part(name, "1", "MIT", "https://example.org", ["<b>"]) for name in "ab"])
        self.assertEqual(html.count("<pre>&lt;b&gt;</pre>"), 1)
        self.assertEqual(html.count('href="#text-1"'), 2)

    def test_every_recorded_text_exists(self):
        files = {entry["file"] for entry in licences.Library().recorded["text"]}
        there = {path.name for path in licences.RECORDED.glob("*.txt")}
        self.assertEqual(files, there)

    def test_licence_files_that_the_source_code_names_have_to_be_there(self):
        with tempfile.TemporaryDirectory() as folder:
            crate = Path(folder)
            (crate / "LICENSE.there").write_text("text")
            (crate / "lib.rs").write_text("// See LICENSE-MIT, LICENSE.there and the LICENSE.chromium file.")
            self.assertEqual(missing_files(crate), {"LICENSE.chromium"})
        part = Part("a", "1", "MIT", "", ["text"], missing=["LICENSE.chromium"])
        self.assertIn("LICENSE.chromium", problems_of(part)[0])

    def test_a_licence_is_accepted_only_where_it_is_recorded(self):
        lgpl = "MIT AND LGPL-2.1-or-later"
        accepted = frozenset(["LGPL-2.1-or-later"])
        self.assertEqual(problems_of(Part("a", "1", lgpl, "", ["text"], accepted)), [])
        self.assertIn("LGPL", problems_of(Part("a", "1", lgpl, "", ["text"]))[0])

    def test_libraries_inside_crates_are_named(self):
        parts = {part.name: part for part in licences.parts("x86_64-unknown-linux-gnu", licences.Library())}
        for name, licence, notice in [
            ("accesskit", "BSD-3-Clause", "The Chromium Authors"),
            ("aws-lc-sys", "BSD-3-Clause", "The name of the author may not be used to endorse"),
            ("freetype-sys", "FTL", "Computing Research Labs"),
            ("wayland-protocols-plasma", "LGPL-2.1-or-later", "GNU LESSER GENERAL PUBLIC LICENSE"),
        ]:
            self.assertIn(licence, parts[name].licence)
            self.assertIn(notice, " ".join("\n".join(parts[name].texts).split()), name)


class Programs(unittest.TestCase):
    def test_the_home_folder_is_not_in_a_program(self):
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder, "cybermind")
            home = Path("/Users/somebody")
            program.write_bytes(b"\0/cargo/registry/src/lib.rs\0/Users/somebody-else/x")
            package.refuse_home_folder(program, home)
            program.write_bytes(b"\0/Users/somebody/.cargo/registry/src/lib.rs\0")
            with self.assertRaises(SystemExit):
                package.refuse_home_folder(program, home)
            program.write_bytes(b"/org/a11y/atspi/accessible/root/org")
            package.refuse_home_folder(program, Path("/root"))


    def test_the_icon_is_looked_for_in_the_windows_program(self):
        icon = package.PACKAGING / "windows/CyberMind.ico"
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder, "cybermind.exe")
            program.write_bytes(b"MZ" + icon.read_bytes()[6 + 4 * 16 :])
            self.assertTrue(package.has_icon(program, icon))
            program.write_bytes(b"MZ")
            self.assertFalse(package.has_icon(program, icon))


class Versions(unittest.TestCase):
    def test_a_test_version_is_older_than_the_version_itself(self):
        self.assertEqual(package.debian_version("0.1.0-beta.1"), "0.1.0~beta.1")
        self.assertEqual(package.debian_version("0.1.0"), "0.1.0")

    def test_macos_gets_only_numbers(self):
        self.assertEqual(package.mac_version("0.1.0-beta.1"), "0.1.0")
        self.assertEqual(package.mac_version("0.1.0"), "0.1.0")


@unittest.skipIf(sys.platform == "win32", "needs a shell")
class LinuxInstaller(unittest.TestCase):
    def test_the_menu_entry_works_in_folders_with_unusual_names(self):
        for name, written in [("my home", "my home"), ("a&b|c", "a&b|c"), ("a$b", r"a\\$b"), ("50%", "50%%"),
                              ('"`', r"\\" + '"' + r"\\`"), ("a\\b", r"a\\\\b")]:
            with self.subTest(name), tempfile.TemporaryDirectory() as folder:
                files, home = Path(folder, "CyberMind"), Path(folder, name)
                shutil.copytree(package.PACKAGING / "linux", files)
                (files / "licences").mkdir()
                for file in ["cybermind", "cybermind-mcp", "cybermind.svg", "licences/index.html"]:
                    (files / file).write_text("")
                settings = {"HOME": str(home), "PATH": os.environ["PATH"]}
                subprocess.run(["sh", files / "install.sh"], check=True, env=settings, capture_output=True)
                entry = (home / ".local/share/applications/cybermind.desktop").read_text()
                program = f"{folder}/{written}/.local/share/cybermind-app/cybermind"
                self.assertIn(f'\nExec="{program}" %f\n', entry)
                self.assertEqual(entry.count("Exec="), 1)


if __name__ == "__main__":
    unittest.main()
