//! Wire codecs for Project Zomboid Build 42.23.0.
//!
//! [`raknet::Datagram`] handles UDP payloads from the two no-Steam joins.
//! [`raknet::Control`] handles a complete control message after deframing
//! and reassembly. These codecs perform no I/O and keep no session state.
//!
//! # Examples
//!
//! A transport can validate a probe before constructing a reply with its own
//! stable server identifier.
//!
//! ```
//! use protocol::raknet::{DecodeError, OpenConnectionReply1, OpenConnectionRequest1, ServerGuid};
//!
//! fn reply(payload: &[u8], server_guid: ServerGuid) -> Result<[u8; OpenConnectionReply1::LEN], DecodeError> {
//!     OpenConnectionRequest1::decode(payload)?;
//!     Ok(OpenConnectionReply1 { server_guid }.encode())
//! }
//!
//! let guid = ServerGuid(*b"example!");
//! let datagram = reply(&OpenConnectionRequest1.encode(), guid)?;
//! assert_eq!(OpenConnectionReply1::decode(&datagram)?.server_guid, guid);
//! # Ok::<(), DecodeError>(())
//! ```

pub mod character;
pub mod climate;
pub mod connect;
pub mod connected;
pub mod construction;
pub mod cooperative;
pub mod create;
pub mod environment;
pub mod equipment;
pub mod fluids;
pub mod loading;
pub mod login;
pub mod movement;
pub mod objects;
pub mod profile;
pub mod raknet;
pub mod reference;
pub mod services;
pub mod social;
pub mod state;
pub mod symbols;
pub mod terrain;
pub mod vehicles;
pub mod vitals;
pub mod welcome;
pub mod world;
