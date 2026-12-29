## ADDED Requirements

### Requirement: Connect to Cyberdyne
The app SHALL offer one optional action, "Connect to Cyberdyne", which signs the user in. Cloud files, sharing, co-editing and comments SHALL be reached only through it. The app SHALL NOT ask for it, except when the user picks one of these features. Connecting or disconnecting SHALL NOT change or remove local maps.

#### Scenario: Never connected
- **WHEN** a user never connects
- **THEN** every feature that works on local files SHALL be available
- **AND** the app SHALL NOT remind them to connect

#### Scenario: Disconnect
- **WHEN** a connected user disconnects
- **THEN** local files and the open map SHALL stay
- **AND** the app SHALL hold no usable token afterwards

### Requirement: Sign-in happens at the identity service
The app SHALL sign users in through the identity service in a browser, using the authorization code flow with PKCE. It SHALL NOT ask for the password itself. It SHALL refuse an answer that does not belong to the sign-in it started.

#### Scenario: Forged answer
- **WHEN** the app receives a sign-in answer whose state does not match
- **THEN** it SHALL reject the answer and stay signed out

#### Scenario: Web app keeps the open map
- **WHEN** a user of the web app with an unsaved map signs in
- **THEN** the map SHALL be open again after the return

### Requirement: Tokens are protected
On the desktop the app SHALL keep long-lived tokens only in the system keychain. In a browser it SHALL keep tokens only in memory. Tokens SHALL NOT appear in maps, sessions, logs, addresses or messages, and SHALL be sent only to the services of the chosen cloud.

#### Scenario: Keychain is not available
- **WHEN** the system keychain cannot be used
- **THEN** the user SHALL stay signed in until the app closes
- **AND** the app SHALL say that it could not store the sign-in

### Requirement: Expired sessions
The app SHALL renew its access without asking while that is allowed. When it no longer is, the app SHALL ask to sign in again and keep all unsent changes.

#### Scenario: Session was ended elsewhere
- **WHEN** a session was revoked and the user saves to the cloud
- **THEN** the app SHALL ask to sign in again
- **AND** the change SHALL be saved after signing in

### Requirement: No server settings
The app SHALL NOT show or ask for addresses or other settings of servers. An organization with its own installation SHALL be able to set them when it builds or installs the app. Addresses other than HTTPS SHALL be refused, except on the same computer.

#### Scenario: Build without a cloud
- **WHEN** a build names no cloud
- **THEN** "Connect to Cyberdyne" SHALL NOT be shown
- **AND** no request to an identity or storage service SHALL be made
