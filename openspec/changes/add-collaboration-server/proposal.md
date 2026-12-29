## Why

People want to work on the same map at the same time, with colleagues in their organization and with registered users outside it. Files in Rustdrive cannot do that: a file is replaced as a whole, and it can be shared only inside one organization.

## What Changes

- A new, optional **CyberMind server** in Rust that relays edits between the people who have a map open.
- **Sharing** of a map with an organization, with single members, or by invitation with any registered user, as editor or viewer.
- **Co-editing**: changes appear at once, with the names and selections of the others. Work without a connection is merged later.
- **Comments** on topics, shapes and connectors, with replies, mentions and resolving.
- Diagrams and mind maps can both be co-edited.
- All of it is reached through "Connect to Cyberdyne". The app never mentions a server or its settings.

## Non-goals

- Guests without an account who edit. Viewing without an account belongs to `add-embeds`.
- Chat, voice and video.
- Mail or push messages about comments. The app shows what is new when a map is opened.
- Moving assistant requests or API keys to the server. The assistant stays in the app with the user's own key.
- Encryption that keeps map content from the operator of the server.
- Payment and plans.

## Capabilities

### New Capabilities
- `collaboration-server`: the service, its checks, limits and operation
- `map-sharing`: who may see and edit a shared map
- `co-editing`: working on one map together
- `comments`: discussing a map where it is drawn

### Modified Capabilities

None. `local-first` stays as it is: a map goes to the server only after its owner shares it.

## Impact

- New crate `cybermind-server` (axum, PostgreSQL) with container image; new crate `cybermind-sync`, used by the app and the server
- Needs `add-cloud-storage` for accounts, and `add-flowchart-sheets` for the final model
- Pyloros: a confidential client with its own relationship model
- Everything that works today keeps working without the server
