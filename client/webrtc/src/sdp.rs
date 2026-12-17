//! What is checked of a description before anything reads it, and the
//! address it gives its peer. A description comes from another peer: it
//! costs little to refuse.

use libp2p::Multiaddr;
use libp2p::multiaddr::Protocol;
use libp2p::multiaddr::multihash::Multihash;

use crate::Error;

/// More than any description of a peer with many interfaces takes.
const MAX_LENGTH: usize = 16 * 1024;

/// Each is paired with every local address and checked; more than a peer
/// with many interfaces has.
const MAX_CANDIDATES: usize = 64;

/// The multihash code of SHA-256.
const SHA256: u64 = 0x12;

/// Checks a description, and gives the address of the peer that wrote it:
/// its certificate.
pub(crate) fn check(sdp: &str) -> Result<Multiaddr, Error> {
    let refuse = |why: &str| Err(Error::Description(why.into()));
    if sdp.len() > MAX_LENGTH {
        return refuse("too long");
    }
    let lines = || sdp.lines().map(str::trim_end);
    let mut media = lines().filter(|l| l.starts_with("m="));
    match (media.next(), media.next()) {
        (Some(m), None) if m.starts_with("m=application ") => {}
        _ => return refuse("not one data channel alone"),
    }
    if lines().filter(|l| l.starts_with("a=candidate:")).count() > MAX_CANDIDATES {
        return refuse("too many addresses");
    }
    let Some(fingerprint) = lines().find_map(|l| l.strip_prefix("a=fingerprint:")) else {
        return refuse("no fingerprint");
    };
    let Some(hash) = sha256(fingerprint) else {
        return refuse("no fingerprint of SHA-256");
    };
    let hash = Multihash::wrap(SHA256, &hash).expect("32 bytes fit a multihash of 64");
    Ok(Multiaddr::empty()
        .with(Protocol::WebRTC)
        .with(Protocol::Certhash(hash)))
}

/// `sha-256 AB:CD:…`
fn sha256(fingerprint: &str) -> Option<[u8; 32]> {
    let (function, hex) = fingerprint.split_once(' ')?;
    if !function.eq_ignore_ascii_case("sha-256") {
        return None;
    }
    let mut hash = [0; 32];
    let mut bytes = hex.split(':');
    for byte in &mut hash {
        let pair = bytes.next()?;
        if pair.len() != 2 {
            return None;
        }
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    bytes.next().is_none().then_some(hash)
}

/// The address `check` gave, from one that may end in `/p2p/…`; `None` if it
/// is not one of this transport.
pub(crate) fn address(addr: &Multiaddr) -> Option<Multiaddr> {
    let mut parts = addr.iter();
    let (Some(Protocol::WebRTC), Some(Protocol::Certhash(hash))) = (parts.next(), parts.next())
    else {
        return None;
    };
    match (parts.next(), parts.next()) {
        (None, _) | (Some(Protocol::P2p(_)), None) => Some(
            Multiaddr::empty()
                .with(Protocol::WebRTC)
                .with(Protocol::Certhash(hash)),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use libp2p::PeerId;

    use super::*;

    const FINGERPRINT: &str = "a=fingerprint:sha-256 \
        0F:1E:2D:3C:4B:5A:69:78:87:96:A5:B4:C3:D2:E1:F0:\
        0F:1E:2D:3C:4B:5A:69:78:87:96:A5:B4:C3:D2:E1:F0";

    fn description(lines: &[&str]) -> String {
        lines.iter().map(|l| format!("{l}\r\n")).collect()
    }

    fn valid() -> String {
        description(&[
            "v=0",
            "m=application 9 UDP/DTLS/SCTP webrtc-datachannel",
            FINGERPRINT,
            "a=candidate:1 1 udp 2130706431 127.0.0.1 4000 typ host",
        ])
    }

    #[test]
    fn a_description_names_its_peer_by_its_certificate() {
        let addr = check(&valid()).unwrap();
        assert_eq!(check(&valid().to_lowercase()).unwrap(), addr);
        let other = valid().replace("E1:F0\r\n", "E1:F1\r\n");
        assert_ne!(check(&other).unwrap(), addr);
    }

    #[test]
    fn a_description_that_is_not_ours_is_refused() {
        let refused = [
            description(&["v=0", FINGERPRINT]),
            description(&["m=audio 9 UDP/TLS/RTP/SAVPF 111", FINGERPRINT]),
            valid().replace("m=application", "m=application 9 x\r\nm=video"),
            valid().replace(FINGERPRINT, ""),
            valid().replace("sha-256", "sha-1"),
            valid().replace("E1:F0\r\n", "E1\r\n"),
            valid().replace("E1:F0\r\n", "E1:F0:00\r\n"),
            valid().replace("E1:F0\r\n", "E1:G0\r\n"),
            valid() + &"a=candidate:1 1 udp 1 10.0.0.1 1 typ host\r\n".repeat(MAX_CANDIDATES),
            valid() + &"a=x\r\n".repeat(MAX_LENGTH / 5),
        ];
        for sdp in refused {
            assert!(check(&sdp).is_err(), "{sdp}");
        }
    }

    #[test]
    fn only_its_own_addresses_are_this_transports() {
        let addr = check(&valid()).unwrap();
        let peer = PeerId::random();
        assert_eq!(address(&addr), Some(addr.clone()));
        assert_eq!(
            address(&addr.clone().with(Protocol::P2p(peer))),
            Some(addr.clone())
        );
        let circuit = addr
            .clone()
            .with(Protocol::P2p(peer))
            .with(Protocol::P2pCircuit);
        assert_eq!(address(&circuit), None);
        assert_eq!(address(&"/ip4/127.0.0.1/tcp/1".parse().unwrap()), None);
    }
}
