# Packages and updates

This page is for people who want to give CyberMind to others. No packages are published yet. [Publishing a version](releasing.md)
has all steps in their order.

## Build

```sh
python3 packaging/package.py build
```

It builds for the system it runs on and writes to `dist/`:

| System | Result | Needs |
|---|---|---|
| Mac, from version 11 | `.dmg` | |
| Linux | `.tar.gz` with `install.sh` for the current user, and `.deb` | `dpkg-dev` for the `.deb` |
| Windows | Installer | [Inno Setup](https://jrsoftware.org/isinfo.php) (`iscc`) |

It also makes a `.zip` for updates. The app and the [MCP server](mcp.md) are both inside. The packages run on systems that are as old
as the one they were built on, or newer.

`.github/workflows/packages.yml` does this on all three systems, when it is started by hand or for a tag that begins with `v`. It
publishes nothing: the results are attached to the run.

`python3 packaging/package.py checksums` writes `dist/SHA256SUMS`. Do this last, because signing changes the files.

## Licences

Every package contains a folder `licences` with the licence texts of all libraries, fonts and icons in the program for that system, and the
web app has the same. "Licences…" in the app opens them. `packaging/licences.py` makes them from `Cargo.lock` and stops the build when a text is
missing or a licence does not fit:

```sh
python3 packaging/licences.py check   # all systems, takes seconds; also runs for every pull request
```

- A crate without a licence text: take the text from its source repository, put it into `packaging/licences/` and name the crate in `texts.toml`.
- A licence that is not on the list `FITTING` in the script: find out what it asks for before you add it. Otherwise do without the crate.

## Signing on a Mac

`CYBERMIND_SIGN_IDENTITY` holds the name of your certificate, such as `Developer ID Application: …`. Without it the app is signed ad hoc,
and macOS warns people who download it. Notarising is a [separate step](releasing.md#5-sign-and-notarise-for-the-mac).

## Updates

An app looks for updates only if it was built with an address for them. It then checks at every start, which the user can turn off, and
installs a new version when the user agrees. It accepts only versions that are newer than itself and signed with your key.

Make a pair of keys once. This prints the public one:

```sh
cargo run -p cybermind-update --example sign -- new-key secret.key
```

> [!CAUTION]
> Keep `secret.key` out of the repository. Whoever has it can install programs on the computers of all your users.

For each version:

```sh
export CYBERMIND_UPDATE_URL=https://example.org/latest.json CYBERMIND_UPDATE_KEY=<public key>
python3 packaging/package.py build                                     # on every system
python3 packaging/package.py manifest https://example.org --notes "What is new"
cargo run -p cybermind-update --example sign -- secret.key dist/latest.json
```

Then upload the `.zip` files, `latest.json` and `latest.json.sig` to that address. It has to be HTTPS. An app that was installed from the
`.deb` is updated with a newer `.deb`.
