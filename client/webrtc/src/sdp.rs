//! What is checked of a description before anything reads it, and the
//! address it gives its peer. A description comes from another peer: it
//! costs little to refuse.
//!
//! Between peers a description goes as its fields ([`Description`]): what a
//! peer reads of its own description, and writes into the same template
//! for the other's.

use std::fmt::Write as _;

use libp2p::Multiaddr;
use libp2p::multiaddr::Protocol;
use libp2p::multiaddr::multihash::Multihash;
use niketsu_protocol::punch::{Candidate, CandidateKind, Description, Setup};

use crate::Error;

/// The `mid` of the one media section of an offer written from fields. The
/// answerer's own description takes it from there; the offerer's keeps its
/// own, as its peer connection holds it.
pub(crate) const MID: &str = "0";

/// What each end says it reads at most of one message; this crate writes
/// [`crate::MESSAGE`] at most.
const MAX_MESSAGE_SIZE: usize = 262_144;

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

/// The fields of a description of this peer's own.
pub(crate) fn describe(sdp: &str) -> Result<Description, Error> {
    let refuse = |why: &str| Error::Description(why.into());
    let lines = || sdp.lines().map(str::trim_end);
    let attribute = |name: &str| {
        let prefix = format!("a={name}:");
        lines().find_map(move |l| l.strip_prefix(&prefix).map(str::to_owned))
    };
    let fingerprint = attribute("fingerprint").ok_or_else(|| refuse("no fingerprint"))?;
    let fingerprint = sha256(&fingerprint).ok_or_else(|| refuse("no fingerprint of SHA-256"))?;
    let setup = match attribute("setup").as_deref() {
        Some("actpass") => Setup::ActPass,
        Some("active") => Setup::Active,
        Some("passive") => Setup::Passive,
        _ => return Err(refuse("no end of DTLS")),
    };
    let description = Description {
        fingerprint,
        ufrag: attribute("ice-ufrag").ok_or_else(|| refuse("no ufrag"))?,
        pwd: attribute("ice-pwd").ok_or_else(|| refuse("no pwd"))?,
        setup,
        candidates: lines()
            .filter_map(|l| l.strip_prefix("a=candidate:"))
            .filter_map(candidate)
            .filter(|c| c.host.len() <= Description::HOST_MAXIMUM)
            .take(Description::CANDIDATES_MAXIMUM)
            .collect(),
    };
    match description.fits() {
        true => Ok(description),
        false => Err(refuse("more than a description takes")),
    }
}

/// `<foundation> 1 udp <priority> <host> <port> typ <kind> …`, of UDP and
/// the one component alone.
fn candidate(line: &str) -> Option<Candidate> {
    let mut parts = line.split_ascii_whitespace();
    let (_foundation, component, transport) = (parts.next()?, parts.next()?, parts.next()?);
    if component != "1" || !transport.eq_ignore_ascii_case("udp") {
        return None;
    }
    let priority = parts.next()?.parse().ok()?;
    let host = parts.next()?.to_owned();
    let port = parts.next()?.parse().ok()?;
    if parts.next()? != "typ" {
        return None;
    }
    let kind = match parts.next()? {
        "host" => CandidateKind::Host,
        "srflx" => CandidateKind::ServerReflexive,
        "prflx" => CandidateKind::PeerReflexive,
        "relay" => CandidateKind::Relayed,
        _ => return None,
    };
    Some(Candidate {
        host,
        port,
        priority,
        kind,
    })
}

/// The description of another peer, from its fields, with the media
/// section named `mid`.
pub(crate) fn write(description: &Description, mid: &str) -> Result<String, Error> {
    if !description.fits() {
        return Err(Error::Description("more than a description takes".into()));
    }
    let Description {
        fingerprint,
        ufrag,
        pwd,
        setup,
        candidates,
    } = description;
    let fingerprint: Vec<String> = fingerprint.iter().map(|b| format!("{b:02X}")).collect();
    let setup = match setup {
        Setup::ActPass => "actpass",
        Setup::Active => "active",
        Setup::Passive => "passive",
    };
    let mut sdp = format!(
        "v=0\r\n\
         o=- 0 0 IN IP4 0.0.0.0\r\n\
         s=-\r\n\
         t=0 0\r\n\
         a=group:BUNDLE {mid}\r\n\
         m=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n\
         c=IN IP4 0.0.0.0\r\n\
         a=mid:{mid}\r\n\
         a=ice-ufrag:{ufrag}\r\n\
         a=ice-pwd:{pwd}\r\n\
         a=fingerprint:sha-256 {}\r\n\
         a=setup:{setup}\r\n\
         a=sctp-port:5000\r\n\
         a=max-message-size:{MAX_MESSAGE_SIZE}\r\n",
        fingerprint.join(":"),
    );
    for (foundation, candidate) in candidates.iter().enumerate() {
        let Candidate {
            host,
            port,
            priority,
            kind,
        } = candidate;
        let kind = match kind {
            CandidateKind::Host => "host",
            CandidateKind::ServerReflexive => "srflx raddr 0.0.0.0 rport 0",
            CandidateKind::PeerReflexive => "prflx raddr 0.0.0.0 rport 0",
            CandidateKind::Relayed => "relay raddr 0.0.0.0 rport 0",
        };
        let line = format!("a=candidate:{foundation} 1 udp {priority} {host} {port} typ {kind}");
        writeln!(sdp, "{line}\r").expect("a string takes what is written");
    }
    sdp.push_str("a=end-of-candidates\r\n");
    Ok(sdp)
}

/// The `mid` of the one media section of a description of this peer's own.
pub(crate) fn mid(sdp: &str) -> Option<String> {
    sdp.lines()
        .map(str::trim_end)
        .find_map(|l| l.strip_prefix("a=mid:"))
        .map(str::to_owned)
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

    /// What is read of a description is written back the same, and names
    /// the peer by the same certificate.
    #[test]
    fn a_description_is_written_from_its_fields_as_it_was_read() {
        let sdp = description(&[
            "v=0",
            "m=application 9 UDP/DTLS/SCTP webrtc-datachannel",
            FINGERPRINT,
            "a=ice-ufrag:ufrag",
            "a=ice-pwd:0123456789abcdefghijkl",
            "a=setup:actpass",
            "a=mid:XFr",
            "a=candidate:1 1 udp 2130706431 127.0.0.1 4000 typ host ufrag ufrag",
            "a=candidate:2 1 UDP 1686052607 203.0.113.1 4001 typ srflx raddr 0.0.0.0 rport 0",
            "a=candidate:3 1 tcp 1 127.0.0.1 9 typ host tcptype active",
            "a=candidate:4 1 udp 2122260223 1f4712db-ea17-4bcf-a596-105139dfd8bf.local 4002 typ host",
        ]);
        let fields = describe(&sdp).unwrap();
        assert_eq!(fields.ufrag, "ufrag");
        assert_eq!(fields.setup, Setup::ActPass);
        let hosts: Vec<_> = fields.candidates.iter().map(|c| c.host.as_str()).collect();
        assert_eq!(
            hosts,
            [
                "127.0.0.1",
                "203.0.113.1",
                "1f4712db-ea17-4bcf-a596-105139dfd8bf.local"
            ],
            "UDP alone"
        );
        assert_eq!(mid(&sdp).as_deref(), Some("XFr"));

        let written = write(&fields, MID).unwrap();
        assert_eq!(describe(&written).unwrap(), fields);
        assert_eq!(check(&written).unwrap(), check(&sdp).unwrap());
        assert_eq!(mid(&written).as_deref(), Some(MID));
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
