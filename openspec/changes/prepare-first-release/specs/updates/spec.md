## ADDED Requirements

### Requirement: Only newer versions signed by the maker
An app built with an update address and key SHALL look there for new versions, and install one only after the user agrees. It SHALL accept only a version that is newer than itself, listed in a manifest signed for its key, with the hash that the manifest names. Addresses SHALL use HTTPS. An app built without an address SHALL never look.

#### Scenario: Newer version
- **WHEN** the manifest names a newer version and the user chooses to install it
- **THEN** the app SHALL replace its files, start again as the new version and show the map that was open

#### Scenario: Wrong signature
- **WHEN** the manifest is signed with another key or was changed after signing
- **THEN** the app SHALL refuse it and download nothing

#### Scenario: Older version
- **WHEN** a signed manifest names the same or an older version
- **THEN** the app SHALL not offer it

### Requirement: A failed update leaves the app usable
When an update cannot be completed, the installed version SHALL stay as it was, and the app SHALL say why.

#### Scenario: Broken download
- **WHEN** the download ends early or is not the file that the manifest describes
- **THEN** the app SHALL refuse it and change no installed file

#### Scenario: Server stops answering
- **WHEN** the server sends nothing for 30 seconds during a check or a download
- **THEN** the app SHALL end the request, say why if the user asked for it, and be ready to try again

#### Scenario: Signed archive of the wrong form
- **WHEN** a signed archive does not contain the program where the installed app has it, or is larger than 2 GB when unpacked
- **THEN** the app SHALL refuse it and change no installed file

#### Scenario: Disk is full
- **WHEN** there is no room for the new version
- **THEN** the old version SHALL stay in place and start, and nothing half unpacked SHALL be left

#### Scenario: App from a system package
- **WHEN** the user may not change the folder in which the app is installed
- **THEN** the app SHALL say so before it downloads the new version
