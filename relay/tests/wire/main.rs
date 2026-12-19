//! The relay's ports besides the room's, each asked on loopback as a peer
//! asks it: STUN, and the WebSocket a page comes in over; and the first
//! reservation of a relay that has just started. One binary, so that a
//! change of the relay links its tests once.

mod reservation;
mod stun;
mod websocket;
