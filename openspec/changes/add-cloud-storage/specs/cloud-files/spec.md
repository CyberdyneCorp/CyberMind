## ADDED Requirements

### Requirement: Maps in Rustdrive
A signed-in user SHALL be able to browse their folders in Rustdrive, open maps they may read, and save maps where they may write. Files SHALL be ordinary CyberMind files, so a download opens in the app without an account.

#### Scenario: Map with read access only
- **WHEN** a user changes a map that they may only read
- **THEN** the app SHALL offer to save it as a copy
- **AND** the original SHALL stay as it was

#### Scenario: No access
- **WHEN** a user opens an address of a file that they may not read
- **THEN** the app SHALL say that the file does not exist or is not shared with them, without telling which

### Requirement: State of the cloud copy
The app SHALL show whether the open map is saved in the cloud, being saved, waiting for a connection, or in conflict.

#### Scenario: Work without a connection
- **WHEN** the connection is lost while a cloud map is open
- **THEN** editing SHALL go on and changes SHALL be kept on the computer, also after a restart
- **AND** they SHALL be saved to the cloud when the connection is back

### Requirement: No silent overwriting
The app SHALL NOT replace a newer cloud version that the user has not seen. It SHALL offer to open the newer version, save the user's own as a copy, or replace the newer one on purpose.

#### Scenario: Changed on another computer
- **WHEN** a user saves a map that was saved from another computer after they opened it
- **THEN** the app SHALL ask what to do, and neither version SHALL be lost

### Requirement: Version history
The user SHALL be able to list earlier versions of a cloud map with time and author, look at one, and restore it. Restoring SHALL make a new version.

#### Scenario: Restore
- **WHEN** a user restores the version from yesterday
- **THEN** it SHALL become the current version
- **AND** the version from before SHALL still be listed

### Requirement: Storage is full
The app SHALL keep the map on the computer and say why when the cloud refuses a map because of its size or a storage limit.

#### Scenario: Limit reached
- **WHEN** saving fails because the organization's storage is full
- **THEN** the message SHALL say so and offer to save to a local file
