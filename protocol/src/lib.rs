//! What a peer and the relay say to each other: about rooms, and on the
//! line over which the relay introduces two peers ([`punch`]). Both sides
//! build against these types, so the wire format cannot differ between them.

use libp2p::PeerId;
use serde::{Deserialize, Serialize};

pub mod frame;
pub mod introducer;
pub mod punch;

/// The request-response protocol the messages below travel on.
pub const AUTH_PROTOCOL: &str = "/authorisation/1";

/// A peer asks for a room: to join it, or to open it if nobody hosts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthRequest {
    pub room: String,
    /// A digest of the room's password, never the password itself.
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthResponse {
    pub status: AuthStatus,
    /// The room's host, unless the asking peer hosts the room itself.
    pub peer_id: Option<PeerId>,
    /// The UDP port the relay answers STUN on, for a peer it let in. An
    /// older relay sends none, and an older peer passes over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stun_port: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthStatus {
    Ok,
    Err,
}

#[cfg(test)]
mod tests {
    use futures::executor::block_on;
    use futures::io::Cursor;
    use libp2p::StreamProtocol;
    use libp2p::request_response::Codec;
    use libp2p::request_response::cbor::codec;
    use serde::de::DeserializeOwned;

    use super::*;

    /// `AuthResponse` before it told the STUN port.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Before {
        status: AuthStatus,
        peer_id: Option<PeerId>,
    }

    /// `response`, written by the codec the swarms use and read back as `T`.
    fn read_as<R, T>(response: R) -> T
    where
        R: Serialize + DeserializeOwned + Send,
        T: Serialize + DeserializeOwned + Send,
    {
        let protocol = StreamProtocol::new(AUTH_PROTOCOL);
        let mut wire = Vec::new();
        let mut writer = codec::Codec::<AuthRequest, R>::default();
        block_on(writer.write_response(&protocol, &mut wire, response)).unwrap();
        let mut reader = codec::Codec::<AuthRequest, T>::default();
        block_on(reader.read_response(&protocol, &mut Cursor::new(wire))).unwrap()
    }

    #[test]
    fn an_older_peer_reads_the_answer_of_a_newer_relay() {
        let host = PeerId::random();
        let newer = AuthResponse {
            status: AuthStatus::Ok,
            peer_id: Some(host),
            stun_port: Some(3478),
        };
        let before: Before = read_as(newer);
        let expected = Before {
            status: AuthStatus::Ok,
            peer_id: Some(host),
        };
        assert_eq!(before, expected);
    }

    #[test]
    fn a_newer_peer_reads_the_answer_of_an_older_relay() {
        let older = Before {
            status: AuthStatus::Ok,
            peer_id: None,
        };
        let read: AuthResponse = read_as(older);
        let expected = AuthResponse {
            status: AuthStatus::Ok,
            peer_id: None,
            stun_port: None,
        };
        assert_eq!(read, expected);
    }
}
