# axum-unified-listener

A unified TCP and Unix domain socket listener for [axum](https://github.com/tokio-rs/axum).

`Listener` implements [`axum::serve::Listener`], so an application can choose
TCP or a Unix socket at runtime and pass one type to `axum::serve`.

> Status: Unix-only and not published yet. The listener uses `Addr = ()`, so
> axum's connect info is not exposed at the moment.

## Installation

The crate is not on crates.io yet. Use the repository as a git dependency:

```toml
[dependencies]
axum-unified-listener = { git = "https://github.com/ecanuto/axum-unified-listener" }
```

## Usage

```rust
use axum::{Router, routing::get};
use axum_unified_listener::{Address, Listener};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: Address = "0.0.0.0:9000".parse().unwrap();
    let listener = Listener::bind(address).await?;

    let app = Router::new().route("/", get(|| async { "ok" }));
    axum::serve(listener, app).await?;

    return Ok(());
}
```

For a Unix socket:

```rust
let address: Address = "unix:/tmp/axum.sock".parse().unwrap();
let listener = Listener::bind(address).await?;
```

## Address formats

- `IP:port`, for example `127.0.0.1:9000`;
- `host:port`, resolved with IPv4 preferred;
- `unix:/path`, for example `unix:/tmp/axum.sock`.

`Listener::address` returns the bound address, so a TCP port of `0` resolves to
the effective port.

## Unix socket behavior

- Binding fails if the path already exists; the crate does not remove a stale
  socket.
- `Listener` removes the socket file on drop.
- Accept errors are retried after a short backoff.

## License

This is free and unencumbered software released into the public domain under
the [Unlicense](LICENSE).
