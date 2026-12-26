//! Faction membership snapshots, invitations and support ticket lists.

use super::{Error, checked, envelope};

/// Returns the original faction `value` after checking the title length.
///
/// # Errors
///
/// Rejects invalid text and titles outside three through fifteen UTF-16 code units.
pub(super) fn title(value: &str) -> Result<&str, Error> {
    let value = checked(value, 256)?;
    if !(3..=15).contains(&value.encode_utf16().count()) {
        return Err(Error::Field);
    }
    Ok(value)
}

/// Validates the faction tag `value` and returns it unchanged.
///
/// # Errors
///
/// Rejects invalid text and tags longer than four UTF-16 code units.
pub(super) fn tag_text(value: &str) -> Result<&str, Error> {
    let value = checked(value, 256)?;
    if value.encode_utf16().count() > 4 {
        return Err(Error::Field);
    }
    Ok(value)
}

/// Three names borrowed for `'a` identifying a faction invitation.
///
/// # Examples
///
/// ```
/// use protocol::social::{Invitation, Tag, faction};
/// let request = Invitation { title: "Green", host: "Host", recipient: "Guest" };
/// assert_eq!(request.accept()?.len(), request.invite()?.len() + 1);
/// let tag = Tag { text: "G", color: 0xff00ff00 };
/// let packet = faction(request.title, request.host, &[request.recipient], Some(tag))?;
/// assert_eq!(packet[2], 253);
/// # Ok::<(), protocol::login::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Invitation<'a> {
    /// Name of the existing group.
    pub title: &'a str,
    /// Inviting account.
    pub host: &'a str,
    /// Account invited to join.
    pub recipient: &'a str,
}

/// Validated notifications sent after the server authorizes a membership operation.
impl Invitation<'_> {
    /// Encodes the three shared fields for game packet `code`.
    ///
    /// # Errors
    ///
    /// Rejects invalid titles, blank names or names over 256 bytes.
    fn fields(&self, code: u16) -> Result<Vec<u8>, Error> {
        let mut w = envelope(code);
        w.utf(title(self.title)?)?;
        w.utf(checked(self.host, 256)?)?;
        w.utf(checked(self.recipient, 256)?)?;
        Ok(w.0)
    }

    /// Encodes the invitation for the selected recipient. See [Invitation].
    ///
    /// # Errors
    ///
    /// Rejects invalid titles and names.
    pub fn invite(&self) -> Result<Vec<u8>, Error> {
        self.fields(245)
    }

    /// Encodes the positive acceptance notification. See [Invitation].
    ///
    /// # Errors
    ///
    /// Rejects invalid titles and names.
    pub fn accept(&self) -> Result<Vec<u8>, Error> {
        let mut result = self.fields(246)?;
        result.push(1);
        Ok(result)
    }
}

/// Faction display tag borrowing its text for `'a`. See [Invitation].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Tag<'a> {
    /// One through four UTF-16 code units on the client.
    pub text: &'a str,
    /// Packed ABGR color in the reference format.
    pub color: u32,
}

/// Encodes a snapshot of faction `group` with its `owner` and optional `tag`.
///
/// Supply `members` in display order, excluding the owner. See [Invitation].
///
/// # Errors
///
/// Rejects invalid text, unrepresentable counts and snapshots beyond Ruzoid's
/// local 32 KiB envelope limit for groups and tickets.
pub fn faction(
    group: &str,
    owner: &str,
    members: &[&str],
    tag: Option<Tag<'_>>,
) -> Result<Vec<u8>, Error> {
    let count = i16::try_from(members.len()).map_err(|_| Error::Length)?;
    let mut w = envelope(253);
    w.utf(title(group)?)?;
    w.utf(checked(owner, 256)?)?;
    w.0.extend(count.to_be_bytes());
    for member in members {
        w.utf(checked(member, 256)?)?;
        if w.0.len() > 32768 {
            return Err(Error::Length);
        }
    }
    w.0.push(u8::from(tag.is_some()));
    if let Some(tag) = tag {
        w.utf(tag_text(tag.text)?)?;
        w.0.extend(tag.color.to_be_bytes());
    }
    if w.0.len() > 32768 {
        return Err(Error::Length);
    }
    Ok(w.0)
}

/// A persistent support ticket key. See [tickets].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TicketId(
    /// Positive database identifier, distinct from the creation sentinel.
    pub i32,
);

/// One unanswered ticket borrowing server-owned strings for `'a`. See [tickets].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Ticket<'a> {
    /// Persistent identifier assigned on creation.
    pub id: TicketId,
    /// Verified author account.
    pub author: &'a str,
    /// Original player message.
    pub text: &'a str,
    /// Whether staff have viewed the ticket.
    pub viewed: bool,
}

/// Encodes the authorized unanswered `items` in display order, including empty lists.
///
/// # Errors
///
/// Rejects nonpositive IDs, invalid names or text, unrepresentable counts
/// and lists beyond Ruzoid's 32 KiB group and ticket envelope limit.
///
/// # Examples
///
/// ```
/// use protocol::social::{Ticket, TicketId, tickets};
/// let ticket = Ticket { id: TicketId(1), author: "Guest", text: "Help", viewed: false };
/// assert_eq!(tickets(&[])?.len(), 7);
/// assert_eq!(tickets(&[ticket])?.len(), 26);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn tickets(items: &[Ticket<'_>]) -> Result<Vec<u8>, Error> {
    let mut w = envelope(257);
    w.int(i32::try_from(items.len()).map_err(|_| Error::Length)?);
    for item in items {
        if item.id.0 <= 0 {
            return Err(Error::Index);
        }
        w.utf(checked(item.author, 256)?)?;
        w.utf(checked(item.text, 2048)?)?;
        w.int(item.id.0);
        w.0.extend([u8::from(item.viewed), 0]);
        if w.0.len() > 32768 {
            return Err(Error::Length);
        }
    }
    Ok(w.0)
}

/// Encodes an offer from online `sender` to `destination` using a saved `item`.
///
/// The caller checks the active pair and root inventory ownership. The length
/// covers just the version-253 record, including any item-specific suffix.
///
/// # Errors
///
/// Rejects an invalid or repeated participant, a nonpositive instance ID,
/// a container or a record outside the supported 1–4096 byte range.
///
/// # Examples
///
/// ```
/// use protocol::{character::{Clothing, Definitions}, connected::OnlineId,
///     equipment::ItemId, social::trade_offer};
/// let mut defs = Definitions::default();
/// defs.register_plain("Paperclip", 3407, 10)?;
/// let item = Clothing::loot(ItemId(100), "Paperclip", &defs)?;
/// let offer = trade_offer(OnlineId(8), OnlineId(4), &item)?;
/// assert_eq!(&offer[11..], item.record());
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn trade_offer(
    sender: crate::connected::OnlineId,
    destination: crate::connected::OnlineId,
    item: &crate::character::Clothing,
) -> Result<Vec<u8>, Error> {
    let record = item.record();
    if sender == destination
        || ![sender, destination]
            .iter()
            .all(|id| (0..1024).contains(&id.0))
        || item.id().0 <= 0
        || item.is_bag()
        || item.carton_sprite().is_some()
        || !(1..=4096).contains(&record.len())
    {
        return Err(Error::Field);
    }
    let mut w = envelope(264);
    w.0.extend(sender.0.to_be_bytes());
    w.0.extend(destination.0.to_be_bytes());
    w.0.extend(
        i32::try_from(record.len())
            .map_err(|_| Error::Field)?
            .to_be_bytes(),
    );
    w.0.extend_from_slice(record);
    Ok(w.0)
}
