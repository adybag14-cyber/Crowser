//! Subresource Integrity. Check the complete decoded representation before
//! exposing a response, executing a script or applying a stylesheet.
use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD};
use sha2::{Digest, Sha256, Sha384, Sha512};

fn metadata(source: &str) -> impl Iterator<Item = (u16, &str)> {
    source.split_ascii_whitespace().filter_map(|word| {
        let (name, digest) = word.split_once('-')?;
        let strength = match name {
            "sha256" => 256,
            "sha384" => 384,
            "sha512" => 512,
            _ => return None,
        };
        Some((strength, digest.split('?').next().unwrap_or_default()))
    })
}

/// Author metadata can name several alternate digests. Only the strongest
/// supported algorithm participates, and opaque resources are ineligible.
pub(crate) fn matches(source: &str, bytes: &[u8], eligible: bool) -> bool {
    if source.is_empty() {
        return true;
    }
    if !eligible {
        return false;
    }
    let Some(strength) = metadata(source).map(|(rank, _)| rank).max() else {
        return true;
    };
    let expected = match strength {
        256 => STANDARD_NO_PAD.encode(Sha256::digest(bytes)),
        384 => STANDARD_NO_PAD.encode(Sha384::digest(bytes)),
        _ => STANDARD_NO_PAD.encode(Sha512::digest(bytes)),
    };
    metadata(source).any(|(rank, candidate)| {
        let stripped = candidate.trim_end_matches('=');
        rank == strength
            && candidate.len() - stripped.len() <= 2
            && stripped.len() == expected.len()
            && stripped
                .bytes()
                .map(|b| match b {
                    b'-' => b'+',
                    b'_' => b'/',
                    v => v,
                })
                .eq(expected.bytes())
    })
}
