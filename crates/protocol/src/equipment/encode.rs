//! Inventory and action envelope construction from checked fields.

use super::*;

/// Returns the appropriate sender for the character reference `actor`.
fn source(actor: Actor) -> Source {
    match actor {
        Actor::Primary => Source::Client,
        Actor::Online(_) => Source::Server,
    }
}

/// Appends a connection reference for `actor` to `out`.
fn player(out: &mut Vec<u8>, actor: Actor) {
    let id = match actor {
        Actor::Primary => 0,
        Actor::Online(id) => id.0,
    };
    out.extend(id.to_be_bytes());
}

/// Appends borrowed `data` to `out` within the message budget.
///
/// # Errors
///
/// Rejects a payload that would exceed 16 KiB before copying it.
fn append(out: &mut Vec<u8>, data: &[u8]) -> Result<(), Error> {
    if data.len() > LIMIT.saturating_sub(out.len()) {
        return Err(Error::Length);
    }
    out.extend_from_slice(data);
    Ok(())
}

/// Appends UTF `value` with its byte count to `out`.
///
/// # Errors
///
/// Rejects excessive string or message lengths.
fn text(out: &mut Vec<u8>, value: &str) -> Result<(), Error> {
    let n = i16::try_from(value.len()).map_err(|_| Error::Length)?;
    out.extend(n.to_be_bytes());
    append(out, value.as_bytes())
}

/// Writes a square at `tile` to `out` in X, Y, floor order.
///
/// # Errors
///
/// Rejects floors outside the signed byte range before writing.
fn square(out: &mut Vec<u8>, tile: [i32; 3]) -> Result<(), Error> {
    let [x, y, z] = tile;
    let floor = i8::try_from(z).map_err(|_| Error::Field)?;
    out.extend(x.to_be_bytes());
    out.extend(y.to_be_bytes());
    out.extend(floor.to_be_bytes());
    Ok(())
}

/// Appends a container reference for `target` to `out`.
///
/// # Errors
///
/// Returns an error when the floor cannot be represented.
fn container(out: &mut Vec<u8>, target: Container) -> Result<(), Error> {
    match target {
        Container::Inventory(id) => {
            out.push(7);
            player(out, id);
        }
        Container::Object {
            square: tile,
            object,
            index,
        } => {
            out.push(4);
            square(out, tile)?;
            out.extend(object.to_be_bytes());
            out.extend(index.to_be_bytes());
        }
        Container::Body {
            square: tile,
            index,
        } => {
            out.push(1);
            square(out, tile)?;
            out.extend(index.to_be_bytes());
        }
        Container::Floor(tile) => {
            out.push(9);
            square(out, tile)?;
            out.push(0);
        }
    }
    Ok(())
}

/// Appends `item` and its checked size to `out`.
///
/// # Errors
///
/// Rejects fields beyond the item or envelope budget.
fn sized_item(out: &mut Vec<u8>, item: Item<'_>) -> Result<(), Error> {
    if item.fields.len() > 4096 - 7 {
        return Err(Error::Length);
    }
    let n = i32::try_from(7 + item.fields.len()).map_err(|_| Error::Length)?;
    out.extend(n.to_be_bytes());
    out.extend(item.registry.to_be_bytes());
    out.push(255);
    out.extend(item.id.0.to_be_bytes());
    append(out, item.fields)
}

/// Appends a verified list size `count` to `out`.
///
/// # Errors
///
/// Rejects empty or excessive layer lists.
fn list(out: &mut Vec<u8>, count: usize) -> Result<(), Error> {
    if !(1..=LIST_LIMIT).contains(&count) {
        return Err(Error::Length);
    }
    out.push(u8::try_from(count).map_err(|_| Error::Length)?);
    Ok(())
}

