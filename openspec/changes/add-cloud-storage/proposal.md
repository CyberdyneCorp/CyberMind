## Why

Maps live in local files, so using them on a second computer or in the browser means carrying files around. Organizations that run Rustdrive and Pyloros want to keep maps there, with versions and access control.

## What Changes

- Optional **sign-in** with a Pyloros account, on the desktop and on the web.
- Open, save, rename and browse maps in **Rustdrive**, with its version history.
- Work goes on without a connection and is saved to the cloud later. Two people who saved different versions never lose either.
- The app talks to Rustdrive directly. **This needs no CyberMind server.**

## Non-goals

- Editing the same map at the same time (`add-collaboration-server`).
- Payment, plans or limits in CyberMind. Storage limits are those of Rustdrive.
- Other cloud drives.
- Moving local files to the cloud automatically.

## Capabilities

### New Capabilities
- `accounts`: optional sign-in, session and sign-out
- `cloud-files`: maps in Rustdrive

### Modified Capabilities

None. `local-first` stays as it is and limits this change.

## Impact

- New crate `cybermind-cloud` for sign-in and the Rustdrive client; dialogs in `cybermind-app`
- Pyloros: a public client for CyberMind with its redirect addresses and browser origin
- Rustdrive: the web app's address in `api.cors_allowed_origins`, and one requested addition (design D4)
- Without an account the app is unchanged
