## ADDED Requirements

### Requirement: Share a map
The owner of a map SHALL be able to share it as editor, commenter or viewer with their organization, with single members of it, or with registered users outside it. Before the first share the app SHALL name the server that will store the map, and say that its operator can read it.

#### Scenario: Share with the organization
- **WHEN** an owner shares a map with their organization as viewer
- **THEN** every member SHALL be able to open it, and none of them SHALL be able to change it

#### Scenario: Editor tries to share
- **WHEN** an editor who is not the owner tries to give someone access
- **THEN** the server SHALL refuse

### Requirement: Invite someone outside the organization
An owner SHALL be able to invite a person by mail address. The invitation SHALL work once, SHALL expire after seven days, and SHALL be accepted only by a signed-in account with that verified address. The owner SHALL be able to withdraw it.

#### Scenario: Accept
- **WHEN** a registered user with the invited, verified address opens the link and signs in
- **THEN** they SHALL get the role of the invitation

#### Scenario: Link was passed on
- **WHEN** a user with another address opens the link
- **THEN** they SHALL get no access and SHALL NOT learn the invited address

#### Scenario: Opening a link
- **WHEN** someone opens the app with a link to a shared map or an invitation
- **THEN** the app SHALL ask before it joins, because the others then see that person's name
- **AND** the link SHALL disappear from the address bar

#### Scenario: Address without an account
- **WHEN** an owner invites an address that has no account
- **THEN** the answer SHALL be the same as for an address that has one

### Requirement: See and change access
The owner SHALL see who has access and which invitations are open, and SHALL be able to change roles and withdraw access. There SHALL always be an owner. The owner SHALL be able to hand the map over to another person with access.

#### Scenario: Hand the map over
- **WHEN** an owner chooses to make someone else the owner
- **THEN** the app SHALL ask once more, because only the new owner can undo it

#### Scenario: Withdraw access while the map is open
- **WHEN** an owner withdraws the access of someone who has the map open
- **THEN** no further change from them SHALL be accepted
- **AND** they SHALL receive no further changes after at most 30 seconds

#### Scenario: Someone leaves the organization
- **WHEN** a person whose only access came from the organization is removed from it
- **THEN** they SHALL lose access to the map in the same way

### Requirement: Stop sharing
The owner SHALL be able to stop sharing. All other access SHALL end, and the owner SHALL keep the map in its last state as a normal file.

#### Scenario: Back to a private map
- **WHEN** an owner stops sharing a map
- **THEN** others SHALL be told that it is no longer shared
- **AND** the server SHALL delete its copy once the owner's app has saved the map