/// Constructs complete messages without any transport or session state.
impl Packet<'_> {
    /// Builds a complete game envelope from the supplied fields.
    ///
    /// The packet variant and character reference determine the direction.
    /// Final validation applies the same checks to hand-built and decoded
    /// packets, including opaque fields' framing. See the [module example](crate::equipment).
    ///
    /// # Errors
    ///
    /// Returns no partial body on an invalid field, inconsistent identity or
    /// state, unsupported variant, or excessive count, length or nesting.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut out = vec![0x86, 0];
        let sender = match self {
            Self::HumanVisual { actor, visual } => {
                out.push(16);
                player(&mut out, *actor);
                append(&mut out, visual)?;
                source(*actor)
            }
            Self::Clothing { actor, items } => {
                out.push(17);
                player(&mut out, *actor);
                list(&mut out, items.len())?;
                for garment in items {
                    out.extend(garment.id.0.to_be_bytes());
                    text(&mut out, garment.kind)?;
                    text(&mut out, garment.location)?;
                    out.extend(garment.texture.to_be_bytes());
                    out.extend(garment.base.to_be_bytes());
                    out.extend_from_slice(garment.tint.map(f32::to_be_bytes).as_flattened());
                    out.push(0);
                }
                source(*actor)
            }
            Self::Visuals {
                actor,
                layers,
                weapon,
            } => {
                out.push(18);
                player(&mut out, *actor);
                list(&mut out, layers.len())?;
                append(&mut out, layers.as_flattened())?;
                out.push(u8::from(weapon.is_some()));
                if let Some((id, blood)) = weapon {
                    out.extend(id.0.to_be_bytes());
                    out.extend(blood.to_be_bytes());
                }
                source(*actor)
            }
            Self::EquipRequest { assigned, primary } => {
                out.push(19);
                out.extend(if *assigned { 0_i16 } else { -1 }.to_be_bytes());
                out.extend(primary.map_or(-1, |id| id.0).to_be_bytes());
                out.extend((-1_i32).to_be_bytes());
                Source::Client
            }
            Self::Equip {
                player: id,
                primary,
            } => {
                let Some(item) = primary else {
                    return Ok(empty_hands(*id)?.to_vec());
                };
                out.push(19);
                player(&mut out, Actor::Online(*id));
                out.push(1);
                sized_item(&mut out, *item)?;
                out.extend([0, 0]);
                Source::Server
            }
            Self::Transfer {
                action,
                phase,
                actor,
                item,
                from,
                to,
            } => {
                let state = match phase {
                    Phase::Request => 1,
                    Phase::Accepted(_) => 2,
                    Phase::Done(_) => 3,
                };
                out.extend([120, action.0, state]);
                player(&mut out, *actor);
                out.extend(1_i32.to_be_bytes());
                out.extend(item.0.to_be_bytes());
                container(&mut out, *from)?;
                container(&mut out, *to)?;
                match phase {
                    Phase::Request => out.push(0),
                    Phase::Accepted(n) | Phase::Done(n) => {
                        out.push(4);
                        out.extend(n.to_be_bytes());
                    }
                }
                source(*actor)
            }
            Self::Cancel(action) => {
                out.extend([121, action.0, 0, 0, 0]);
                Source::Client
            }
            Self::TimedRequest {
                action,
                kind,
                name,
                arguments,
            } => {
                out.extend([122, action.0, 1, 0, 0]);
                text(&mut out, kind)?;
                text(&mut out, name)?;
                append(&mut out, arguments)?;
                Source::Client
            }
            Self::TimedResult {
                action,
                player: id,
                duration,
            } => {
                out.extend([122, action.0, if duration.is_some() { 2 } else { 3 }]);
                player(&mut out, Actor::Online(*id));
                if let Some(n) = duration {
                    out.extend(n.to_be_bytes());
                }
                Source::Server
            }
            Self::Add { target, groups } => {
                out.push(125);
                container(&mut out, *target)?;
                if groups.len() > LIST_LIMIT {
                    return Err(Error::Length);
                }
                out.extend(
                    i16::try_from(groups.len())
                        .map_err(|_| Error::Length)?
                        .to_be_bytes(),
                );
                for group in groups {
                    out.extend(if group.second.is_some() { 2_i32 } else { 1 }.to_be_bytes());
                    sized_item(&mut out, group.item)?;
                    if let Some(id) = group.second {
                        out.extend(id.0.to_be_bytes());
                    }
                }
                Source::Server
            }
            Self::Remove { target, item } => {
                out.push(126);
                container(&mut out, *target)?;
                out.extend(1_i16.to_be_bytes());
                out.extend(item.0.to_be_bytes());
                Source::Server
            }
            Self::ItemFields {
                actor,
                item,
                fields,
            } => {
                out.push(149);
                player(&mut out, *actor);
                container(&mut out, Container::Inventory(*actor))?;
                out.extend(item.0.to_be_bytes());
                append(&mut out, fields)?;
                source(*actor)
            }
        };
        // Slot zero and OnlineID zero share bytes. Compare the typed result
        // too, so a client inventory cannot be used in a server notification.
        if Packet::decode(&out, sender)? != *self {
            return Err(Error::Field);
        }
        Ok(out)
    }
}
