## ADDED Requirements

### Requirement: Licence texts come with the app
Every package, every archive for updates and the web app SHALL contain the licence texts of all third-party libraries linked into the program for that system, of the Rust standard library, and of the bundled fonts and icons. For each library the texts SHALL name its version, its licence and where its source is.

#### Scenario: Reading the licences without a network
- **WHEN** a user of an installed app chooses "Licences…" without a network connection
- **THEN** the licence texts SHALL open

#### Scenario: Licences in the browser
- **WHEN** a user of the web app chooses "Licences…"
- **THEN** the licence texts SHALL open beside the app, which keeps running

#### Scenario: A program without its package
- **WHEN** a user chooses "Licences…" in a program that was built from the source and not packaged
- **THEN** the app SHALL say that the texts are part of the packages

### Requirement: Builds stop without a fitting licence
A build of a package or of the web app SHALL stop when a linked library has no licence text, or no licence that fits. Changes to the libraries SHALL be checked for all systems before they are published.

#### Scenario: Missing text
- **WHEN** a library is added that contains no licence text, and none was recorded for it
- **THEN** the build SHALL stop and name the library

#### Scenario: Licence that does not fit
- **WHEN** a library is added whose only licence is one that is not on the list of fitting ones
- **THEN** the check SHALL fail and name the library and its licence
