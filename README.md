# Eventide

Eventide is the starting point for a self-hosted rebuild of Serenity using
[Laravel Rust](https://laravel.com/rust). It serves a plain-text name at `/`
and Laravel's health check at `/up`. It doesn't store data or implement
planning workflows yet.

## Run locally

Install [Rust and Cargo](https://rustup.rs/) (Rust 1.99 or newer) and a native
build toolchain (`build-essential` on Debian/Ubuntu or Xcode Command Line Tools
on macOS). This server doesn't need Node.js, PHP, a database, or Laravel Cloud.
Laravel Rust is in beta, so use the versions in `Cargo.lock`.

From the repository root, run this once to compile the app and create `.env`
from `.env.example` with a fresh encryption key:

```sh
cargo run --locked -- key:generate
```

Keep `.env` private. Start the server with:

```sh
cargo run --locked
```

In a second terminal, check the running server and run the HTTP test:

```sh
curl -fsS http://127.0.0.1:8000/        # Eventide
curl -fsS -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8000/up  # 200
cargo test --locked
```

Press Ctrl+C to stop the server. To change the local port, edit `SERVER_PORT`
in `.env` and restart.

## Self-hosting

Build on the target Linux platform with `cargo build --release --locked`.
Run `target/release/eventide` under a process manager behind an HTTPS reverse
proxy. Use a separate server key, `APP_ENV=production`, and `APP_DEBUG=false`.
The default listener is loopback only. See Laravel's [deployment guide](https://laravel.com/rust/docs/deployment)
for proxy and process configuration.
