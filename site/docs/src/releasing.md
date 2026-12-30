# Publishing a version

The steps to publish a version, and who does them. **Automatic** steps are done by GitHub or a script. **Owner** steps need a decision, an
account or a secret, and nothing does them by itself. Only a [test version](https://github.com/CyberdyneCorp/CyberMind/releases/tag/v0.1.0-beta.1) has been published yet.

| | Step | Who |
|---|---|---|
| 1 | [Version and changelog](#1-version-and-changelog) | By hand, in a pull request |
| 2 | [Address and key for updates](#2-address-and-key-for-updates) | **Owner**, once |
| 3 | [Tag](#3-tag) | **Owner** |
| 4 | [Tests, licences and packages](#4-tests-licences-and-packages) | Automatic |
| 5 | [Sign and notarise for the Mac](#5-sign-and-notarise-for-the-mac) | **Owner** |
| 6 | [Sign for Windows](#6-sign-for-windows) | **Owner**, optional |
| 7 | [Try the packages](#7-try-the-packages) | **Owner** |
| 8 | [Manifest and checksums](#8-manifest-and-checksums) | Script |
| 9 | [Sign the update](#9-sign-the-update) | **Owner** |
| 10 | [Upload](#10-upload) | **Owner** |
| 11 | [Tell people](#11-tell-people) | By hand, in a pull request |

## Before the first version

One licence needs your decision: a library for Linux is made from protocol descriptions of KDE under the LGPL. D4 in the
design of `prepare-first-release`, in [`openspec/changes`](https://github.com/CyberdyneCorp/CyberMind/tree/main/openspec/changes), says why
it was accepted. GPUI needs this library, so there are no Linux packages without it.

## 1. Version and changelog

Set `version` in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, and write what is new for users in `CHANGELOG.md`.
Version 0.1.0 has this already.

## 2. Address and key for updates

> [!IMPORTANT]
> An app that was built without an address never looks for updates. Decide this before the first version.

Make the pair of keys once, on your own computer. The command prints the public key:

```sh
cargo run -p cybermind-update --example sign -- new-key secret.key
```

Keep `secret.key` and a copy of it offline. Whoever has it can install programs on the computers of all users, and without it no
installed app can be updated again.

Set the variables `CYBERMIND_UPDATE_URL` and `CYBERMIND_UPDATE_KEY` (the public key) for the repository on GitHub, under
**Settings › Secrets and variables › Actions › Variables**. Both are public. The address must stay valid for as long as old versions are in use. With GitHub
releases it is `https://github.com/CyberdyneCorp/CyberMind/releases/latest/download/latest.json`.

## 3. Tag

```sh
git tag v0.1.0 && git push origin v0.1.0
```

This publishes nothing. It starts the next step.

A test version has a name such as `0.1.0-beta.1`. Publish it on GitHub as a **pre-release**, without `latest.json` and the `.zip` files
for updates, so that `releases/latest` never leads to it.

## 4. Tests, licences and packages

`.github/workflows/packages.yml` runs all tests on the three systems, checks the licences, and builds the packages without a signature.
It stops if the tag is not the version in the source. Then download the results into an empty `dist/`:

```sh
gh run download <number of the run> --dir run && mkdir -p dist && mv run/*/* dist/
```

## 5. Sign and notarise for the Mac

This needs a membership in the Apple Developer Program. Without it, publish the `.dmg` from step 4; [Installing](install.md#mac) says what users see
then. With it, build again on a Mac, from the tag and with the two variables of step 2. This replaces the `.dmg` and the `.zip` for the Mac in `dist/`:

```sh
export CYBERMIND_UPDATE_URL=… CYBERMIND_UPDATE_KEY=… CYBERMIND_SIGN_IDENTITY="Developer ID Application: …"
python3 packaging/package.py build
xcrun notarytool submit dist/CyberMind-0.1.0-aarch64.dmg --keychain-profile <profile> --wait
xcrun stapler staple dist/CyberMind-0.1.0-aarch64.dmg
```

The build leaves the folders of your computer out of the programs, and stops if the name of your home folder is still in one.

## 6. Sign for Windows

With a certificate for code, sign `CyberMind-0.1.0-setup.exe` with `signtool`. Without one, SmartScreen warns users.

## 7. Try the packages

On each system: install, start, open a map with a double click, save, export a PDF, open "Licences…", remove. From the second version on,
also update from the version before. When a real Windows computer has been tried, change what [Installing](install.md#windows), the
README and `CHANGELOG.md` say about it.

## 8. Manifest and checksums

After signing, because signing changes the files:

```sh
python3 packaging/package.py manifest https://github.com/CyberdyneCorp/CyberMind/releases/download/v0.1.0 --notes "What is new"
python3 packaging/package.py checksums
```

They write `latest.json`, with the `.zip` files for updates, and `SHA256SUMS`.

## 9. Sign the update

```sh
cargo run -p cybermind-update --example sign -- secret.key dist/latest.json
```

## 10. Upload

Upload everything in `dist/`: the packages, the `.zip` files, `SHA256SUMS`, `latest.json` and `latest.json.sig`. With GitHub releases,
begin with a draft and publish it when all files are there: apps find the new version from that moment on.

## 11. Tell people

Put the date into `CHANGELOG.md`, and change the places that say that nothing is published: [Installing](install.md), the
README, the start page of the site, the presentation, and the pages about [web and desktop](web-and-desktop.md) and [MCP](mcp.md).

## If something is wrong afterwards

Publish a higher version. Apps refuse versions that are not newer than themselves, so an old one cannot be put back. To stop an update, remove `latest.json`.
