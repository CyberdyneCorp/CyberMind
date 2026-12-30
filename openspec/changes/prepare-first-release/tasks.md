## 1. Licences
- [x] 1.1 Collect the texts of crates, fonts and icons for a system from `Cargo.lock`; stop when one is missing or does not fit; tests
- [x] 1.2 Put them into every package, archive for updates and the web app
- [x] 1.3 "Licences…" in the app, on the desktop and in the browser, with tests
- [x] 1.4 Check for all systems in the workflows
- [x] 1.5 Licences of libraries inside crates: AccessKit's code from Chromium, FreeType, Jitter Entropy, KDE's protocols; report licence files that source code names and a crate lacks; tests

## 2. Packages
- [x] 2.1 macOS: build with an ad hoc signature; check icon, version, file types, MCP server, licences and starting from a path with spaces
- [x] 2.2 Linux: needed libraries with their versions, icon that every desktop finds, uninstaller for the `.tar.gz`
- [x] 2.3 Linux: install, start and remove on Ubuntu 22.04 and Debian 13; refuse on Debian 11
- [x] 2.4 Windows: put the C runtime into the programs, include the licences, stop the build if the runtime is missing
- [x] 2.5 PDF export with fonts that cannot be embedded, which stopped the tests and the export on Linux, with a test
- [x] 2.6 Run the workflow on all three systems with these changes
- [ ] 2.7 Install, start, update and remove on a real Windows computer
- [x] 2.8 Leave the folders of the computer that builds out of the programs, with a check and a test
- [x] 2.9 Menu entry on Linux for folders with unusual characters, with a test

## 3. Updates
- [x] 3.1 Linux: from the check to the restarted new version with the open map, with a throw-away key and a local server
- [x] 3.2 Refuse a wrong signature, an older version, a changed manifest, a broken download and a full disk, with tests where a test can make them
- [x] 3.3 macOS: replace an installed app, which keeps its signature
- [x] 3.4 End requests when the server falls silent; refuse an archive without the app or larger than expected; tests

## 4. Publishing
- [x] 4.1 `CHANGELOG.md` and checksums
- [x] 4.2 List of steps with who does them
- [x] 4.3 Pin the actions, check the tag, publish nothing
- [ ] 4.4 Owner: choose the address and key for updates, decide on signing, confirm the licence decision in D4, publish

## 5. For users
- [x] 5.1 Page about installing on each system
- [x] 5.2 README and the pages that mention installers
