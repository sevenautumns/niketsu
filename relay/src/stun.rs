//! The one request of STUN (RFC 8489) a peer behind a NAT asks: where it is
//! seen from outside. The relay answers it itself, so that nobody else
//! learns who uses niketsu. Anything else gets no answer.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tracing::{debug, warn};

const BINDING_REQUEST: u16 = 0x0001;
const BINDING_SUCCESS: u16 = 0x0101;
const MAGIC_COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
const XOR_MAPPED_ADDRESS: u16 = 0x0020;
const HEADER: usize = 20;

/// Larger than any request worth an answer.
const DATAGRAM: usize = 1500;

/// The answer to `request` from `from`, if it is a binding request.
pub(crate) fn answer(request: &[u8], from: SocketAddr) -> Option<Vec<u8>> {
    let (header, attributes) = request.split_at_checked(HEADER)?;
    let length = u16::from_be_bytes([header[2], header[3]]) as usize;
    if u16::from_be_bytes([header[0], header[1]]) != BINDING_REQUEST
        || header[4..8] != MAGIC_COOKIE
        || length != attributes.len()
        || !length.is_multiple_of(4)
    {
        return None;
    }
    let mask: [u8; 16] = header[4..].try_into().ok()?;
    let port = from.port() ^ u16::from_be_bytes([mask[0], mask[1]]);
    let (family, ip) = match from.ip().to_canonical() {
        IpAddr::V4(ip) => (1, ip.octets().to_vec()),
        IpAddr::V6(ip) => (2, ip.octets().to_vec()),
    };
    let mut value = vec![0, family];
    value.extend(port.to_be_bytes());
    value.extend(ip.iter().zip(mask).map(|(b, m)| b ^ m));
    let mut out = Vec::with_capacity(HEADER + 4 + value.len());
    out.extend(BINDING_SUCCESS.to_be_bytes());
    out.extend((4 + value.len() as u16).to_be_bytes());
    out.extend(&header[4..]);
    out.extend(XOR_MAPPED_ADDRESS.to_be_bytes());
    out.extend((value.len() as u16).to_be_bytes());
    out.extend(value);
    Some(out)
}

/// The sockets STUN is answered on, IPv4 and IPv6.
pub(crate) struct Server {
    sockets: Vec<UdpSocket>,
}

impl Server {
    /// Binds `port` on every interface, on what of IPv4 and IPv6 it can.
    /// `None` if neither: the relay goes on without.
    pub(crate) fn bind(port: u16) -> Option<Self> {
        let mut sockets = Vec::new();
        let mut port = port;
        for ip in [
            IpAddr::from(Ipv4Addr::UNSPECIFIED),
            IpAddr::from(Ipv6Addr::UNSPECIFIED),
        ] {
            match socket(SocketAddr::new(ip, port)) {
                Ok(socket) => {
                    // what the system chose for port 0 holds for both
                    port = socket.local_addr().map_or(port, |a| a.port());
                    sockets.push(socket);
                }
                Err(error) => warn!(%ip, port, %error, "Not answering STUN"),
            }
        }
        (!sockets.is_empty()).then_some(Self { sockets })
    }

    pub(crate) fn port(&self) -> Option<u16> {
        let socket = self.sockets.first()?;
        socket.local_addr().ok().map(|a| a.port())
    }

    /// Answers until dropped.
    pub(crate) async fn serve(&self) {
        let mut buf = vec![0; DATAGRAM];
        loop {
            let (n, from, socket) = self.recv(&mut buf).await;
            let Some(answer) = answer(&buf[..n], from) else {
                continue;
            };
            if let Err(error) = socket.send_to(&answer, from).await {
                debug!(%from, %error, "STUN answer not sent");
            }
        }
    }

