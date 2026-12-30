# cybermind-server

Lets several people work on one CyberMind map: it merges and stores changes, checks who may do what, and keeps files and
comments.

It is optional: the app only uses it if it is [told to](../../site/docs/src/sharing.md#connect-the-app-to-a-server). There is no
sign-in in the app yet, so for now a token has to come from elsewhere, and comments cannot be seen in it.
Whoever runs the server can read the maps that are shared through it.

- [PROTOCOL.md](PROTOCOL.md): what an app sends and gets.
- [Design](../../openspec/changes/add-collaboration-server/design.md): why it is built like this.

## Code

| Module | What |
|---|---|
| `domain` | People, roles, invitations, comments and all limits (`limits.rs`) |
| `application` | What people can do, and in `ports.rs` what the server needs for it. `room.rs` merges the changes to one open map |
| `adapters` | HTTP and WebSocket, PostgreSQL, OpenID Connect, settings, log |

A room is a task that does one thing after the other. To add a change it locks the map in PostgreSQL, takes over what other
servers have added, merges with `cybermind-sync`, stores, and only then confirms and passes on. So several servers with one
database need nothing else to work together. If anything fails in between, the room ends and is read anew.

Changes of access take a lock of their own for each map, so none of them comes between the steps of another. All requests run
in a task that goes on when the client hangs up.

## Settings

All come from the environment. The server does not start without the first three, and says what is wrong.

| Name | Meaning | Default |
|---|---|---|
| `CYBERMIND_DATABASE_URL` | PostgreSQL (tested with 18), such as `postgres://user:password@host/database`. Tables are made and updated at the start | |
| `CYBERMIND_ISSUER` | Address of the OpenID Connect service, exactly as in its tokens. `https`, except on this computer | |
| `CYBERMIND_AUDIENCE` | How its access tokens name this server | |
| `CYBERMIND_ORGANIZATION_CLAIM` | Field of the token with the id of the organization | `org_id` |
| `CYBERMIND_WEB_ORIGINS` | Pages that may use the server, separated by commas, such as `https://maps.example.org` | none |
| `CYBERMIND_LISTEN` | Address and port | `127.0.0.1:8080` |
| `CYBERMIND_DATABASE_CONNECTIONS` | For each server, at least 5. One is always in use | `20` |
| `CYBERMIND_STORAGE_PER_PERSON_MB` | All maps that one person has shared, with their files. Comments are not counted, a map can have 16 MB of them | `2048` |
| `CYBERMIND_OPEN_MAPS_MB` | All maps that are open at the same time on one server, at least 256. Each counts 0.25 or more, and one person can open a fourth of it. See [Memory](#memory) | `256` |
| `CYBERMIND_LOG` | `error`, `warn`, `info`, `debug` or `trace` | `info` |

Tokens must be signed with RS256, PS256, ES256 or EdDSA by a key with an id (`kid`). Invitations need the claims `email` and
`email_verified`. Access through an organization, and `signed-out` at the end of a token, are only as fresh as the token:
**let tokens end after a few minutes**, or someone who has left the organization keeps access until then.

Who has access is in the server's own database. A service with a relationship model can hold it instead, through the port
`Relations`. The one for Pyloros is not written yet.

The log has one JSON object per line. It names maps, connections and invitations by id, and never holds contents, tokens,
links, mail addresses or people. `GET /health` answers 200 if the database works, and 503 if not.

## Running it

With Docker, from `packaging/server`:

```sh
cp example.env .env     # then fill it in
docker compose up --detach --build
curl http://127.0.0.1:8080/health
```

The image has no shell and runs without root. Only this computer reaches the server, over HTTP. A web server in front must add
HTTPS, pass WebSockets on, and allow bodies of 64 MiB. It must not write the header `Sec-WebSocket-Protocol` into its log:
that is where browsers put the token.

The server ends connections that send half a request or read nothing for 30 seconds, and has limits for each person who is
signed in. It does not know who sends requests without a token, so the web server in front should limit connections and
requests for each address. Give the container a memory limit that fits `CYBERMIND_OPEN_MAPS_MB`.

PostgreSQL ends what waits for a lock for 5 seconds, takes 30, or stops in the middle for 15. So a server that hangs does not
hold up the others.

To update, get the new source and run `docker compose up --detach --build` again. Open apps connect again by themselves.
Update the server before the apps.

### Memory

An open map needs much more memory than its stored form. Measured on 29 December 2026:

| Map | Stored | In memory |
|---|---|---|
| 200 topics of 20 letters | 0.05 MB | 1.2 MB |
| 2000 topics of 2000 letters | 4.3 MB | 31 MB |
| 20 000 topics of 20 letters | 5.2 MB | 103 MB |

So with the default of 256 MB, the server can need up to 6 GB if people open as many large maps as they can, and one person can
cause a fourth of that. Usual maps are small: 200 of them need a few hundred MB. Maps over the limit are not opened
(`too-many`) until others are closed.

### Backup and restore

Everything is in the database. A backup can be made while the server runs:

```sh
docker compose exec -T database pg_dump --username cybermind --format custom cybermind > cybermind.dump
```

It holds all maps, names, and the addresses of open invitations. Encrypt it, and keep it elsewhere. To restore it, also on a new
computer with the same `.env`:

```sh
docker compose up --detach --wait database
docker compose stop server
docker compose exec -T database dropdb --username cybermind --force cybermind
docker compose exec -T database createdb --username cybermind cybermind
docker compose exec -T database pg_restore --username cybermind --dbname cybermind --exit-on-error < cybermind.dump
docker compose up --detach
```

What was changed after the backup is gone from the server. The apps of people who have the map open may still have it: their
changes are taken again if they contain only their own. Otherwise the server refuses them, and the app is to offer a copy.
Access that was withdrawn after the backup is back, so look through it.

## Development

A server that lets anyone in who says a name, on this computer only. It is an example, so that it is in no program or image:

```sh
docker run --detach --name cybermind-dev --publish 127.0.0.1:5433:5432 --env POSTGRES_PASSWORD=dev postgres:18
export CYBERMIND_DATABASE_URL=postgres://postgres:dev@127.0.0.1:5433/postgres
cargo run -p cybermind-server --example dev
curl http://127.0.0.1:8787/health
```

`tests/common/names.rs` describes the tokens: `ann` is a person, and `ann.acme` a member of an organization.

### Tests

`cargo test --workspace` runs those that need no database, and names the others as ignored. To run all, give them a
PostgreSQL. They make a schema for each test and remove it again:

```sh
export CYBERMIND_TEST_DATABASE=postgres://postgres:dev@127.0.0.1:5433/postgres
cargo test -p cybermind-server -- --include-ignored
```

`.github/workflows/server.yml` does the same for every pull request.

### Load

`examples/load.rs` opens many maps on the development server, and checks at the end that every confirmed change is there:

```sh
cargo run --release -p cybermind-server --example dev                       # in one terminal
cargo run --release -p cybermind-server --example load -- --port 8787       # in another one
```

Without other options, 600 people edit 200 maps, three on each, and 50 more people edit one map, for one minute. Every map
begins with 200 topics, and everyone adds one every two seconds. That makes 325 changes per second, which the server has to
pass on 1786 times. The map with 50 people has 1700 topics at the end.

Measured on 29 December 2026, with two runs each for one server and for two servers with one database. The time is from
sending a change until the answer that it is stored, or until it arrives at someone else:

| | | Median | 95 % | 99 % | Longest |
|---|---|---|---|---|---|
| One server, 200 maps | stored | 19–25 ms | 136–1622 ms | 225–2416 ms | 4.4 s |
| | at the others | 25–29 ms | 153–1834 ms | 272–2773 ms | 5.4 s |
| One server, 50 people in one map | stored | 33–37 ms | 172–1717 ms | 290–2689 ms | 3.2 s |
| | at the others | 36–39 ms | 178–2202 ms | 293–3232 ms | 4.2 s |
| Two servers, 200 maps | stored | 7–8 ms | 13–53 ms | 24–127 ms | 0.5 s |
| | at the others | 11 ms | 17–72 ms | 28–158 ms | 0.6 s |
| Two servers, 50 people in one map | stored | 14–19 ms | 45–151 ms | 65–300 ms | 0.5 s |
| | at the others | 19–23 ms | 52–174 ms | 72–324 ms | 0.7 s |

No connection was lost, and no confirmed change. One server used about half a processor core on average and up to 620 MB
of memory for the 201 open maps.

How to read this: servers, PostgreSQL 18 (in Docker, with default settings) and all 650 people shared one laptop, an Apple
M3 Pro with 12 cores, which also did other work. So there was no network, and the differences between runs come more from
the laptop than from the number of servers. In other runs, large builds kept the same laptop overloaded, with a load average
above 100. Then answers took many seconds, and in some runs nobody got to the end, so there was nothing left to check. When
the database stood still for 3 seconds in the middle of a run, everyone got to the end.
Measure on your own hardware before you rely on these numbers.
