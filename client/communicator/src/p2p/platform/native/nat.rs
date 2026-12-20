//! Opens this peer's NAT for another peer that is about to dial it: packets
//! from QUIC's own socket to where the relay sees the other, so that the NAT
//! lets the other's dial in.
//!
//! The first packets die on the way, with a TTL of 2 to 4: some routers
//! remember a packet that comes before their own peer sent anything there,
//! and then give that peer another port, after which no punch gets through.
//! So nothing of this peer's may arrive at the other's router before the
//! other has dialed. Later packets go further, in case there is a second NAT
//! on this side, and in the end all the way.
//!
//! libp2p-quic 0.14 does not hand out its socket, so it is looked for among
//! the process's file descriptors and duplicated. This is for now. The clean
//! way is a `quic::Provider` of our own whose `send_to` sets the TTL, which
//! cannot be written while libp2p-quic does not export `Runtime`, which the
//! trait returns: switch to it once that is public, and delete the search.
//! Where the socket is not found, as on Windows, libp2p opens the NAT itself,
//! with packets that arrive.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::ops::RangeInclusive;

use n0_future::task::AbortOnDropHandle;
use tracing::debug;

use crate::timing::{ALL_THE_WAY, HOPS};

/// What a packet that opens the NAT holds: nothing QUIC reads as a packet
/// of its own.
const PACKET: [u8; 16] = [0; 16];

/// The packets that open this peer's NAT for another. They stop once this
/// is dropped, as when the other is connected.
pub(crate) struct Opening(#[allow(dead_code)] AbortOnDropHandle<()>);

/// Sends the first packets to `other` from the socket of this process on
/// `port`, of `other`'s family, at once, and the rest from a task. An error
/// where that socket is not found.
pub(crate) fn open_nat(port: u16, other: SocketAddr) -> io::Result<Opening> {
    let socket = socket_on(port, other.is_ipv4())?;
    let (first, _) = &HOPS[0];
    send(&socket, other, first.clone())?;
    let rest = async move {
        for (n, (_, wait)) in HOPS.iter().enumerate() {
            n0_future::time::sleep(*wait).await;
            let sent = match HOPS.get(n + 1) {
                Some((hops, _)) => send(&socket, other, hops.clone()),
                None => break,
            };
            if let Err(error) = sent {
                debug!(%other, %error, "A packet to open the NAT was not sent");
            }
        }
        let (times, every) = ALL_THE_WAY;
        for _ in 0..times {
            if let Err(error) = socket.send_to(&PACKET, other) {
                debug!(%other, %error, "A packet to open the NAT was not sent");
            }
            n0_future::time::sleep(every).await;
        }
    };
    Ok(Opening(AbortOnDropHandle::new(n0_future::task::spawn(
        rest,
    ))))
}

/// Sends one packet for each number of hops, twice, as one may be lost. The
/// socket is QUIC's, so what that sends meanwhile on another thread dies as
/// well, and is sent again.
fn send(socket: &UdpSocket, other: SocketAddr, hops: RangeInclusive<u32>) -> io::Result<()> {
    // no port changes on the way in IPv6
    if other.is_ipv6() {
        return socket.send_to(&PACKET, other).map(drop);
    }
    let ttl = socket.ttl()?;
    let sent = hops.clone().chain(hops).try_for_each(|hops| {
        socket.set_ttl(hops)?;
        socket.send_to(&PACKET, other).map(drop)
    });
    socket.set_ttl(ttl)?;
    sent
}

/// A handle of its own to the UDP socket this process has on `port`.
#[cfg(unix)]
fn socket_on(port: u16, ipv4: bool) -> io::Result<UdpSocket> {
    use std::os::fd::{BorrowedFd, RawFd};

    use socket2::{Socket, Type};

    let open = if cfg!(any(target_os = "linux", target_os = "android")) {
        "/proc/self/fd"
    } else {
        "/dev/fd"
    };
    let numbers: Vec<RawFd> = std::fs::read_dir(open)?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect();
    let on_port = |fd: RawFd| {
        // SAFETY: `fd` is not negative, and it is borrowed only to duplicate
        // it. Another thread may have closed it since it was listed, or have
        // opened something else there: that fails, or duplicates the other
        // thing. Only the duplicate, which is ours, is looked at and used.
        let fd = unsafe { BorrowedFd::borrow_raw(fd) };
        let socket = Socket::from(fd.try_clone_to_owned().ok()?);
        let addr = socket.local_addr().ok()?.as_socket()?;
        (addr.port() == port && addr.is_ipv4() == ipv4 && socket.r#type().ok()? == Type::DGRAM)
            .then(|| socket.into())
    };
    numbers
        .into_iter()
        .filter(|fd| *fd >= 0)
        .find_map(on_port)
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Not looked for: libp2p opens the NAT.
#[cfg(not(unix))]
fn socket_on(_port: u16, _ipv4: bool) -> io::Result<UdpSocket> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use super::*;

    /// The socket on a port is found, of its family, and the packets that
    /// open the NAT come from it.
    #[tokio::test]
    async fn the_socket_on_a_port_is_found_and_the_packets_come_from_it() {
        let quic = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = quic.local_addr().unwrap().port();
        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        other
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let found = socket_on(port, true).unwrap();
        assert_eq!(found.local_addr().unwrap(), quic.local_addr().unwrap());
        assert!(socket_on(port, false).is_err(), "of another family");

        let _opening = open_nat(port, other.local_addr().unwrap()).unwrap();
        let mut packet = [0; 64];
        let (len, from) = other.recv_from(&mut packet).unwrap();
        assert_eq!((len, from), (PACKET.len(), quic.local_addr().unwrap()));
        assert_eq!(quic.ttl().unwrap(), found.ttl().unwrap());
        assert!(quic.ttl().unwrap() > 9, "the TTL is put back");
    }
}
