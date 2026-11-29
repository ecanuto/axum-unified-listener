use std::net::SocketAddr;
use std::path::PathBuf;

use axum_unified_listener::{Address, Listener};
use tempfile::TempDir;

#[test]
fn parses_tcp_and_unix_addresses() {
    let tcp: Address = "0.0.0.0:9000".parse().unwrap();
    assert_eq!(tcp, Address::Tcp(SocketAddr::from(([0, 0, 0, 0], 9000))));

    let uds: Address = "unix:/tmp/roomcast.sock".parse().unwrap();
    assert_eq!(uds, Address::Uds(PathBuf::from("/tmp/roomcast.sock")));
}

#[tokio::test]
async fn binds_tcp_and_reports_the_address() {
    let listener = Listener::bind("127.0.0.1:0").await.unwrap();

    match listener.address().unwrap() {
        Address::Tcp(addr) => assert_ne!(addr.port(), 0),
        Address::Uds(_) => panic!("expected a TCP address"),
    }
}

#[tokio::test]
async fn binds_uds_and_removes_it_on_drop() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("roomcast.sock");
    let listener = Listener::bind(Address::Uds(path.clone())).await.unwrap();

    assert!(path.exists());
    assert_eq!(listener.address().unwrap(), Address::Uds(path.clone()));

    drop(listener);
    assert!(!path.exists());
}

#[tokio::test]
async fn rejects_an_invalid_address() {
    assert!(Listener::bind("not-an-address").await.is_err());
}
