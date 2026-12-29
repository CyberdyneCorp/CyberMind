# local-first Specification

## Purpose
CyberMind is usable in full, at no charge, by someone who has no account and runs no server.

## Requirements

### Requirement: No account needed
The app SHALL create, open, edit, save, import and export maps and diagrams without an account, a server or a payment. It SHALL NOT ask the user to sign in unless they choose a feature that needs an account. It SHALL NOT show or ask for settings of a server.

#### Scenario: First start without a network
- **WHEN** a user starts the desktop app for the first time without a network connection
- **THEN** the app SHALL open an editable map
- **AND** saving to a local file and every local export SHALL work

### Requirement: Nothing is sent without a reason the user can see
The app SHALL send map content to another computer only as the direct result of a feature that the user turned on or used. The only request the desktop app MAY make on its own is the check for updates, which carries no user or map data and can be turned off.

#### Scenario: Editing without cloud features
- **WHEN** a user edits a map, and has not signed in, asked the assistant or shared the map
- **THEN** no content of the map SHALL leave the computer

### Requirement: Local files stay readable
Maps saved by an earlier version SHALL open in every later version. A file from a newer version SHALL be refused with a message that says so, and SHALL NOT be changed.

#### Scenario: File from a newer version
- **WHEN** a user opens a file whose format version is higher than the app knows
- **THEN** the app SHALL explain that a newer version is needed
- **AND** the open map and the file SHALL stay as they were