    async fn recv(&self, buf: &mut [u8]) -> (usize, SocketAddr, &UdpSocket) {
        std::future::poll_fn(|cx| {
            for socket in &self.sockets {
                let mut read = tokio::io::ReadBuf::new(buf);
                match socket.poll_recv_from(cx, &mut read) {
                    std::task::Poll::Ready(Ok(from)) => {
                        return std::task::Poll::Ready((read.filled().len(), from, socket));
                    }
                    // the system's word on a datagram sent before ends
                    // nothing
                    std::task::Poll::Ready(Err(error)) => {
                        debug!(%error, "STUN not received");
                        cx.waker().wake_by_ref();
                    }
                    std::task::Poll::Pending => {}
                }
            }
            std::task::Poll::Pending
        })
        .await
    }
}

/// A socket of IPv6 alone, so that the one of IPv4 may have the same port.
fn socket(addr: SocketAddr) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::for_address(addr), Type::DGRAM, Some(Protocol::UDP))?;
    if addr.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    socket.set_nonblocking(true)?;
    socket.bind(&addr.into())?;
    UdpSocket::from_std(socket.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// RFC 5769, 2.1, a request with SOFTWARE, PRIORITY, ICE-CONTROLLED,
    /// USERNAME, MESSAGE-INTEGRITY and FINGERPRINT.
    fn request() -> Vec<u8> {
        hex("00 01 00 58 21 12 a4 42 b7 e7 a7 01 bc 34 d6 86 fa 87 df ae
             80 22 00 10 53 54 55 4e 20 74 65 73 74 20 63 6c 69 65 6e 74
             00 24 00 04 6e 00 01 ff
             80 29 00 08 93 2f f9 b1 51 26 3b 36
             00 06 00 09 65 76 74 6a 3a 68 36 76 59 20 20 20
             00 08 00 14 9a ea a7 0c bf d8 cb 56 78 1e f2 b5 b2 d3 f2 49 c1 b5 71 a2
             80 28 00 04 e5 7a 3b cf")
    }

    #[test]
    fn a_binding_request_is_answered_with_where_it_came_from() {
        // RFC 5769, 2.2 and 2.3 without SOFTWARE, MESSAGE-INTEGRITY and
        // FINGERPRINT: the address they name
        let v4 = hex("01 01 00 0c 21 12 a4 42 b7 e7 a7 01 bc 34 d6 86 fa 87 df ae
                      00 20 00 08 00 01 a1 47 e1 12 a6 43");
        assert_eq!(
            answer(&request(), "192.0.2.1:32853".parse().unwrap()),
            Some(v4)
        );
        let v6 = hex("01 01 00 18 21 12 a4 42 b7 e7 a7 01 bc 34 d6 86 fa 87 df ae
                      00 20 00 14 00 02 a1 47 01 13 a9 fa a5 d3 f1 79 bc 25 f4 b5 be d2 b9 d9");
        let from = "[2001:db8:1234:5678:11:2233:4455:6677]:32853"
            .parse()
            .unwrap();
        assert_eq!(answer(&request(), from), Some(v6));
    }

    #[test]
    fn anything_else_gets_no_answer() {
        let from = "192.0.2.1:32853".parse().unwrap();
        let header = request()[..HEADER].to_vec();
        let mut empty = header.clone();
        empty[2..4].copy_from_slice(&[0, 0]);
        assert!(
            answer(&empty, from).is_some(),
            "a request without attributes"
        );
        let mut other_kind = empty.clone();
        other_kind[1] = 0x02;
        let mut no_cookie = empty.clone();
        no_cookie[4] = 0;
        let refused = [
            Vec::new(),
            header[..HEADER - 1].to_vec(),
            header,
            request()[..request().len() - 1].to_vec(),
            [request(), vec![0; 4]].concat(),
            other_kind,
            no_cookie,
            b"GET / HTTP/1.1\r\n\r\n".to_vec(),
        ];
        for request in refused {
            assert_eq!(answer(&request, from), None, "{request:02x?}");
        }
    }
}
