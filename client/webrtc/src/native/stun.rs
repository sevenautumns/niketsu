//! The one request of STUN (RFC 8489) a peer needs, and its answer. str0m
//! knows STUN as ICE uses it, where every answer is signed: a server's is
//! not.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

const BINDING_REQUEST: u16 = 0x0001;
const BINDING_SUCCESS: u16 = 0x0101;
const MAGIC_COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
const MAPPED_ADDRESS: u16 = 0x0001;
const XOR_MAPPED_ADDRESS: u16 = 0x0020;

pub(super) type Id = [u8; 12];

/// A binding request with nothing but its header.
pub(super) fn request(id: &Id) -> [u8; 20] {
    let mut out = [0; 20];
    out[..2].copy_from_slice(&BINDING_REQUEST.to_be_bytes());
    out[4..8].copy_from_slice(&MAGIC_COOKIE);
    out[8..].copy_from_slice(id);
    out
}

/// The address a successful answer to request `id` names.
pub(super) fn mapped(message: &[u8], id: &Id) -> Option<SocketAddr> {
    let (header, mut attributes) = message.split_at_checked(20)?;
    if u16::from_be_bytes([header[0], header[1]]) != BINDING_SUCCESS
        || header[4..8] != MAGIC_COOKIE
        || &header[8..] != id
    {
        return None;
    }
    let mut plain = None;
    while let Some((head, rest)) = attributes.split_at_checked(4) {
        let kind = u16::from_be_bytes([head[0], head[1]]);
        let len = u16::from_be_bytes([head[2], head[3]]) as usize;
        let value = rest.get(..len)?;
        match kind {
            XOR_MAPPED_ADDRESS => return address(value, Some(header[4..].try_into().ok()?)),
            // a server of RFC 3489 knows only this one
            MAPPED_ADDRESS => plain = address(value, None),
            _ => {}
        }
        attributes = rest.get(len.next_multiple_of(4)..).unwrap_or_default();
    }
    plain
}

/// An address attribute, XOR'd with cookie and id where `mask` is given.
fn address(value: &[u8], mask: Option<[u8; 16]>) -> Option<SocketAddr> {
    let mask = mask.unwrap_or_default();
    let port = u16::from_be_bytes([value.get(2)? ^ mask[0], value.get(3)? ^ mask[1]]);
    let ip = value.get(4..)?;
    let mut octets = [0; 16];
    for ((o, v), m) in octets.iter_mut().zip(ip).zip(mask) {
        *o = v ^ m;
    }
    let ip = match (value[1], ip.len()) {
        (1, 4) => IpAddr::V4(Ipv4Addr::new(octets[0], octets[1], octets[2], octets[3])),
        (2, 16) => IpAddr::V6(Ipv6Addr::from(octets)),
        _ => return None,
    };
    Some(SocketAddr::new(ip, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Id = [
        0xb7, 0xe7, 0xa7, 0x01, 0xbc, 0x34, 0xd6, 0x86, 0xfa, 0x87, 0xdf, 0xae,
    ];

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// RFC 5769, 2.2: an answer with SOFTWARE before, and MESSAGE-INTEGRITY
    /// and FINGERPRINT after the address.
    fn ipv4() -> Vec<u8> {
        hex("01 01 00 3c 21 12 a4 42 b7 e7 a7 01 bc 34 d6 86 fa 87 df ae
             80 22 00 0b 74 65 73 74 20 76 65 63 74 6f 72 20
             00 20 00 08 00 01 a1 47 e1 12 a6 43
             00 08 00 14 2b 91 f5 99 fd 9e 90 c3 8c 74 89 f9 2a f9 ba 53 f0 6b e7 d7
             80 28 00 04 c0 7d 4c 96")
    }

    /// RFC 5769, 2.3.
    fn ipv6() -> Vec<u8> {
        hex("01 01 00 48 21 12 a4 42 b7 e7 a7 01 bc 34 d6 86 fa 87 df ae
             80 22 00 0b 74 65 73 74 20 76 65 63 74 6f 72 20
             00 20 00 14 00 02 a1 47 01 13 a9 fa a5 d3 f1 79 bc 25 f4 b5 be d2 b9 d9
             00 08 00 14 a3 82 95 4e 4b e6 7b f1 17 84 c9 7c 82 92 c2 75 bf e3 ed 41
             80 28 00 04 c8 fb 0b 4c")
    }

    #[test]
    fn an_answer_names_where_the_server_sees_the_asker() {
        assert_eq!(
            mapped(&ipv4(), &ID),
            Some("192.0.2.1:32853".parse().unwrap())
        );
        let v6 = "[2001:db8:1234:5678:11:2233:4455:6677]:32853";
        assert_eq!(mapped(&ipv6(), &ID), Some(v6.parse().unwrap()));
        let plain = hex("01 01 00 0c 21 12 a4 42 b7 e7 a7 01 bc 34 d6 86 fa 87 df ae
                         00 01 00 08 00 01 80 55 c0 00 02 01");
        assert_eq!(
            mapped(&plain, &ID),
            Some("192.0.2.1:32853".parse().unwrap())
        );
    }

    #[test]
    fn anything_else_names_nothing() {
        let mut other = ID;
        other[0] ^= 1;
        assert_eq!(mapped(&ipv4(), &other), None);
        assert_eq!(mapped(&request(&ID), &ID), None);
        for cut in 0..ipv4().len() - 32 {
            assert_eq!(mapped(&ipv4()[..cut], &ID), None, "{cut}");
        }
        let mut wrong_family = ipv4();
        wrong_family[41] = 2;
        assert_eq!(mapped(&wrong_family, &ID), None);
    }

    #[test]
    fn a_request_is_a_header() {
        let request = request(&ID);
        assert_eq!(request[..8], [0, 1, 0, 0, 0x21, 0x12, 0xa4, 0x42]);
        assert_eq!(request[8..], ID);
    }
}
