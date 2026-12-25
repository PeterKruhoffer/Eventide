# Eventide

Eventide runs one event per team on [Laravel Rust](https://laravel.com/rust)
and bundled SQLite. Staff sign in at `/`. Guests use `/event/<team-slug>`
without an account. `/up` is the framework health check.

## Run locally

Install [Rust and Cargo](https://rustup.rs/) (Rust 1.99 or newer) and a native
build toolchain (`build-essential` on Debian/Ubuntu or Xcode Command Line Tools
on macOS). No external database, Node.js, PHP or hosted identity service is required.
Laravel Rust is in beta, so use the versions in `Cargo.lock`.

From the repository root, run this once to compile the app and create `.env`
from `.env.example` with a fresh encryption key:

```sh
cargo run --locked -- key:generate
```

Keep `.env` private. Create a team once, replacing `harbour` with your own
public slug (lowercase letters, digits and hyphens). Save the two random keys
in a password manager and give each staff member only their role's key. The
database keeps only hashes. Start the server from the same directory:

```sh
cargo run --locked -- team:create harbour
cargo run --locked
```

1. Open `http://127.0.0.1:8000/` with the manager key. Save a draft with a
   local start and end in an IANA time zone. Under **New requests**, leave
   **Manual review** selected or choose **Automatic acceptance** to confirm
   new guests immediately while seats remain. Submit the saved draft.
2. Sign out and use the administrator key. Reject with a note for changes
   or approve to publish. Only a saved, submitted version can go live.
3. Share the public registration link. Guests request a seat with a name,
   email and answer. The first submission per case-insensitive email wins.
   Email ownership isn't verified. Retries never reveal an existing answer
   or a staff decision. Guests see their result on screen. No email is sent.
4. Either staff role can accept pending guests from the private roster.
   At capacity, new requests stay pending in both modes. Approval switches
   the form, seat limit and policy together. Existing bookings keep their
   status and original questions. Adding seats never promotes pending guests.

## Check the workflow

The HTTP scenario needs Python 3.9+ (standard library only). It creates an
isolated install, races two staff sessions, then restarts the server against
the same database. It never uses the running instance's data.

```sh
cargo build --locked
cargo test --locked
python3 tests/booking.py
```

Press Ctrl+C to stop the server. To change the local port, edit `SERVER_PORT`
in `.env` and restart.

## Self-hosting

Build on the target Linux platform with `cargo build --release --locked`.
Run `target/release/eventide` under a process manager behind an HTTPS reverse
proxy. Use a separate server key, `APP_ENV=production`, `APP_DEBUG=false`,
`SESSION_DRIVER=file` and `SESSION_SECURE_COOKIE=true`. Limit requests at
the proxy and forward only to the app. Never serve the working directory.
Keep `.env` and `storage/` private to the service user. Persist them on local
disk across upgrades and back up `storage/eventide.sqlite` with SQLite's
backup command or while the service is stopped. Run `team:create` with the
release binary for each new team. Use a distinct team slug per organization.
The default listener is loopback only. See Laravel's [deployment guide](https://laravel.com/rust/docs/deployment)
for proxy and process configuration.
