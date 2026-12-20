//! The relay's ports besides the room's, each asked on loopback as a peer
//! asks it: STUN, and the WebSocket a page comes in over; the first
//! reservation of a relay that has just started; and the lines over which it
//! introduces two peers. One binary, so that a change of the relay links its
//! tests once.

mod line;
mod reservation;
mod stun;
mod websocket;
