//! Argon2 version 1.3 (RFC 9106). Lanes can be computed sequentially
//! within each slice because references to other lanes exclude that slice.
//! All words on the wire are little endian.

type Block = [u64; 128];
const IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];
const SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

fn add<const ARGON: bool>(a: u64, b: u64) -> u64 {
    let sum = a.wrapping_add(b);
    if ARGON {
        let product = u64::from(a as u32) * u64::from(b as u32);
        sum.wrapping_add(product << 1)
    } else {
        sum
    }
}

fn round<const ARGON: bool>(v: &mut [u64; 16], message: &[u64; 16], order: &[usize; 16]) {
    for (i, [a, b, c, d]) in [
        [0, 4, 8, 12],
        [1, 5, 9, 13],
        [2, 6, 10, 14],
        [3, 7, 11, 15],
        [0, 5, 10, 15],
        [1, 6, 11, 12],
        [2, 7, 8, 13],
        [3, 4, 9, 14],
    ]
    .into_iter()
    .enumerate()
    {
        for (j, r, s) in [(0, 32, 24), (1, 16, 63)] {
            v[a] = add::<ARGON>(v[a], v[b]).wrapping_add(message[order[2 * i + j]]);
            v[d] = (v[d] ^ v[a]).rotate_right(r);
            v[c] = add::<ARGON>(v[c], v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(s);
        }
    }
}

// Unkeyed BLAKE2b, RFC 7693. The digest length is part of the parameter block.
fn blake2b(data: &[u8], length: usize) -> Vec<u8> {
    let mut h = IV;
    h[0] ^= 0x01010000 | length as u64;
    let mut offset = 0;
    loop {
        let end = (offset + 128).min(data.len());
        let mut block = [0; 128];
        block[..end - offset].copy_from_slice(&data[offset..end]);
        let words = std::array::from_fn(|i| {
            u64::from_le_bytes(block[i * 8..i * 8 + 8].try_into().unwrap())
        });
        let mut v = [0; 16];
        v[..8].copy_from_slice(&h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= end as u64;
        if end == data.len() {
            v[14] = !v[14];
        }
        for i in 0..12 {
            round::<false>(&mut v, &words, &SIGMA[i % 10]);
        }
        for i in 0..8 {
            h[i] ^= v[i] ^ v[i + 8];
        }
        if end == data.len() {
            break;
        }
        offset = end;
    }
    h.into_iter()
        .flat_map(u64::to_le_bytes)
        .take(length)
        .collect()
}

// H' emits the low half of each intermediate digest and the entire final one.
fn expand(data: &[u8], length: usize) -> Vec<u8> {
    let mut input = (length as u32).to_le_bytes().to_vec();
    input.extend_from_slice(data);
    let mut result = Vec::with_capacity(length);
    while length - result.len() > 64 {
        input = blake2b(&input, 64);
        result.extend_from_slice(&input[..32]);
    }
    result.extend_from_slice(&blake2b(&input, length - result.len()));
    result
}

fn compress(x: &Block, y: &Block) -> Block {
    let mut r: Block = std::array::from_fn(|i| x[i] ^ y[i]);
    for row in r.chunks_exact_mut(16) {
        round::<true>(row.try_into().unwrap(), &[0; 16], &SIGMA[0]);
    }
    for col in 0..8 {
        let index = |i: usize| (i / 2) * 16 + 2 * col + i % 2;
        let mut v = std::array::from_fn(|i| r[index(i)]);
        round::<true>(&mut v, &[0; 16], &SIGMA[0]);
        for (i, n) in v.into_iter().enumerate() {
            r[index(i)] = n;
        }
    }
    for i in 0..128 {
        r[i] ^= x[i] ^ y[i];
    }
    r
}

pub(super) struct Config {
    pub kind: u32,
    pub memory: u32,
    pub passes: u32,
    pub lanes: u32,
}

impl Config {
    pub(super) fn derive(&self, inputs: [&[u8]; 4], length: usize) -> Option<Vec<u8>> {
        let Self {
            kind,
            memory,
            passes,
            lanes,
        } = *self;
        if !(1..=0xffffff).contains(&lanes)
            || memory < 8 * lanes
            || passes == 0
            || length < 4
            || inputs[1].len() < 8
        {
            return None;
        }
        // The synchronous page thread must bound both allocation and work
        // before consuming any attacker-controlled memory or pass count.
        if memory > 256 * 1024 || u64::from(memory) * u64::from(passes) > 1024 * 1024 {
            return None;
        }
        let mut header = Vec::new();
        for word in [
            lanes,
            u32::try_from(length).ok()?,
            memory,
            passes,
            0x13,
            kind,
        ] {
            header.extend_from_slice(&word.to_le_bytes());
        }
        for bytes in inputs {
            header.extend_from_slice(&u32::try_from(bytes.len()).ok()?.to_le_bytes());
            header.extend_from_slice(bytes);
        }
        let mut seed = blake2b(&header, 64);
        header.fill(0);
        let lanes = lanes as usize;
        let segment = memory as usize / (4 * lanes);
        let width = segment * 4;
        let blocks = width * lanes;
        let mut matrix: Vec<Block> = Vec::new();
        matrix.try_reserve_exact(blocks).ok()?;
        matrix.resize(blocks, [0; 128]);
        for lane in 0..lanes {
            for j in 0..2 {
                seed.truncate(64);
                seed.extend_from_slice(&(j as u32).to_le_bytes());
                seed.extend_from_slice(&(lane as u32).to_le_bytes());
                let bytes = expand(&seed, 1024);
                matrix[lane * width + j] = std::array::from_fn(|i| {
                    u64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap())
                });
            }
        }
        seed.fill(0);
        for pass in 0..passes {
            for slice in 0..4 {
                let independent = kind == 1 || kind == 2 && pass == 0 && slice < 2;
                let first = pass == 0 && slice == 0;
                for lane in 0..lanes {
                    let mut address = [0; 128];
                    let mut input = [0; 128];
                    input[..6].copy_from_slice(&[
                        pass as u64,
                        lane as u64,
                        slice as u64,
                        blocks as u64,
                        passes as u64,
                        kind as u64,
                    ]);
                    let start = if first { 2 } else { 0 };
                    for i in start..segment {
                        let col = slice * segment + i;
                        let prev = lane * width + (col + width - 1) % width;
                        let pseudo = if independent {
                            if i == start || i % 128 == 0 {
                                input[6] += 1;
                                address = compress(&[0; 128], &compress(&[0; 128], &input));
                            }
                            address[i % 128]
                        } else {
                            matrix[prev][0]
                        };
                        let other = if first {
                            lane
                        } else {
                            (pseudo >> 32) as usize % lanes
                        };
                        // RFC 9106 §3.4.2. Exclude the preceding block in the
                        // same lane and the unfinished slice in another lane.
                        let completed = if pass == 0 {
                            slice * segment
                        } else {
                            width - segment
                        };
                        let area = if other == lane {
                            completed + i - 1
                        } else {
                            completed - usize::from(i == 0)
                        };
                        let j = u64::from(pseudo as u32);
                        let distance = ((area as u64 * (j * j >> 32)) >> 32) as usize;
                        let origin = if pass == 0 { 0 } else { (slice + 1) * segment };
                        let reference = other * width + (origin + area - 1 - distance) % width;
                        let result = compress(&matrix[prev], &matrix[reference]);
                        for (word, value) in matrix[lane * width + col].iter_mut().zip(result) {
                            *word ^= value;
                        }
                    }
                }
            }
        }
        let mut tag = [0u64; 128];
        for lane in matrix.chunks_exact(width) {
            for (word, value) in tag.iter_mut().zip(&lane[width - 1]) {
                *word ^= value;
            }
        }
        matrix.fill([0; 128]);
        let final_block: Vec<_> = tag.into_iter().flat_map(u64::to_le_bytes).collect();
        Some(expand(&final_block, length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rfc9106() {
        let inputs: [&[u8]; 4] = [&[1; 32], &[2; 16], &[3; 8], &[4; 12]];
        for (kind, expected) in [
            "512b391b6f1162975371d30919734294f868e3be3984f3c1a13a4db9fabe4acb",
            "c814d9d1dc7f37aa13f0d77f2494bda1c8de6b016dd388d29952a4c4672b6ce8",
            "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659",
        ]
        .iter()
        .enumerate()
        {
            let cfg = Config {
                kind: kind as u32,
                memory: 32,
                passes: 3,
                lanes: 4,
            };
            let actual = cfg.derive(inputs, 32).unwrap();
            let bytes: Vec<_> = expected
                .as_bytes()
                .chunks_exact(2)
                .map(|v| u8::from_str_radix(std::str::from_utf8(v).unwrap(), 16).unwrap())
                .collect();
            assert_eq!(actual, bytes);
        }
    }
}
