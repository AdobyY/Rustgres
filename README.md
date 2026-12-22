# Rustgres

**A small, fast Postgres IDE in a Docker image.** Start the container, open a
browser, and work on your databases.

[![CI](https://github.com/ricardojvsoares/Rustgres/actions/workflows/ci.yml/badge.svg)](https://github.com/ricardojvsoares/Rustgres/actions/workflows/ci.yml)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/query-light.png">
  <img alt="Rustgres: the schema tree on the left, a query with its result on the right" src="docs/images/query-dark.png">
</picture>

| 3.4 MB | 0.15 s | 164 KB | 6 MB |
|:---:|:---:|:---:|:---:|
| compressed image | from start to ready | first page load | memory while reading 1,000,000 rows |

[How these are measured](#size-and-speed). CI fails if they grow past their limits.

## Why

I wanted a Postgres tool that opens at once and stays out of the way. DBeaver
and pgAdmin felt heavy and slow to me. Rustgres does less, and does it quickly.

- **Large results stay in Postgres until you look at them.** Scroll through a
  million rows, or jump to the last one.
- **You see the SQL before it runs.** Edit rows in the grid, review the exact
  statements, then apply them in one transaction.
- **Everything works from the keyboard.** `Ctrl+K` lists every command.
- **SQL with completion.** Run one statement or a whole script, cancel it, read
  its plan, and search your history.
- **Schemas at a glance:** columns, indexes, constraints and DDL.
- **CSV and JSON export** of whole results.
- **Private.** No telemetry, and nothing is loaded from other sites.

![A query over a million rows, a jump to the last one, then a table opened and edited from the keyboard](docs/images/demo.gif)

### Edit rows, then review the SQL

![Three staged changes: a new row in green, an edited price in amber, a deleted row in red](docs/images/edit.png)

![The DELETE, UPDATE and INSERT statements for these changes, with an Apply button](docs/images/review.png)

## Quick start

```sh
docker run -d --name rustgres \
  -p 127.0.0.1:8432:8432 \
  -v rustgres:/data \
  --add-host host.docker.internal:host-gateway \
  -e RUSTGRES_PASSWORD=choose-one \
  ghcr.io/ricardojvsoares/rustgres
```

Open <http://localhost:8432> and enter the password you chose. The image runs on
amd64 and arm64.

## With a sample database

To try it without a database of your own:

```sh
git clone https://github.com/ricardojvsoares/Rustgres.git rustgres && cd rustgres
echo "RUSTGRES_PASSWORD=choose-one" > .env
docker compose up -d --wait
```

The first start builds the image, which takes a few minutes. `docker compose
down` stops it and keeps your data. Adding `-v` also deletes the data, including
the sample database.

## Connecting to your databases

Paste a `postgres://` address into the connection form, or fill in the fields.

**A database on the same computer:** use the host `host.docker.internal`. Inside
a container, `localhost` means the container itself. On Linux that name needs
the `--add-host` line above (`extra_hosts` in Compose), and Postgres must accept
connections from Docker's network: check `listen_addresses` and `pg_hba.conf`.

**A database in another container:** put both containers on one Docker network
and use the other container's name as the host.

Rustgres supports Postgres 15 to 19. Each tab keeps its own connection, so
poolers in transaction mode, such as PgBouncer with `pool_mode = transaction`,
do not work.

## Settings

| Variable | Default | Meaning |
|---|---|---|
| `RUSTGRES_PASSWORD` | none, required | The password to log in with |
| `RUSTGRES_PASSWORD_FILE` | | A file that holds the password, instead of the variable above |
| `DATABASE_URL` | | A connection that is always in the list |
| `RUSTGRES_KEY` | generated in `/data` | 64 hexadecimal characters that encrypt saved database passwords. Create one with `openssl rand -hex 32` |
| `RUSTGRES_SECURE_COOKIE` | `false` | Set to `true` behind HTTPS |
| `RUSTGRES_PORT` | `8432` | The port inside the container |
| `RUSTGRES_DATA_DIR` | `/data` | Where data is stored |

## Your data

Connections, open tabs, history and settings are in the `/data` volume. To back
it up, stop Rustgres first so that the copy is complete:

```sh
docker stop rustgres
docker run --rm -v rustgres:/data -v "$PWD":/backup alpine tar czf /backup/rustgres.tar.gz -C /data .
docker start rustgres
```

To restore it, unpack the file into an empty volume before starting Rustgres:

```sh
docker run --rm -v rustgres:/data -v "$PWD":/backup alpine tar xzf /backup/rustgres.tar.gz -C /data
```

With Compose, the volume is named `rustgres_rustgres`, and the commands to stop
and start are `docker compose stop` and `docker compose start`.

If you mount a folder instead of a volume, user 10001 must be able to write to
it: `sudo chown 10001:10001 <folder>`.

## Security: please read

- **Keep it on your own computer, or behind HTTPS.** The commands above accept
  connections from this computer only. Rustgres itself does not speak HTTPS. To
  reach it from elsewhere, put an HTTPS proxy in front of it and set
  `RUSTGRES_SECURE_COOKIE=true`. If logging in then fails with "Requests from
  other sites are not allowed", make the proxy pass on the `Host` header.
- **The generated key is stored beside what it protects.** Saved database
  passwords are encrypted, but anyone who copies the whole volume can decrypt
  them, unless you supply `RUSTGRES_KEY` from somewhere else. If you lose the
  key, you have to enter the passwords again.
- **History is not encrypted.** The last 1,000 statements of each connection are
  stored as you wrote them, including any secrets in them. Open tabs are too.
  "Clear history" in `Ctrl+K` deletes a connection's history.
- **The read-only switch prevents accidents, not attacks.** SQL can turn it off.
  Connect as a database role that may only read if it matters.

Rustgres has one user. It sends no telemetry, and its page loads nothing from
other sites.

## Good to know

- **An open result keeps a transaction open** on the Postgres server, so that
  you can scroll it. This delays vacuum, may use temporary disk space, and makes
  `ALTER TABLE` and similar statements on that table wait. It ends when you run
  something else in that tab, close the tab, or after 5 minutes without
  scrolling. Schema changes that you run in Rustgres close such results
  themselves. Other programs, such as a migration tool, have to wait.
- **"Go to end" and exports run the whole query.** Until then, Postgres does
  only the work for the rows you have seen.
- **A query that calls a function which may change data runs in full** and is
  committed at once, as in `psql`. Rustgres goes by the function's volatility.
  Postgres treats functions as `VOLATILE` unless they are declared otherwise, so
  declare read-only ones `STABLE` to see the first rows of a large result
  sooner. Functions called only through operators or casts are not noticed.
- **Closing the browser ends its sessions** after 10 minutes, and rolls back
  open transactions. The text of your tabs is kept.
- **Editing needs a primary key**, and is off while a tab has a transaction that
  you opened.
- **"Explain analyze" runs the statement** and rolls it back. Some effects, such
  as used sequence numbers, are not undone.
- Statements that return rows but are not queries, such as `INSERT … RETURNING`,
  show their first 10,000 rows.

## Size and speed

Measured with `node scripts/budgets.mjs` on 2026-12-22, on an amd64 PC with
Docker Desktop. CI fails when a limit is exceeded.

| | Measured | Limit |
|---|---|---|
| Image, compressed | 3.4 MB | 20 MB |
| Start until ready | 0.15 s | 1 s |
| First page load, compressed | 164 KB | 250 KB |
| Memory when idle | 3 MB | 30 MB |
| Memory while reading 1,000,000 rows | 6 MB | 60 MB |

## Development

You need Docker and Node 26. Cargo runs in a container.

```sh
docker compose -f compose.test.yaml up -d --wait pg15 pg19
docker compose -f compose.test.yaml run --rm cargo test

cd web
npm ci
npm run check && npm test
npm run build && npx playwright install chromium
docker compose -f ../compose.test.yaml run --rm cargo build
docker compose -f ../compose.test.yaml up -d --force-recreate app
npm run e2e

cd .. && node scripts/budgets.mjs
```

`server/` is the Rust server, and `web/` is the Svelte interface that it embeds.

To release a version, set it in `server/Cargo.toml`, run `cargo check` so that
`Cargo.lock` follows, commit, and push a tag such as `v0.1.0`. If all checks
pass, the image is published to `ghcr.io/ricardojvsoares/rustgres`.

## Contributing

Bug reports, ideas and pull requests are welcome. Read
[how to contribute](CONTRIBUTING.md) first. Report security problems
[privately](SECURITY.md).

## Licence

[MIT](LICENSE)
