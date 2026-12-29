## ADDED Requirements

### Requirement: Embed links
The owner of a shared map SHALL be able to create links that show one sheet or the whole map, read-only, without an account. Before creating one, the app SHALL say that anyone with the link can see it. The owner SHALL be able to set an end date, see all links, and withdraw each.

#### Scenario: Withdrawn link
- **WHEN** an owner withdraws a link
- **THEN** the page SHALL show no map content from then on
- **AND** pages that are open SHALL stop showing it within 30 seconds

#### Scenario: Editor tries to create a link
- **WHEN** an editor who is not the owner tries to create an embed link
- **THEN** the server SHALL refuse

### Requirement: Only what was chosen is shown
The page SHALL contain only the chosen sheets. Notes, attached files, names of people with access and other sheets SHALL NOT be in the page or its data unless the owner included notes or files.

#### Scenario: Look at the page's data
- **WHEN** someone reads the source and the requests of a page for one sheet without notes
- **THEN** they SHALL find neither notes nor the titles of other sheets

### Requirement: Up to date
An open page SHALL show changes to the map without being reloaded, at most ten seconds after they were made.

#### Scenario: Map changes while a document is read
- **WHEN** someone edits a map that is embedded in an open document
- **THEN** the reader SHALL see the change, and keep their zoom and position

### Requirement: Shown inside other sites
The page SHALL work in a sandboxed iframe without cookies, as CyberArche's embed block uses it. The owner SHALL be able to limit the sites that may show it.

#### Scenario: CyberArche embed block
- **WHEN** a user pastes an embed link into CyberArche's embed block
- **THEN** the sheet SHALL be shown, fitted to the frame

#### Scenario: Site that is not allowed
- **WHEN** a link is limited to one site and another site embeds it
- **THEN** the browser SHALL refuse to show the page there

### Requirement: Safe for readers
Content of a map SHALL NOT be able to run scripts or change the page around it.

#### Scenario: Title with markup
- **WHEN** a title contains `<script>` or a link begins with `javascript:`
- **THEN** the page SHALL show plain text, and the link SHALL do nothing
