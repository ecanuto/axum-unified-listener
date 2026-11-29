//! A unified TCP and Unix-socket listener for axum.
//!
//! `Listener` implements [`axum::serve::Listener`], so code that chooses
//! between TCP and Unix sockets at runtime can pass a single type to
//! `axum::serve`.
//!
//! This is a Unix-only crate for now.

#[cfg(not(unix))]
compile_error!("this crate requires a Unix-like operating system");

use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::os::unix::fs::FileTypeExt;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, UnixListener};

/// How long to wait after an accept error.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// Where a listener binds: a TCP address or a Unix socket path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    /// A TCP address.
    Tcp(SocketAddr),
    /// A Unix socket.
    Uds(PathBuf),
}

impl Address {
    /// Listens on all interfaces at this port.
    pub fn tcp(port: u16) -> Address {
        let ip = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
        return Address::Tcp(SocketAddr::new(ip, port));
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Address::Tcp(addr) => return write!(f, "{addr}"),
            Address::Uds(path) => return write!(f, "unix:{}", path.display()),
        }
    }
}

impl FromStr for Address {
    type Err = String;

    /// Parses `IP:port`, `host:port` or `unix:/path`. A host is resolved,
    /// preferring IPv4 as Frappe's Node does.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Some(path) = value.strip_prefix("unix:") {
            if path.is_empty() {
                return Err("missing Unix socket path".to_string());
            }

            return Ok(Address::Uds(PathBuf::from(path)));
        }

        let addrs: Vec<SocketAddr> = value
            .to_socket_addrs()
            .map_err(|err| format!("cannot resolve {value}: {err}"))?
            .collect();

        let addr = addrs
            .iter()
            .find(|addr| addr.is_ipv4())
            .or_else(|| addrs.first())
            .copied()
            .ok_or_else(|| format!("{value} did not resolve to an address"))?;

        return Ok(Address::Tcp(addr));
    }
}

/// A connection from either listener.
pub trait AsyncConnection: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncConnection for T {}

/// A boxed connection from either listener.
pub type Connection = Box<dyn AsyncConnection>;

/// Converts a value into a listener address.
pub trait ToAddress {
    /// Converts this value into an address, or reports a parse error.
    fn to_address(&self) -> io::Result<Address>;
}

impl ToAddress for Address {
    fn to_address(&self) -> io::Result<Address> {
        return Ok(self.clone());
    }
}

impl ToAddress for str {
    fn to_address(&self) -> io::Result<Address> {
        return Address::from_str(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err));
    }
}

impl ToAddress for String {
    fn to_address(&self) -> io::Result<Address> {
        return self.as_str().to_address();
    }
}

impl<T: ToAddress + ?Sized> ToAddress for &T {
    fn to_address(&self) -> io::Result<Address> {
        return (*self).to_address();
    }
}

/// A bound TCP or Unix-socket listener.
pub enum Listener {
    /// A TCP listener.
    Tcp(TcpListener),
    /// A Unix-socket listener and the path to remove on drop.
    Uds(UnixListener, PathBuf),
}

impl Listener {
    /// Binds to the address; an existing Unix socket is an error.
    pub async fn bind<A: ToAddress>(address: A) -> io::Result<Listener> {
        let address = address.to_address()?;

        match address {
            Address::Tcp(addr) => {
                let listener = TcpListener::bind(addr).await?;
                return Ok(Listener::Tcp(listener));
            }
            Address::Uds(path) => {
                let listener = UnixListener::bind(&path).map_err(|err| {
                    io::Error::new(
                        err.kind(),
                        format!("cannot bind Unix socket {}: {err}", path.display()),
                    )
                })?;
                return Ok(Listener::Uds(listener, path));
            }
        }
    }

    /// Reports the endpoint the listener is bound to.
    pub fn address(&self) -> io::Result<Address> {
        match self {
            Listener::Tcp(listener) => return Ok(Address::Tcp(listener.local_addr()?)),
            Listener::Uds(_, path) => return Ok(Address::Uds(path.clone())),
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // Best effort: remove the Unix socket when the listener goes away.
        if let Listener::Uds(_, path) = self
            && let Ok(metadata) = std::fs::symlink_metadata(path.as_path())
            && metadata.file_type().is_socket()
        {
            let _ = std::fs::remove_file(path.as_path());
        }
    }
}

impl axum::serve::Listener for Listener {
    type Io = Connection;
    type Addr = ();

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            // Call Tokio's accept, not the axum Listener method with the same name.
            let accepted: io::Result<Connection> = match self {
                Listener::Tcp(listener) => match TcpListener::accept(listener).await {
                    Ok((stream, _)) => Ok(Box::new(stream) as Connection),
                    Err(err) => Err(err),
                },
                Listener::Uds(listener, _) => match UnixListener::accept(listener).await {
                    Ok((stream, _)) => Ok(Box::new(stream) as Connection),
                    Err(err) => Err(err),
                },
            };

            match accepted {
                Ok(stream) => return (stream, ()),
                Err(err) => {
                    eprintln!("accept error: {err}");
                    tokio::time::sleep(ACCEPT_BACKOFF).await;
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        return Ok(());
    }
}
