//! Additional authenticated ciphers. Neither decryption path releases
//! plaintext to JS until the complete authentication tag has been checked.
use super::{Result, constant_time_eq, operation};

fn quarter_round(x: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    for (r, s) in [(16, 12), (8, 7)] {
        x[a] = x[a].wrapping_add(x[b]);
        x[d] = (x[d] ^ x[a]).rotate_left(r);
        x[c] = x[c].wrapping_add(x[d]);
        x[b] = (x[b] ^ x[c]).rotate_left(s);
    }
}

fn chacha_block(key: &[u8; 32], nonce: &[u8; 12], counter: u32) -> [u8; 64] {
    let mut state = [0u32; 16];
    state[..4].copy_from_slice(&[0x61707865, 0x3320646e, 0x79622d32, 0x6b206574]);
    for (dest, src) in state[4..12].iter_mut().zip(key.as_chunks::<4>().0) {
        *dest = u32::from_le_bytes(*src);
    }
    state[12] = counter;
    for (dest, src) in state[13..].iter_mut().zip(nonce.as_chunks::<4>().0) {
        *dest = u32::from_le_bytes(*src);
    }
    let mut x = state;
    for _ in 0..10 {
        for i in 0..4 {
            quarter_round(&mut x, i, i + 4, i + 8, i + 12);
        }
        for i in 0..4 {
            quarter_round(
                &mut x,
                i,
                4 + (i + 1) % 4,
                8 + (i + 2) % 4,
                12 + (i + 3) % 4,
            );
        }
    }
    let mut bytes = [0u8; 64];
    for ((word, init), dst) in x.iter().zip(state).zip(bytes.as_chunks_mut::<4>().0) {
        *dst = word.wrapping_add(init).to_le_bytes();
    }
    bytes
}

// RFC 8439 section 2.8. Both inputs are padded independently, so every
// polynomial coefficient has its high bit at 128, including the lengths.
fn poly1305(key: &[u8; 64], aad: &[u8], ciphertext: &[u8]) -> [u8; 16] {
    const MASK: u64 = (1 << 26) - 1;
    let clamped =
        u128::from_le_bytes(*key.first_chunk().unwrap()) & 0x0ffffffc0ffffffc0ffffffc0fffffffu128;
    let r: [u64; 5] = std::array::from_fn(|i| ((clamped >> (i * 26)) as u64) & MASK);
    let mut h = [0u64; 5];
    let lengths = ((aad.len() as u128) | ((ciphertext.len() as u128) << 64)).to_le_bytes();
    for block in aad
        .chunks(16)
        .chain(ciphertext.chunks(16))
        .chain([lengths.as_slice()])
    {
        let mut bytes = [0; 16];
        bytes[..block.len()].copy_from_slice(block);
        let n = u128::from_le_bytes(bytes);
        for (i, v) in h.iter_mut().enumerate() {
            *v += ((n >> (26 * i)) as u64) & MASK;
        }
        h[4] += 1 << 24;
        // Base 2^26. Fold terms of degree >= 5 with 2^130 = 5 mod p.
        let mut product = [0u64; 5];
        for i in 0..5 {
            for j in 0..5 {
                product[(i + j) % 5] += h[i] * r[j] * if i + j >= 5 { 5 } else { 1 };
            }
        }
        for i in 0..4 {
            product[i + 1] += product[i] >> 26;
            h[i] = product[i] & MASK;
        }
        h[4] = product[4] & MASK;
        h[0] += 5 * (product[4] >> 26);
    }
    // Normalize, then select h-p if h+5 overflows the 130-bit field.
    for _ in 0..2 {
        for i in 0..4 {
            h[i + 1] += h[i] >> 26;
            h[i] &= MASK;
        }
        h[0] += 5 * (h[4] >> 26);
        h[4] &= MASK;
    }
    let mut carry = 5;
    for v in h {
        carry = (v + carry) >> 26;
    }
    let mut low = 0u128;
    for (i, v) in h.iter().enumerate() {
        low |= (*v as u128) << (26 * i);
    }
    let pad = u128::from_le_bytes(key[16..32].try_into().unwrap());
    low.wrapping_add((carry * 5) as u128)
        .wrapping_add(pad)
        .to_le_bytes()
}

