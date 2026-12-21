//! Reliable unordered game admission failures.
use super::{Error, VERSION, take};

/// A client-localized reason in one AccessDenied envelope.
///
/// # Examples
///
/// ```
/// use protocol::login::{AccessDenied, Error};
/// let bytes=AccessDenied::ServerFull.encode()?;
/// assert_eq!(AccessDenied::decode(&bytes)?,AccessDenied::ServerFull);
/// # Ok::<(), Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessDenied {
    /// Invalid account name or case mismatch.
    InvalidUsername,
    /// Non-ASCII names are disabled.
    NonAsciiCharacters,
    /// A password is required.
    UserPasswordRequired,
    /// Credential mismatch.
    InvalidUsernamePassword,
    /// Unsupported or mismatched login method.
    WrongAuthenticationMethod,
    /// Login is prohibited without a public reason.
    Banned,
    /// Registration is disabled for this unknown account.
    UnknownUsername,
    /// The account is already reserved by another session.
    AlreadyConnected,
    /// Player capacity reached.
    ServerFull,
    /// Registration quota exhausted.
    MaxAccountsReached,
    /// Connection latency exceeds the configured maximum.
    Ping,
    /// The admission queue cannot accept more work.
    Busy,
    /// Generic refusal without further information.
    Denied,
    /// Client supplied a different build.
    Version(
        /// Client version displayed alongside the target version.
        String,
    ),
    /// Login is prohibited with an operator-provided reason.
    BannedReason(
        /// Public explanation, with no localization delimiters.
        String,
    ),
}

/// Checks a localization `argument` with byte limit `max`.
///
/// # Errors
///
/// Rejects empty, multiline or nested arguments before reflecting text to a peer.
fn argument(argument: &str, max: usize) -> Result<&str, Error> {
    if argument.trim().is_empty()
        || argument.len() > max
        || argument.contains('#')
        || argument.chars().any(char::is_control)
    {
        return Err(Error::Field);
    }
    Ok(argument)
}

/// Conversion between localized errors and complete [AccessDenied] bodies.
impl AccessDenied {
    /// Encodes this reason for reliable unordered delivery.
    ///
    /// # Errors
    ///
    /// Rejects invalid localization arguments. Client versions are limited to
    /// 32 bytes and public ban reasons to 256 bytes.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let reason = match self {
            Self::InvalidUsername => "InvalidUsername".to_owned(),
            Self::NonAsciiCharacters => "NonAsciiCharacters".to_owned(),
            Self::UserPasswordRequired => "UserPasswordRequired".to_owned(),
            Self::InvalidUsernamePassword => "InvalidUsernamePassword".to_owned(),
            Self::WrongAuthenticationMethod => "WrongAuthenticationMethod".to_owned(),
            Self::Banned => "Banned".to_owned(),
            Self::UnknownUsername => "UnknownUsername".to_owned(),
            Self::AlreadyConnected => "AlreadyConnected".to_owned(),
            Self::ServerFull => "ServerFull".to_owned(),
            Self::MaxAccountsReached => "MaxAccountsReached".to_owned(),
            Self::Ping => "Ping".to_owned(),
            Self::Busy => "Server is too busy.".to_owned(),
            Self::Denied => "AccessDenied".to_owned(),
            Self::Version(client) => format!(
                "ClientVersionMismatch##{}##{VERSION}",
                argument(client, 32)?
            ),
            Self::BannedReason(reason) => format!("BannedReason##{}", argument(reason, 256)?),
        };
        let mut bytes = vec![0x86, 0, 0x66];
        bytes.extend(
            i16::try_from(reason.len())
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        bytes.extend(reason.as_bytes());
        Ok(bytes)
    }

    /// Reads a complete game `body` and returns its recognized denial reason.
    ///
    /// # Errors
    ///
    /// Rejects wrong ordinals, invalid lengths or text, unknown keys and malformed arguments.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut fields = body.strip_prefix(&[0x86, 0, 0x66]).ok_or(Error::Message)?;
        let len =
            usize::try_from(i16::from_be_bytes(take(&mut fields)?)).map_err(|_| Error::Length)?;
        if len != fields.len() {
            return Err(Error::Length);
        }
        let text = str::from_utf8(fields).map_err(|_| Error::Field)?;
        match text {
            "InvalidUsername" => Ok(Self::InvalidUsername),
            "NonAsciiCharacters" => Ok(Self::NonAsciiCharacters),
            "UserPasswordRequired" => Ok(Self::UserPasswordRequired),
            "InvalidUsernamePassword" => Ok(Self::InvalidUsernamePassword),
            "WrongAuthenticationMethod" => Ok(Self::WrongAuthenticationMethod),
            "Banned" => Ok(Self::Banned),
            "UnknownUsername" => Ok(Self::UnknownUsername),
            "AlreadyConnected" => Ok(Self::AlreadyConnected),
            "ServerFull" => Ok(Self::ServerFull),
            "MaxAccountsReached" => Ok(Self::MaxAccountsReached),
            "Ping" => Ok(Self::Ping),
            "Server is too busy." => Ok(Self::Busy),
            "AccessDenied" => Ok(Self::Denied),
            _ if let Some(reason) = text.strip_prefix("BannedReason##") => {
                Ok(Self::BannedReason(argument(reason, 256)?.to_owned()))
            }
            _ if let Some(pair) = text.strip_prefix("ClientVersionMismatch##") => {
                let (client, server) = pair.split_once("##").ok_or(Error::Field)?;
                if server != VERSION {
                    return Err(Error::Version);
                }
                Ok(Self::Version(argument(client, 32)?.to_owned()))
            }
            _ => Err(Error::Field),
        }
    }
}
