#!/usr/bin/env python3
"""Copies the pinned release of three.js from npm into this folder, minified file by file.

    python3 site/vendor/three/vendor.py path/to/esbuild     # esbuild 0.28.2

To update, change VERSION and INTEGRITY (`npm view three@VERSION dist.integrity`) and run it again.
"""

import base64
import hashlib
import io
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
VERSION = "0.188.0"
INTEGRITY = "GaivmqgAanchd5Jcw3qV2BY6HwWjkJsYDIuG7MHFNAiVFqrJJjgUtZR+wfCNNIfoWb7pFGcI5nywzfeyvCamYg=="
ADDONS = [
    "lines/Line2",
    "lines/LineGeometry",
    "lines/LineMaterial",
    "lines/LineSegments2",
    "lines/LineSegmentsGeometry",
]
FILES = {
    "package/build/three.core.js": "three.core.js",
    "package/build/three.module.js": "three.module.js",
    **{f"package/examples/jsm/{name}.js": f"addons/{name}.js" for name in ADDONS},
}


def download() -> bytes:
    with urllib.request.urlopen(f"https://registry.npmjs.org/three/-/three-{VERSION}.tgz") as answer:
        data = answer.read()
    if base64.b64encode(hashlib.sha512(data).digest()).decode() != INTEGRITY:
        sys.exit("the package is not the pinned one")
    return data


def minify(esbuild: str, source: bytes) -> bytes:
    options = ["--minify", "--format=esm", "--target=es2022", "--legal-comments=inline"]
    return subprocess.run([esbuild, *options], input=source, stdout=subprocess.PIPE, check=True).stdout


def main() -> None:
    with tarfile.open(fileobj=io.BytesIO(download())) as package:
        for source, name in FILES.items():
            target = HERE / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(minify(sys.argv[1], package.extractfile(source).read()))
        (HERE / "LICENSE").write_bytes(package.extractfile("package/LICENSE").read())
    (HERE / "VERSION").write_text(f"{VERSION}\n")


if __name__ == "__main__":
    main()
