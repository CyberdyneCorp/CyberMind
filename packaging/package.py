#!/usr/bin/env python3
"""Builds installers and update archives for the system it runs on.

    python3 packaging/package.py build                  # into dist/
    python3 packaging/package.py manifest URL           # dist/latest.json for all archives in dist/

Settings, all optional, from the environment:

    CYBERMIND_UPDATE_URL     address of latest.json; without it the app never looks for updates
    CYBERMIND_UPDATE_KEY     public key that updates must be signed for
    CYBERMIND_SIGN_IDENTITY  "Developer ID Application: …" for a Mac; otherwise signed ad hoc
"""

import argparse
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKAGING = ROOT / "packaging"
DIST = ROOT / "dist"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
PROGRAMS = ["cybermind", "cybermind-mcp"]
MACHINES = {"arm64": "aarch64", "AMD64": "x86_64"}
MACHINE = MACHINES.get(platform.machine(), platform.machine())


def run(*command: str | Path) -> None:
    subprocess.run([str(part) for part in command], check=True, cwd=ROOT)


def build_programs() -> list[Path]:
    run("cargo", "build", "--release", "-p", "cybermind-app", "-p", "cybermind-mcp")
    metadata = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        check=True, cwd=ROOT, capture_output=True, text=True,
    )
    folder = Path(json.loads(metadata.stdout)["target_directory"]) / "release"
    suffix = ".exe" if platform.system() == "Windows" else ""
    return [folder / (name + suffix) for name in PROGRAMS]


def write_update_archive(folder: Path, system: str) -> None:
    """Zips a folder in the form the updater expects: one folder at the top."""
    target = DIST / f"CyberMind-{VERSION}-{system}.zip"
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(folder.rglob("*")):
            if path.is_file():
                archive.write(path, path.relative_to(folder.parent))


# ---- macOS ------------------------------------------------------------------


def info_plist() -> dict:
    def document(name: str, extension: str, role: str, rank: str) -> dict:
        return {
            "CFBundleTypeName": name,
            "CFBundleTypeExtensions": [extension],
            "CFBundleTypeRole": role,
            "LSHandlerRank": rank,
        }

    return {
        "CFBundleName": "CyberMind",
        "CFBundleDisplayName": "CyberMind",
        "CFBundleIdentifier": "app.cybermind.CyberMind",
        "CFBundleExecutable": "cybermind",
        "CFBundleIconFile": "CyberMind",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": VERSION,
        "CFBundleVersion": VERSION,
        "LSApplicationCategoryType": "public.app-category.productivity",
        "LSMinimumSystemVersion": "11.0",
        "NSHighResolutionCapable": True,
        "CFBundleDocumentTypes": [
            document("CyberMind map", "cybermind", "Editor", "Owner"),
            # Other apps stay the default for their own files.
            document("XMind map", "xmind", "Viewer", "Alternate"),
        ],
    }


def mac_icon(target: Path) -> None:
    with tempfile.TemporaryDirectory() as folder:
        icons = Path(folder) / "icon.iconset"
        icons.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale, suffix in ((1, ""), (2, "@2x")):
                pixels = str(size * scale)
                output = icons / f"icon_{size}x{size}{suffix}.png"
                subprocess.run(
                    ["sips", "-z", pixels, pixels, PACKAGING / "icon.png", "--out", output],
                    check=True, stdout=subprocess.DEVNULL,
                )
        run("iconutil", "-c", "icns", icons, "-o", target)


def package_mac(programs: list[Path], work: Path) -> None:
    app = work / "CyberMind.app"
    contents = app / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    (contents / "Resources").mkdir()
    for program in programs:
        shutil.copy2(program, contents / "MacOS")
    (contents / "Info.plist").write_bytes(plistlib.dumps(info_plist()))
    mac_icon(contents / "Resources/CyberMind.icns")

    identity = os.environ.get("CYBERMIND_SIGN_IDENTITY", "-")
    hardened = [] if identity == "-" else ["--options", "runtime", "--timestamp"]
    for part in (contents / "MacOS/cybermind-mcp", app):
        run("codesign", "--force", *hardened, "--sign", identity, part)
    run("codesign", "--verify", "--strict", app)

    write_update_archive(app, f"macos-{MACHINE}")
    (work / "Applications").symlink_to("/Applications")
    image = DIST / f"CyberMind-{VERSION}-{MACHINE}.dmg"
    run("hdiutil", "create", "-quiet", "-ov", "-volname", "CyberMind", "-srcfolder", work,
        "-format", "UDZO", image)


