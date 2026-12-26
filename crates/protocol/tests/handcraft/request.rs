//! Source-derived ID 122 requests for exercising the one-input handcraft path.
//!
//! These are synthetic messages. Never record them as captured evidence.

/// Appends a length-prefixed UTF-8 `text` value to `bytes`.
///
/// # Panics
///
/// Requires a test string fitting a signed short.
fn utf(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend(i16::try_from(text.len()).unwrap().to_be_bytes());
    bytes.extend(text.as_bytes());
}

/// Appends one network-table field named `name` with value `tag` to `bytes`.
fn field(bytes: &mut Vec<u8>, name: &str, tag: u8) {
    bytes.push(1);
    utf(bytes, name);
    bytes.push(tag);
}

/// Builds an action with `reference`, full `recipe` key and inventory `item` for player four.
pub(super) fn request(reference: u8, recipe: &str, item: i32) -> Vec<u8> {
    let mut bytes = vec![0x86, 0, 122, reference, 1, 0, 0];
    utf(&mut bytes, "ISHandcraftAction");
    utf(&mut bytes, "");
    bytes.extend(10_i32.to_be_bytes());
    field(&mut bytes, "character", 8);
    bytes.extend([0, 4, 0]);
    field(&mut bytes, "craftRecipe", 25);
    utf(&mut bytes, recipe);
    field(&mut bytes, "containers", 26);
    bytes.extend(4_i32.to_be_bytes());
    bytes.extend([9, 7, 0, 0]);
    bytes.extend([9, 8, 0, 0, 0, 0, 0, 77]);
    bytes.extend([9, 4, 0, 0, 4, 176, 0, 0, 13, 72, 0, 0, 1, 0, 0]);
    bytes.extend([9, 9, 0, 0, 4, 176, 0, 0, 13, 72, 0, 0]);
    field(&mut bytes, "isoObject", 27);
    field(&mut bytes, "craftBench", 27);
    field(&mut bytes, "manualInputs", 4);
    bytes.extend(1_i32.to_be_bytes());
    bytes.push(2);
    bytes.extend(0.0_f64.to_be_bytes());
    bytes.push(26);
    let list = |bytes: &mut Vec<u8>| {
        bytes.extend(1_i32.to_be_bytes());
        bytes.extend([6, 7, 0, 0]);
        bytes.extend(item.to_be_bytes());
    };
    list(&mut bytes);
    field(&mut bytes, "items", 26);
    list(&mut bytes);
    field(&mut bytes, "recipeItem", 27);
    field(&mut bytes, "variableInputRatio", 2);
    bytes.extend(1.0_f64.to_be_bytes());
    field(&mut bytes, "eatPercentage", 2);
    bytes.extend(0.0_f64.to_be_bytes());
    bytes
}
