# Protocol of the CyberMind server

Version 1. This is what an app sends and gets. `cybermind-live` is the client of CyberMind; it does not use comments yet.

Merging is the job of `cybermind-sync`, which both sides use: the app keeps a `Shared`, sends the bytes that its
functions return, and gives it the bytes that arrive.

## Basics

- Requests go to `/v1/…` over HTTPS. A change that old apps do not understand gets another number.
- Every request has `Authorization: Bearer TOKEN`, with an access token of the identity service for this server. The
  server takes the person and their organization only from there. It uses the claims `sub`, `exp`, `name` (or
  `preferred_username`), `email` with `email_verified`, and the organization (`org_id`, unless it is configured
  differently).
- Bodies are JSON (`Content-Type: application/json`, at most 128 KiB) or, where it says so, plain bytes.
- `MAP`, `THREAD`, `COMMENT` and `INVITATION` are UUIDs that the server gives. `USER` and `ORGANIZATION` are ids of the
  identity service, percent-encoded in addresses.
- Times are milliseconds since 1970, in UTC.
- Answers without contents have the status 204.
- Apps ignore fields and types of messages that they do not know.

### Refusals

The body is `{"error": CODE}`.

| Code | Status | Meaning, and what to do |
|---|---|---|
| `signed-out` | 401 | No valid token. Get a new one |
| `not-allowed` | 403 | The role does not allow it |
| `address-not-verified` | 403 | Only for invitations: the account has no verified address |
| `unknown` | 404 | There is no such thing, **or the person has no access to the map** |
| `invitation-unusable` | 404 | Used, too old, withdrawn, for another address, or it never existed |
| `missing` | 409 | A change builds on others that the server lacks, see [below](#changes). Also has `version` |
| `too-large` | 413 | Over a limit, or the owner has shared as much as one person may |
| `unknown-person` | 422 | No such person, or one who has nothing to do with the map |
| `invalid` | 400 | The request or the change is damaged |
| `too-many` | 429 | Too many requests, connections, uploads, downloads, maps, open maps, invitations or comments. Wait before the next attempt |
| `unavailable` | 503 | The server gets no answer from its database or about access. Nothing was done, except perhaps for a request whose answer was lost. Try again later |

The server finishes a request even if the app hangs up. When an answer was lost, look what is there before repeating it: an
invitation, for example, may have been accepted.

If an upload is too large, the server hangs up while the app may still be sending. Check the size before.

### Roles

`viewer` < `commenter` < `editor` < `owner`. Everyone may do what those before them may. Someone who has a role
themselves and one through their organization has the higher one.

## Maps

| Request | Who | What |
|---|---|---|
| `POST /v1/maps` | anyone | Shares a map. The body is `Shared::state()` of a new `Shared::new(…)`, at most 64 MiB. Answers 201 `{"map": MAP}` |
| `GET /v1/maps/MAP/live` | viewer | Opens the map, see [Connection](#connection) |
| `POST /v1/maps/MAP/changes` | editor | A change that is too large for a message. The body is the update |
| `PUT /v1/maps/MAP/files/SHA256` | editor | A picture or attached file, at most 32 MiB. The digest is written as `cybermind_sync::Digest` does |
| `GET /v1/maps/MAP/files/SHA256` | viewer | The file. Check it against the digest |
| `POST /v1/maps/MAP/stop` | owner | Ends all other access and withdraws the invitations |
| `DELETE /v1/maps/MAP` | owner | Deletes the map with its history, files, comments and access. Can be repeated after `unavailable` |

- **To share:** `POST /v1/maps`, then the files, then give access. So nobody sees a map without its pictures.
- **To add a picture later:** upload it before sending the change that uses it. An app that finds files missing
  (`Shared::missing_files`) asks for them, and again after a while if the answer is `unknown`.
- **To stop sharing:** offer to save the comments, `POST …/stop`, wait for the last changes over the open connection, save
  the map as a file, then `DELETE`.

All files of a map together can have 512 MiB. All maps that one person has shared, with their files, can have 2 GiB, unless
whoever runs the server has chosen another limit. If that is reached, nobody can add to these maps: changes and files are
`too-large`. Files stay until the map is deleted, like deleted topics.

## Access

| Request | Who | What |
|---|---|---|
| `GET /v1/maps/MAP/access` | owner | `{"people": [{"user", "name", "role"}], "organizations": [{"organization", "role"}], "invitations": [INVITATION]}` |
| `PUT /v1/maps/MAP/access/people/USER` | owner | `{"role"}`. Changes the role of someone with access, or gives it to a member of the owner's organization |
| `DELETE /v1/maps/MAP/access/people/USER` | owner | Withdraws it |
| `PUT /v1/maps/MAP/access/organizations/ORGANIZATION` | owner | `{"role"}`. New access only for the owner's own organization |
| `DELETE /v1/maps/MAP/access/organizations/ORGANIZATION` | owner | Withdraws it |
| `PUT /v1/maps/MAP/owner` | owner | `{"user"}`. Hands the map over to someone with access. The owner before becomes an editor |
| `GET /v1/maps/MAP/people` | commenter | `[{"user", "name"}]`, the people that can be mentioned |
| `POST /v1/maps/MAP/invitations` | owner | `{"address", "role"}`. Answers 201 `{"invitation": INVITATION, "secret"}` |
| `DELETE /v1/maps/MAP/invitations/INVITATION` | owner | Withdraws it |
| `POST /v1/invitations/accept` | anyone | `{"secret"}`. Answers `{"map", "role"}` |

- An invitation is `{"id", "address", "role", "expires"}`. Nobody can be made `owner` in this way, nor with `PUT …/access`.
- The app makes the link. It puts the secret behind the `#`, which browsers do not send, so it is in no log of a web
  server. The server never shows the secret again.
- `name` is null for people who never opened a map.
- Withdrawing the role of a person changes nothing if their organization has access too.
- With relationships in the server's own database, it knows only those members of an organization who have opened or shared
  a map before. For others, `PUT …/people/USER` answers `unknown-person`; invite them instead.

## Comments

| Request | Who | What |
|---|---|---|
| `GET /v1/maps/MAP/threads` | viewer | `{"threads": [THREAD], "seen": TIME or null}` |
| `PUT /v1/maps/MAP/threads/seen` | viewer | `{"until": TIME}`. Comments up to this time are not new to the person any more |
| `POST /v1/maps/MAP/threads` | commenter | `{"part", "text", "mentions": [USER]}`. Answers 201 with the thread |
| `POST /v1/maps/MAP/threads/THREAD/comments` | commenter | `{"text", "mentions"}`. Answers 201 with the comment |
| `PUT /v1/maps/MAP/threads/THREAD/resolved` | commenter | `{"resolved": true or false}` |
| `PATCH /v1/maps/MAP/comments/COMMENT` | author | `{"text", "mentions"}`, both replace what was there |
| `DELETE /v1/maps/MAP/comments/COMMENT` | author, owner | The thread goes with its last comment |

```json
{
  "id": "…", "part": "topic/1/7",
  "resolved": { "by": { "user": "…", "name": "Ann" }, "at": 1790000000000 },
  "comments": [{
    "id": "…", "author": { "user": "…", "name": "Ben" }, "text": "Is this right?",
    "mentions": [{ "user": "…", "name": "Ann" }], "created": 1790000000000, "changed": null
  }]
}
```

- `part` is `topic/SHEET/ID` for topics and shapes, with the ids of the document, or `line/SHEET/KEY` for connectors, with
  their key in `cybermind-sync` (`Shared::lines`). The server does not look whether the part is there:
  a thread on something that was deleted is shown again when that is undone.
- `mentions` may be left out. All must be among `GET …/people`.
- A comment has at most 16 KiB and 50 mentions. A map has at most 20 000 comments, and 16 MiB in all of them, where a
  mention counts 500 bytes.
- What is new: comments after `seen` by others, and of these the ones that mention the person.

## Connection

`GET /v1/maps/MAP/live` becomes a WebSocket. The client names two subprotocols: `cybermind.v1`, and `bearer.` followed by
the token. The address holds no secret. The server chooses `cybermind.v1`.

```mermaid
sequenceDiagram
  participant A as App
  participant S as Server
  A->>S: hello, with the version of its copy
  S->>A: welcome, with the version of the server
  S->>A: update (what the app lacks)
  A->>S: change 1 (what the server lacks)
  S->>A: confirmed 1
  S->>A: updates of others, people, threads
```

Text messages are JSON with a `type`. Binary messages are updates of `cybermind-sync`.

Every attempt to connect gets a WebSocket, because pages cannot see why one was refused. The reason follows as `closed`.

### From the app

| Message | What |
|---|---|
| `{"type": "hello", "version": VERSION}` | The first message, within 20 seconds. `VERSION` is `Shared::version()` in Base64, or null for someone who has nothing |
| binary: 4 bytes `NUMBER`, then the update | A change, at most 1 MiB with the number. The number is big-endian and the app chooses it, best by counting |
| `{"type": "select", "parts": ["topic/1/7"]}` | What the person has selected, at most 50 names. An empty list for nothing |
| `{"type": "token", "token": TOKEN}` | A new token of the same person, before the old one ends |

More than 30 messages per second, after the first 60, are read more slowly. So are the changes of someone who makes the
server work for more than half of the time, for example with many changes to very large maps. Nothing is lost. Apps should put what
someone types within a moment into one change.

### From the server

| Message | What |
|---|---|
| `{"type": "welcome", "connection", "role", "people": [PERSON], "version": VERSION, "format": 5}` | The first message. After it comes one binary message with all that the app lacks |
| binary | An update, for `Shared::receive`. It can have up to 64 MiB, so raise the limits of the WebSocket library if it has lower ones |
| `{"type": "confirmed", "number"}` | The change is stored, and survives whatever happens to the server |
| `{"type": "missing", "number", "version"}` | See [Changes](#changes) |
| `{"type": "refused", "number", "reason"}` | The same |
| `{"type": "people", "here": [PERSON], "gone": [CONNECTION]}` | People who are new or have selected something else, and connections that are over |
| `{"type": "thread", "thread": THREAD, "gone": [COMMENT]}` | A thread is new or different. Its `comments` has **only** the comment that is new or changed, if there is one. `gone` names deleted ones. Add, replace and remove them by their ids |
| `{"type": "thread-deleted", "id": THREAD}` | |
| `{"type": "alive"}` | Every 8 seconds. An app that has heard nothing for 25 seconds should connect again |
| `{"type": "closed", "reason"}` | The last message. The WebSocket then closes with code 4000 and the same reason |

A person is `{"connection", "user", "name", "selection"}`. Someone with two windows is there twice. The app chooses the
colours, for example from `user`. Someone who loses the connection disappears after at most 30 seconds.

`format` is the version of the document format (`cybermind_core::FORMAT_VERSION`) that the server can read. An app with a
higher one must not change the map, because the server would refuse what it does not know. So the server is updated before
the apps.

### Changes

1. Every update that `change`, `undo` and `redo` of `Shared` return is sent, in this order. The app does not wait for the
   confirmation, but remembers which changes are not confirmed, and shows them as not saved.
2. `confirmed`: done. The others get it now.
3. `missing`: something before it did not arrive. Send `Shared::changes_since(version)` as a new change, which includes this
   one.
4. `refused` with the reason `invalid`, `too-large` or `not-allowed`: the server will never take it. The app's copy differs from
   everyone else's now, and later changes build on it. Keep the copy for the person, and open the map anew without a version.

Sending something twice does no harm.

A client id of `Shared` belongs to the person who first used it in this map. A change with new parts by the client id of
someone else is `invalid`.

### Reconnecting

After `welcome` and the update that follows, the app sends `Shared::changes_since(version)` with the version from `welcome`,
unless it has nothing unconfirmed. If that is more than fits into a message, it uses `POST …/changes`, whose refusals mean
the same as above. Then it fetches the threads, because it may have missed some.

This works after a lost connection, after a restart of the app from a stored `Shared::state()`, and after offline work.

| Reason | What to do |
|---|---|
| none, `reconnect`, `unavailable`, `too-many` | Connect again after a wait: about one second, doubled each time up to a minute, with a random part, so that not all come at once |
| `access-changed` | Connect again at once. The role in `welcome` is another one |
| `signed-out` | Get a new token, then connect again |
| `no-access`, `unknown` | The person has no access any more. Offer to keep unconfirmed changes as a copy |
| `stopped`, `deleted` | The same, and say that the map is no longer shared |
| `not-allowed` | The new token was that of someone else |
| `invalid` | The app has sent something wrong. Do not repeat it |

`closed` can also come before `welcome`, and before changes that were on the way to a slow app. If too much waits for an app
that reads too slowly, the connection ends with `reconnect`.

An app that takes nothing of what the server sends for 30 seconds loses the connection. This also holds for downloads, of
which one person can have 4 at the same time. The threads count as one, and so does opening a map with more than 1 MiB.
