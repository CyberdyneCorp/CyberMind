## Why

CyberMind 0.1.0 has no public release. The scripts for packages and updates exist, but the packages lack the licence texts of the libraries inside them, nobody has checked them on the systems they are for, and the steps to publish are not written down.

## What Changes

- Every package and the web app contain the **licence texts** of the libraries, fonts and icons in them. "Licences…" in the app opens them. A build stops if a text is missing or a licence does not fit.
- The **packages** are checked: contents, installing, starting and removing. What is wrong is corrected.
- **Updates** are tested from the check to the new version, also when something goes wrong.
- A changelog, checksums, a list of the steps to publish, and a page for users about installing.

## Non-goals

- Publishing, signing or notarising. These need the owner.
- Packages for other systems, stores or package managers, and packages that install for all users on Windows.
- Reproducible programs, byte for byte.

## Capabilities

### New Capabilities
- `packages`: what the packages for each system contain and do
- `licence-notices`: licence texts of everything that is given to users
- `updates`: how the desktop app finds and installs new versions

### Modified Capabilities

None.

## Impact

- `packaging/`, `.github/workflows/`, `cybermind-update`, one command in `cybermind-app`, the site
- Works without an account or a server. The licence texts open without a network