pub(super) fn chacha(
    key: &[u8],
    iv: &[u8],
    aad: &[u8],
    data: &[u8],
    encrypt: bool,
) -> Result<Vec<u8>> {
    let key = key
        .try_into()
        .map_err(|_| operation("invalid ChaCha20 key"))?;
    let nonce = iv
        .try_into()
        .map_err(|_| operation("expected a 12-byte nonce"))?;
    let mac_key = chacha_block(key, nonce, 0);
    let msg = if encrypt {
        data
    } else {
        let (ct, tag) = data
            .split_at_checked(
                data.len()
                    .checked_sub(16)
                    .ok_or_else(|| operation("missing tag"))?,
            )
            .unwrap();
        if !constant_time_eq(&poly1305(&mac_key, aad, ct), tag) {
            return Err(operation("authentication failed"));
        }
        ct
    };
    if msg.len().div_ceil(64) > u32::MAX as usize {
        return Err(operation("ChaCha20 message too long"));
    }
    let mut out = msg.to_vec();
    for (i, chunk) in out.chunks_mut(64).enumerate() {
        for (b, k) in chunk.iter_mut().zip(chacha_block(key, nonce, i as u32 + 1)) {
            *b ^= k;
        }
    }
    if encrypt {
        out.extend_from_slice(&poly1305(&mac_key, aad, &out));
    }
    Ok(out)
}

fn double(x: u128) -> u128 {
    (x << 1) ^ (0x87 & 0u128.wrapping_sub(x >> 127))
}
fn pad(tail: &[u8]) -> u128 {
    let mut block = [0; 16];
    block[..tail.len()].copy_from_slice(tail);
    block[tail.len()] = 0x80;
    u128::from_be_bytes(block)
}

// RFC 7253 sections 4.1-4.3. Offsets are big-endian field elements.
pub(super) fn ocb<C>(
    key: &[u8],
    iv: &[u8],
    aad: &[u8],
    data: &[u8],
    tag_len: usize,
    encrypt: bool,
) -> Result<Vec<u8>>
where
    C: cipher::BlockEncrypt
        + cipher::BlockDecrypt
        + cipher::KeyInit
        + cipher::BlockSizeUser<BlockSize = cipher::consts::U16>,
{
    if iv.len() > 15 || !matches!(tag_len, 8 | 12 | 16) {
        return Err(operation("invalid OCB nonce or tag length"));
    }
    let aes = C::new_from_slice(key).map_err(|_| operation("invalid AES key"))?;
    let enc = |value: u128| {
        let mut block = value.to_be_bytes().into();
        aes.encrypt_block(&mut block);
        u128::from_be_bytes(block.into())
    };
    let star = enc(0);
    let dollar = double(star);
    let mut l = [0; usize::BITS as usize];
    l[0] = double(dollar);
    for i in 1..l.len() {
        l[i] = double(l[i - 1]);
    }
    let (blocks, tail) = aad.as_chunks::<16>();
    let mut offset = 0;
    let mut hash = 0;
    for (i, block) in blocks.iter().enumerate() {
        offset ^= l[(i + 1).trailing_zeros() as usize];
        hash ^= enc(u128::from_be_bytes(*block) ^ offset);
    }
    if !tail.is_empty() {
        hash ^= enc(pad(tail) ^ offset ^ star);
    }
    let mut nonce = [0u8; 16];
    nonce[0] = ((tag_len * 8 % 128) << 1) as u8;
    nonce[15 - iv.len()] |= 1;
    nonce[16 - iv.len()..].copy_from_slice(iv);
    let bottom = nonce[15] & 63;
    nonce[15] &= 0xc0;
    let top = enc(u128::from_be_bytes(nonce));
    offset = top << bottom;
    if bottom != 0 {
        offset |= (top ^ (top << 8)) >> (128 - bottom);
    }
    let (msg, tag) = if encrypt {
        (data, &[][..])
    } else {
        data.split_at(
            data.len()
                .checked_sub(tag_len)
                .ok_or_else(|| operation("missing OCB tag"))?,
        )
    };
    let mut checksum = 0;
    let mut out = Vec::with_capacity(data.len() + tag_len);
    let (blocks, tail) = msg.as_chunks::<16>();
    for (i, block) in blocks.iter().enumerate() {
        offset ^= l[(i + 1).trailing_zeros() as usize];
        let input = u128::from_be_bytes(*block);
        let result = if encrypt {
            enc(input ^ offset)
        } else {
            let mut b = (input ^ offset).to_be_bytes().into();
            aes.decrypt_block(&mut b);
            u128::from_be_bytes(b.into())
        } ^ offset;
        checksum ^= if encrypt { input } else { result };
        out.extend_from_slice(&result.to_be_bytes());
    }
    if !tail.is_empty() {
        offset ^= star;
        let start = out.len();
        out.extend(
            tail.iter()
                .zip(enc(offset).to_be_bytes())
                .map(|(&x, k)| x ^ k),
        );
        checksum ^= pad(if encrypt { tail } else { &out[start..] });
    }
    let full_tag = (enc(checksum ^ offset ^ dollar) ^ hash).to_be_bytes();
    if encrypt {
        out.extend_from_slice(&full_tag[..tag_len]);
    } else if !constant_time_eq(tag, &full_tag[..tag_len]) {
        return Err(operation("authentication failed"));
    }
    Ok(out)
}
