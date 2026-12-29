# cybermind-server

Lets several people work on one CyberMind map: it merges and stores changes, checks who may do what, and keeps files and
comments.

**The app does not use it yet.** Nobody needs it for anything that CyberMind can do today, and it will stay optional.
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
| `CYBERMIND_DATABASE_CONNECTIONS` | For each server. One is always in use | `20` |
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

To update, get the new source and run `docker compose up --detach --build` again. Open apps connect again by themselves.
Update the server before the apps.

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
| One server, 200 maps | stored | 6–11 ms | 145–390 ms | 297–793 ms | 1.3 s |
| | at the others | 8–13 ms | 161–460 ms | 373–919 ms | 1.3 s |
| One server, 50 people in one map | stored | 11–18 ms | 165–512 ms | 349–1229 ms | 1.7 s |
| | at the others | 12–19 ms | 167–570 ms | 361–1486 ms | 2.3 s |
| Two servers, 200 maps | stored | 7–8 ms | 20–45 ms | 53–106 ms | 0.3 s |
| | at the others | 10–11 ms | 25–63 ms | 52–134 ms | 0.3 s |
| Two servers, 50 people in one map | stored | 14–16 ms | 57–88 ms | 99–168 ms | 0.3 s |
| | at the others | 20 ms | 60–105 ms | 107–198 ms | 0.5 s |

No connection was lost, and no confirmed change. One server used about half a processor core on average and up to 640 MB
of memory for the 201 open maps.

How to read this: servers, PostgreSQL 18 (in Docker, with default settings) and all 650 people shared one laptop, an Apple
M3 Pro with 12 cores, which also did other work. So there was no network, and the differences between runs come more from
the laptop than from the number of servers. In earlier runs, while compilers kept the same laptop overloaded (a load average
of 50 to 140), answers took many seconds and in some runs nearly all people lost their connection. The confirmed changes
were there in every run that got as far as the check. Measure on your own hardware before you rely on these numbers.
