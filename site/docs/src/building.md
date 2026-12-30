# Building

CyberMind is written in Rust. One command builds the desktop app, and another one the web app.

```sh
git clone https://github.com/CyberdyneCorp/CyberMind.git
cd CyberMind
```

## What you need

- [Rust](https://rustup.rs) through `rustup`. The file `rust-toolchain.toml` selects the version (1.100) and the target for the web.
- For the web app: [Trunk](https://trunkrs.dev), and Python 3.11 or newer, which collects the licence texts.
- On a Mac: the command line tools of Xcode.
- On Linux: some system libraries. This is the list for Ubuntu 22.04:

```sh
sudo apt-get install libfontconfig-dev libwayland-dev libx11-xcb-dev libxkbcommon-x11-dev libvulkan1
```

The first build compiles all libraries. It takes several minutes and a few gigabytes of disk space.

## Desktop

```sh
cargo run --release -p cybermind-app
cargo run --release -p cybermind-app -- map.xmind   # opens a file
```

The program is `target/release/cybermind`. It has everything inside and can be copied anywhere on the same system.
[Packages and updates](packaging.md) describes installers.

## Web

```sh
cd crates/cybermind-app
trunk serve             # http://127.0.0.1:8080
trunk build --release   # files in dist/
```

Any web server can serve the files in `dist/`, from any folder, because all addresses in it are relative.

- Use HTTPS. Browsers allow WebGPU and the clipboard only there and on `127.0.0.1`.
- Serve `.wasm` files as `application/wasm`, and compressed.
- `Cross-Origin-*` headers are not needed: the app runs in one thread.
- If you send a `Content-Security-Policy`, the assistant needs `https://api.anthropic.com` in `connect-src`.

## This site

The site with these pages is in `site/`. It needs [mdBook](https://rust-lang.github.io/mdBook/) 0.5 and Python 3.

```sh
python3 site/build.py --app none --serve   # pages and docs, without compiling the app
python3 site/build.py --serve              # everything
```

It is then at `http://127.0.0.1:8790/CyberMind/`.
