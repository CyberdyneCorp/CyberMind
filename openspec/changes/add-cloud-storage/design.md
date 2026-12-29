## Context

Rustdrive accepts access tokens from Pyloros as bearer tokens and keeps a version for every upload. A tenant is an organization, and its files can be shared only inside it. Maps are JSON files with pictures inside, up to some tens of megabytes.

## Goals / Non-Goals

**Goals:** cloud files for one person or a team, without a server of our own.

**Non-Goals:** live co-editing, and sharing with people outside the organization. Both need `add-collaboration-server`.

## Decisions

### D1. The app calls Rustdrive directly
Rustdrive already does access control, versions, encryption and quotas.
*Rejected:* a CyberMind server in front. It would add cost and a place that sees every map, and would do nothing that Rustdrive does not.

### D2. Authorization code with PKCE, as a public client
The app holds no client secret. The desktop app opens the system browser and receives the answer on a loopback address. If that is not possible, it uses the device code flow. The web app redirects, after storing the open map.
*Rejected:* a password form in the app. It would break passkeys and second factors, and teach people to type their password into apps.

### D3. Where tokens are kept
Desktop: refresh token in the system keychain, access token in memory. Web: both in memory for the life of the page, so a reload signs in again through the identity service, usually without a question.
*Rejected:* browser storage, which every script on the page can read.

### D4. Conflicts
The app remembers the version that it opened. Before saving it asks for the current one. If it differs, nothing is overwritten and the user chooses.
A small gap stays between the question and the upload, because Rustdrive's upload of a new version does not take `If-Match` today. Nothing is lost in that case, since Rustdrive keeps both versions, but the user would not be told. **We ask Rustdrive to accept `If-Match` on uploads that name a `fileId`**, and use it once it is there.

### D5. One button, no server settings
"Connect to Cyberdyne" is the only entry. Addresses and the client id are fixed when the app is built. Someone who never uses it sees no other cloud feature and no setting about servers.
Organizations that run their own installation build the app with their addresses, or set them in the environment (desktop) or in the page's configuration (web). The app has no form for it. A build without addresses does not show the button.
*Rejected:* a field for the server address in the app. It confuses everyone for the sake of a few, and an attacker could talk people into entering a false one.

## Risks / Trade-offs

- Tokens must carry the audience that Rustdrive expects, and later one for our server → verify with a deployed Pyloros in task 1.1, before anything is built on it.
- Accounts without an organization have no space in Rustdrive → shown as a clear message; see Open Questions.
- Closing the app while offline → unsent changes are kept on the computer and sent at the next start.

## Open Questions

- Do people without an organization get cloud storage? Rustdrive answers `403 missing_org` for them. Options: a personal organization at sign-up, or cloud files for organizations only.
