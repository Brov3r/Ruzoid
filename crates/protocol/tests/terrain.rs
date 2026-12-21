//! Capture-based boundaries for initial terrain and loading completion.
mod coverage;

use protocol::terrain::Request;

/// Each known message requires an exact body and produces its observed reply.
///
/// # Panics
///
/// Fails on an incorrect field, truncated body, oversized body or response.
#[test]
fn terrain_and_completion() {
    let cases: [(&[u8], Option<&[u8]>); 3] = [
        (include_bytes!("fixtures/regions-full.bin"), None),
        (
            include_bytes!("fixtures/zip-one.bin"),
            Some(include_bytes!("fixtures/zip-current.bin")),
        ),
        (
            include_bytes!("fixtures/queue-done.bin"),
            Some(include_bytes!("fixtures/queue-done-reply.bin")),
        ),
    ];
    for (body, reply) in cases {
        let request = Request::decode(body).unwrap();
        assert_eq!(request.reply().as_deref(), reply);
        coverage::record(body);
        if let Some(bytes) = reply {
            coverage::record(bytes);
        }
        for n in 0..body.len() {
            assert!(Request::decode(&body[..n]).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Request::decode(&extra).is_err());
    }
    let mut huge = include_bytes!("fixtures/zip-one.bin").to_vec();
    huge[3..7].copy_from_slice(&257i32.to_be_bytes());
    huge.resize(7 + 257 * 20, 0);
    assert!(Request::decode(&huge).is_err());
}
