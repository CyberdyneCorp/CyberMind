## Decisions

### D1. A small Python script collects the licences
`packaging/licences.py` asks `cargo tree` which crates are linked for a system, and takes the texts from the crates themselves, at the versions in `Cargo.lock`. Build tools and procedural macros are left out, because they are not in the program.
*Rejected:* cargo-about. It is one more tool to install and pin on every system, it puts a standard text without the copyright line in place of a missing one, and fonts and icons would need a script anyway.

### D2. Texts that a crate forgot are in the repository
Some crates name a licence but do not contain it. `packaging/licences/texts.toml` says which text, taken from the source repository of the crate, belongs to which crates. A crate with neither stops the build. So does a crate whose source code names a licence file, such as `LICENSE.chromium`, that is in neither place.

### D3. The texts are web pages beside the program
A folder `licences` with two pages: the libraries, fonts and icons, and the Rust standard library, whose notices come with the compiler. Every system can open them, and the web app serves the same pages.
*Rejected:* a dialog in the app. The texts are about 2 MB, which every visitor of the web app would download.

### D4. Which licences fit
Licences that ask for no more than a notice, and MPL-2.0, which also asks where the source of that library is; the page links it for every crate. Of a choice such as `Apache-2.0 OR GPL-2.0`, one has to fit.

Some crates contain more than their `Cargo.toml` says, such as a C library. `texts.toml` corrects their licence, the page shows the corrected one, and all of it has to fit.

The LGPL is not on the list, because most libraries under it would ask for more than a notice when they are linked into the program. It is accepted for one crate only, `wayland-protocols-plasma` on Linux. The crate itself is MIT, but it is generated from descriptions of KDE's protocols, and the one that GPUI uses for blurred windows is under LGPL-2.1-or-later. What gets into the program from it are the names and numbers of an interface. The text of the LGPL is in the packages, and the whole source of CyberMind is public under the MIT License, so that anybody can change that part and build the app again. This is a reading by developers and not by a lawyer; the owner confirms it before publishing (task 4.4).
*Rejected:* leaving the crate out. GPUI needs it on Linux.

### D5. The workflow prepares, the owner publishes
The workflow builds unsigned packages and keeps them with the run. It has no signing keys and no right to write to the repository. Checksums are made last, because signing changes the files.

### D6. No folders of the computer that built it
The compiler writes the paths of source files into programs, for messages about crashes. The Mac version is signed on the computer of the owner, whose name would become public. `package.py` replaces the paths and stops if the home folder is still in a program. It does not stop for the accounts of GitHub's runners and `root`, which are nobody's names: Microsoft's C compiler offers no such replacement, and some names in the program contain `/root/`.
*Rejected:* signing the programs from the workflow run. It works too, but would leave the same trap for everyone who builds packages on their own computer.

### D7. A server that falls silent
A request for an update ends after 30 seconds without any data. There is no limit for the whole download, because slow connections need long.

## Risks

- A crate may say less about its licences than its files do. The script therefore also takes texts from folders inside crates, such as those of C libraries.
