## ADDED Requirements

### Requirement: Packages for three systems
There SHALL be packages for macOS (disk image), Linux (`.tar.gz` for one user and `.deb`) and Windows (installer), each with the app and the MCP server. They SHALL show the name, icon and version of the app, and open `.cybermind` files with it.

#### Scenario: Path with spaces
- **WHEN** the app is in a folder with spaces in its name and a user opens a map with it
- **THEN** the app SHALL start and show that map

#### Scenario: Package on a system that is too old
- **WHEN** a user installs the `.deb` on a system whose libraries are older than the program needs
- **THEN** the package manager SHALL refuse it and name what is missing

#### Scenario: Windows without extra libraries
- **WHEN** a user installs the app on a Windows system without the Visual C++ runtime
- **THEN** the app SHALL start

### Requirement: Packages can be removed
Removing the app SHALL remove its programs, menu entry, icon and file type, and SHALL NOT remove maps, settings or the stored session of the user.

#### Scenario: Removing on Linux
- **WHEN** a user runs the uninstaller that came with the `.tar.gz`, or removes the `.deb`
- **THEN** nothing of the app SHALL be left in the places it was installed to
- **AND** the data folder of the user SHALL be as it was

### Requirement: Publishing is a decision of the owner
Automatic runs SHALL NOT sign, upload to a public place or publish packages. A list SHALL name every step to publish and say whether it needs the owner. The page for users SHALL say whether packages are published and what the systems say about unsigned ones.

#### Scenario: Tag for a version
- **WHEN** a tag for a version is pushed
- **THEN** packages SHALL be built and kept with the run, and nothing SHALL be published
- **AND** the run SHALL fail if the tag is not the version in the source

### Requirement: Nothing personal in the packages
Packages SHALL NOT contain the name of the home folder of the person who built them.

#### Scenario: Building on one's own computer
- **WHEN** somebody builds packages on their own computer
- **THEN** the programs SHALL name source files without the folders of that computer
- **AND** the build SHALL stop if the home folder is still in a program
