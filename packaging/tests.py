#!/usr/bin/env python3
"""Tests of the scripts in this folder: python3 packaging/tests.py"""

import tempfile
import unittest
from pathlib import Path

import licences
from licences import Part, fits, own_texts, page, problems_of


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
        files = {entry["file"] for entry in licences.Library().recorded}
        there = {path.name for path in licences.RECORDED.glob("*.txt")}
        self.assertEqual(files, there)


if __name__ == "__main__":
    unittest.main()