# ---- Linux ------------------------------------------------------------------


def package_linux(programs: list[Path], work: Path) -> None:
    folder = work / "CyberMind"
    folder.mkdir()
    for program in programs:
        shutil.copy2(program, folder)
    shutil.copy2(PACKAGING / "icon.png", folder / "cybermind.png")
    write_update_archive(folder, f"linux-{MACHINE}")

    for name in ("install.sh", "cybermind.desktop", "cybermind.xml"):
        shutil.copy2(PACKAGING / "linux" / name, folder)
    with tarfile.open(DIST / f"CyberMind-{VERSION}-linux-{MACHINE}.tar.gz", "w:gz") as archive:
        archive.add(folder, "CyberMind")
    if shutil.which("dpkg-deb"):
        package_deb(programs, work / "deb")


def package_deb(programs: list[Path], root: Path) -> None:
    architecture = {"x86_64": "amd64", "aarch64": "arm64"}[MACHINE]
    places = {
        PACKAGING / "icon.png": "usr/share/icons/hicolor/1024x1024/apps/cybermind.png",
        PACKAGING / "linux/cybermind.desktop": "usr/share/applications/cybermind.desktop",
        PACKAGING / "linux/cybermind.xml": "usr/share/mime/packages/cybermind.xml",
    }
    places |= {program: f"usr/bin/{program.name}" for program in programs}
    for source, place in places.items():
        (root / place).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, root / place)
    (root / "DEBIAN").mkdir()
    (root / "DEBIAN/control").write_text(
        f"Package: cybermind\nVersion: {VERSION}\nArchitecture: {architecture}\n"
        "Maintainer: CyberMind\nSection: editors\nPriority: optional\n"
        "Depends: libc6, libfontconfig1, libxkbcommon0, libxkbcommon-x11-0, libxcb1\n"
        "Recommends: gnome-keyring | kwalletmanager\n"
        "Description: Mind map editor\n"
    )
    run("dpkg-deb", "--root-owner-group", "--build", root, DIST)


# ---- Windows ----------------------------------------------------------------


def package_windows(programs: list[Path], work: Path) -> None:
    folder = work / "CyberMind"
    folder.mkdir()
    for program in programs:
        shutil.copy2(program, folder)
    shutil.copy2(PACKAGING / "windows/CyberMind.ico", folder)
    write_update_archive(folder, f"windows-{MACHINE}")
    if compiler := shutil.which("iscc"):
        run(compiler, f"/DVersion={VERSION}", f"/DFiles={folder}", f"/O{DIST}",
            f"/FCyberMind-{VERSION}-setup", PACKAGING / "windows/setup.iss")
    else:
        print("Inno Setup (iscc) was not found, so there is only the zip file")


# ---- commands ---------------------------------------------------------------


def build() -> None:
    packagers = {"Darwin": package_mac, "Linux": package_linux, "Windows": package_windows}
    programs = build_programs()
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        packagers[platform.system()](programs, Path(work))
    for path in sorted(DIST.iterdir()):
        print(path.relative_to(ROOT), f"{path.stat().st_size / 1e6:.1f} MB")


def manifest(url: str, notes: str) -> None:
    prefix = f"CyberMind-{VERSION}-"
    files = {
        path.stem.removeprefix(prefix): {
            "url": f"{url.rstrip('/')}/{path.name}",
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        }
        for path in sorted(DIST.glob(f"{prefix}*.zip"))
    }
    if not files:
        raise SystemExit(f"there are no archives of {VERSION} in dist/")
    text = json.dumps({"version": VERSION, "notes": notes, "files": files}, indent=2)
    (DIST / "latest.json").write_text(text)
    print("dist/latest.json:", ", ".join(files))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build")
    release = commands.add_parser("manifest")
    release.add_argument("url", help="where the archives will be downloaded from")
    release.add_argument("--notes", default="", help="what is new")
    args = parser.parse_args()
    if args.command == "build":
        build()
    else:
        manifest(args.url, args.notes)


if __name__ == "__main__":
    main()
