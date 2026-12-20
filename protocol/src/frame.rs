//! A frame on a stream: a length of four bytes and that much cbor. Each
//! stream that carries frames has its own maximum, which neither side writes
//! or reads past.

use std::io;

use futures::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use serde::Serialize;
use serde::de::DeserializeOwned;

fn encode(msg: &impl Serialize, maximum: u64) -> io::Result<Vec<u8>> {
    let bytes = cbor4ii::serde::to_vec(Vec::new(), msg).map_err(io::Error::other)?;
    if bytes.len() as u64 > maximum {
        return Err(io::Error::other("the frame is too large to write"));
    }
    Ok(bytes)
}

/// Writes `msg` as one frame, unless it takes more than `maximum` bytes.
pub async fn write(
    io: &mut (impl AsyncWrite + Unpin),
    msg: &impl Serialize,
    maximum: u64,
) -> io::Result<()> {
    let bytes = encode(msg, maximum)?;
    io.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    io.write_all(&bytes).await?;
    io.flush().await
}

/// The next frame, or why there is none: the stream ended, the frame is
/// larger than `maximum`, or what came is no frame.
pub async fn read<T: DeserializeOwned>(
    io: &mut (impl AsyncRead + Unpin),
    maximum: u64,
) -> io::Result<T> {
    let mut len = [0; 4];
    io.read_exact(&mut len).await?;
    let len = u64::from(u32::from_be_bytes(len));
    if len > maximum {
        return Err(io::Error::other("the frame is too large to read"));
    }
    let mut bytes = vec![0; len as usize];
    io.read_exact(&mut bytes).await?;
    cbor4ii::serde::from_slice(&bytes).map_err(io::Error::other)
}
