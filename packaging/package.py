#!/usr/bin/env python3
"""Builds installers and update archives for the system it runs on.

    python3 packaging/package.py build                  # into dist/
    python3 packaging/package.py manifest URL           # dist/latest.json for all archives in dist/
    python3 packaging/package.py checksums              # dist/SHA256SUMS, after signing everything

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
import struct
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

import licences  # before tomllib, because it says which Python is needed
import tomllib

ROOT = Path(__file__).resolve().parent.parent
PACKAGING = ROOT / "packaging"
DIST = ROOT / "dist"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
PROGRAMS = ["cybermind", "cybermind-mcp"]
HOMEPAGE = "https://cyberdynecorp.github.io/CyberMind/"
# Linux packages of libraries that the app looks for when it starts, so that nothing else names them.
LOADED_LIBRARIES = ["libwayland-client0", "libvulkan1 | libegl1"]
# Accounts of containers and of GitHub, where Microsoft's C compiler writes the home folder into programs.
NOBODY = {"root", "runner", "runneradmin"}
MACHINES = {"arm64": "aarch64", "AMD64": "x86_64"}
MACHINE = MACHINES.get(platform.machine(), platform.machine())


def run(*command: str | Path) -> None:
    subprocess.run([str(part) for part in command], check=True, cwd=ROOT)


def build_programs() -> list[Path]:
    target = target_folder()
    run("cargo", "build", "--release", "-p", "cybermind-app", "-p", "cybermind-mcp",
        "--target-dir", target, "--config", without_folder_names(target))
    suffix = ".exe" if platform.system() == "Windows" else ""
    programs = [target / "release" / (name + suffix) for name in PROGRAMS]
    for program in programs:
        refuse_home_folder(program, Path.home())
    return programs


def target_folder() -> Path:
    metadata = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        check=True, cwd=ROOT, capture_output=True, text=True,
    )
    folder = Path(json.loads(metadata.stdout)["target_directory"])
    if platform.system() == "Darwin" and folder.is_relative_to(Path.home()):
        # The compiler for Metal writes the names of its files into the program.
        return Path(tempfile.gettempdir()) / "cybermind-target"
    return folder


def without_folder_names(target: Path) -> str:
    """A setting for cargo, which would otherwise write the folders of this computer into the programs.

    Unlike the variable RUSTFLAGS it is added to the flags in .cargo/config.toml.
    """
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    # The last one that fits counts.
    names = {cargo: "/cargo", ROOT: "/cybermind", target: "/target"}
    flags = [f"--remap-path-prefix={folder}={name}" for folder, name in names.items()]
    return f"target.{licences.host()}.rustflags={json.dumps(flags, ensure_ascii=False)}"


def refuse_home_folder(program: Path, home: Path) -> None:
    """Its name is usually that of a person."""
    if home.name in NOBODY:
        return
    content = program.read_bytes()
    if any(f"{folder}/".encode() in content or f"{folder}\\".encode() in content
           for folder in (home, home.as_posix())):
        raise SystemExit(f"{program.name} contains the name of your home folder, {home}. Set CARGO_HOME and "
                         "CARGO_TARGET_DIR to folders outside of it, unset RUSTFLAGS, and build again.")


def mac_version(version: str) -> str:
    """macOS knows only numbers, so 0.1.0-beta.1 is 0.1.0 there."""
    return version.partition("-")[0]


def debian_version(version: str) -> str:
    """For Debian 0.1.0-beta.1 is newer than 0.1.0, but 0.1.0~beta.1 is older."""
    return version.replace("-", "~", 1)


def write_licences(folder: Path) -> None:
    try:
        licences.write(folder, licences.host())
    except licences.Problem as problem:
        raise SystemExit(str(problem)) from problem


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
        "CFBundleShortVersionString": mac_version(VERSION),
        "CFBundleVersion": mac_version(VERSION),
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
    write_licences(contents / "Resources/licences")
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
    shutil.copy2(PACKAGING / "icon.svg", folder / "cybermind.svg")
    write_licences(folder / "licences")
    write_update_archive(folder, f"linux-{MACHINE}")

    for name in ("install.sh", "uninstall.sh", "cybermind.desktop", "cybermind.xml"):
        shutil.copy2(PACKAGING / "linux" / name, folder)
    with tarfile.open(DIST / f"CyberMind-{VERSION}-linux-{MACHINE}.tar.gz", "w:gz") as archive:
        archive.add(folder, "CyberMind")
    if shutil.which("dpkg-deb"):
        package_deb(programs, folder / "licences", work / "deb")


def package_deb(programs: list[Path], licence_pages: Path, root: Path) -> None:
    architecture = {"x86_64": "amd64", "aarch64": "arm64"}[MACHINE]
    places = {
        PACKAGING / "icon.svg": "usr/share/icons/hicolor/scalable/apps/cybermind.svg",
        PACKAGING / "linux/cybermind.desktop": "usr/share/applications/cybermind.desktop",
        PACKAGING / "linux/cybermind.xml": "usr/share/mime/packages/cybermind.xml",
        ROOT / "LICENSE": "usr/share/doc/cybermind/copyright",
    }
    places |= {program: f"usr/bin/{program.name}" for program in programs}
    for source, place in places.items():
        (root / place).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, root / place)
    # Not in share/doc, which some systems leave out.
    shutil.copytree(licence_pages, root / "usr/share/cybermind/licences")
    size = sum(path.stat().st_size for path in root.rglob("*") if path.is_file()) // 1024
    depends = ", ".join([linked_libraries(programs), *LOADED_LIBRARIES])
    (root / "DEBIAN").mkdir()
    (root / "DEBIAN/control").write_text(
        f"Package: cybermind\nVersion: {debian_version(VERSION)}\nArchitecture: {architecture}\n"
        "Maintainer: CyberMind\nSection: editors\nPriority: optional\n"
        f"Installed-Size: {size}\nDepends: {depends}\n"
        "Recommends: mesa-vulkan-drivers, ca-certificates, xdg-utils, gnome-keyring | kwalletmanager\n"
        f"Homepage: {HOMEPAGE}\nDescription: Mind map and diagram editor\n"
    )
    run("dpkg-deb", "--root-owner-group", "--build", root, DIST / f"cybermind_{VERSION}_{architecture}.deb")


def linked_libraries(programs: list[Path]) -> str:
    """The packages with the libraries that the programs were linked with, and their lowest versions."""
    with tempfile.TemporaryDirectory() as folder:
        control = Path(folder) / "debian/control"
        control.parent.mkdir()
        control.write_text("Source: cybermind\n\nPackage: cybermind\nArchitecture: any\n")
        found = subprocess.run(
            ["dpkg-shlibdeps", "-O", *programs], check=True, cwd=folder, capture_output=True, text=True
        )
    return found.stdout.strip().removeprefix("shlibs:Depends=")


# ---- Windows ----------------------------------------------------------------


def has_icon(program: Path, icon: Path) -> bool:
    """Whether every picture of the icon file is in the program."""
    content, pictures = program.read_bytes(), icon.read_bytes()
    count = int.from_bytes(pictures[4:6], "little")
    entries = [struct.unpack_from("<II", pictures, 6 + 16 * number + 8) for number in range(count)]
    return all(pictures[start : start + size] in content for size, start in entries)


def package_windows(programs: list[Path], work: Path) -> None:
    folder = work / "CyberMind"
    folder.mkdir()
    for program in programs:
        if b"VCRUNTIME140.dll\0" in program.read_bytes():
            raise SystemExit(f"{program.name} needs the Visual C++ runtime; see .cargo/config.toml")
        shutil.copy2(program, folder)
    icon = PACKAGING / "windows/CyberMind.ico"
    if not has_icon(folder / "cybermind.exe", icon):
        raise SystemExit("cybermind.exe has no icon; see crates/cybermind-app/build.rs")
    shutil.copy2(icon, folder)
    write_licences(folder / "licences")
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


def checksums() -> None:
    """Packages and archives of this version, in the form that `sha256sum --check` reads."""
    files = [path for path in sorted(DIST.iterdir()) if VERSION in path.name]
    if not files:
        raise SystemExit(f"there are no packages of {VERSION} in dist/")
    lines = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in files]
    (DIST / "SHA256SUMS").write_text("".join(lines), newline="\n")
    print("dist/SHA256SUMS:", len(files), "files")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build")
    commands.add_parser("checksums")
    release = commands.add_parser("manifest")
    release.add_argument("url", help="where the archives will be downloaded from")
    release.add_argument("--notes", default="", help="what is new")
    args = parser.parse_args()
    if args.command == "build":
        build()
    elif args.command == "checksums":
        checksums()
    else:
        manifest(args.url, args.notes)


if __name__ == "__main__":
    main()
