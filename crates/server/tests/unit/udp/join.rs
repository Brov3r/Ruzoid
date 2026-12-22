//! Inventory authorization at editor submission.
use super::*;
use crate::{bootstrap, settings::Settings};
use rusqlite::Connection;

/// Keeps the registered schoolbag out of both ordinary and forged outfits.
///
/// # Errors
///
/// Propagates world setup, character generation and structural decoding failures.
///
/// # Panics
///
/// Fails if the server grants a bag automatically or through a forged editor request.
#[test]
fn schoolbag_is_not_an_editor_garment() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let content = bootstrap::prepare(&Settings::default(), &db)?.content;
    let mut body = include_bytes!("../../../../protocol/tests/fixtures/create-player.bin").to_vec();
    let (_, bytes) = create(&body, &content)?;
    let inventory = character::Inventory::from_character(&bytes, &content.definitions)?;
    assert_eq!(inventory.ids().count(), 5);
    assert!(!inventory.items().iter().any(character::Clothing::is_bag));

    let belt = b"base:belt\x00\x05Belt2";
    let start = body
        .windows(belt.len())
        .position(|pair| pair == belt)
        .unwrap();
    body.splice(
        start..start + belt.len(),
        b"base:back\x00\x0dBag_Schoolbag".iter().copied(),
    );
    let item = &CreatePlayer::decode(&body)?.worn[0];
    assert_eq!((item.kind, item.location), ("Bag_Schoolbag", "base:back"));
    assert!(matches!(
        create(&body, &content),
        Err(SessionError::Unexpected)
    ));
    Ok(())
}
