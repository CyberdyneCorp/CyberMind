## Decisions

### D1. A small Python script collects the licences
`packaging/licences.py` asks `cargo tree` which crates are linked for a system, and takes the texts from the crates themselves, at the versions in `Cargo.lock`. Build tools and procedural macros are left out, because they are not in the program.
*Rejected:* cargo-about. It is one more tool to install and pin on every system, it puts a standard text without the copyright line in place of a missing one, and fonts and icons would need a script anyway.

### D2. Texts that a crate forgot are in the repository
Some crates name a licence but do not contain it. `packaging/licences/texts.toml` says which text, taken from the source repository of the crate, belongs to which crates. A crate with neither stops the build.

### D3. The texts are web pages beside the program
A folder `licences` with two pages: the libraries, fonts and icons, and the Rust standard library, whose notices come with the compiler. Every system can open them, and the web app serves the same pages.
*Rejected:* a dialog in the app. The texts are about 2 MB, which every visitor of the web app would download.

### D4. Which licences fit
Licences that ask for no more than a notice, and MPL-2.0, which also asks where the source of that library is; the page links it for every crate. Of a choice such as `Apache-2.0 OR GPL-2.0`, one has to fit.

### D5. The workflow prepares, the owner publishes
The workflow builds unsigned packages and keeps them with the run. It has no signing keys and no right to write to the repository. Checksums are made last, because signing changes the files.

## Risks

- A crate may say less about its licences than its files do. The script therefore also takes texts from folders inside crates, such as those of C libraries.
