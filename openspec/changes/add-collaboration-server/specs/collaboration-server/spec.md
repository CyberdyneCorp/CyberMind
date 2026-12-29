## ADDED Requirements

### Requirement: The server is optional
The app SHALL contact the server only for maps that were shared through it. Without a server all other features SHALL work.

#### Scenario: Server is down
- **WHEN** the server cannot be reached
- **THEN** local files, cloud files and a copy of the shared maps that are open SHALL stay usable

### Requirement: Every request is checked
The server SHALL accept only valid tokens that were issued for it, and take the user and organization only from the token. It SHALL check access to the map for each request, and for each change received over an open connection. It SHALL refuse when it cannot get an answer.

#### Scenario: Token for another service
- **WHEN** a client presents a valid token that was issued for another service
- **THEN** the server SHALL refuse it

#### Scenario: Identity service cannot answer
- **WHEN** access cannot be checked
- **THEN** the server SHALL answer that it is unavailable, and SHALL NOT show or change the map

#### Scenario: Map of someone else
- **WHEN** a user asks for a map that they may not read
- **THEN** the answer SHALL be the same as for a map that does not exist

### Requirement: Invalid changes are refused
The server SHALL refuse a change that would make the map unreadable or exceed the size limits, and SHALL NOT pass it on to others.

#### Scenario: Broken update
- **WHEN** a client sends data that is not a valid change
- **THEN** the others SHALL see nothing of it
- **AND** the stored map SHALL stay as it was

### Requirement: Changes survive a restart
A change that the server confirmed SHALL still be there after a restart. Compacting the stored changes SHALL NOT change the map.

#### Scenario: Restart while people edit
- **WHEN** the server restarts during editing
- **THEN** clients SHALL connect again by themselves and no confirmed change SHALL be lost

### Requirement: Logs without content
Logs and error reports SHALL NOT contain map content, tokens, invitation links or mail addresses.

#### Scenario: Refused invitation
- **WHEN** an invitation is refused
- **THEN** the log SHALL name the reason and an id, but neither the link nor the address

### Requirement: Deletion
An owner SHALL be able to delete a shared map from the server, with its history, files and access rights.

#### Scenario: Delete
- **WHEN** an owner deletes a shared map
- **THEN** open connections SHALL end and nobody SHALL be able to open it again
