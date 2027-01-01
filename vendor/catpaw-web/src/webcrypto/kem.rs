//! FIPS 203, Algorithms 7, 8, 9, 10, 12 and 13. Private keys retain
//! d || z, not an expanded decapsulation key. Only the public half of
//! K-PKE.KeyGen needs to be materialized for generateKey/importKey.
use super::{Curve, Result, data_error, ec, keccak, okp_public, operation};
use keccak::Sponge;

const Q: u32 = 3329;
type Poly = [u32; 256];

const fn twiddles() -> [u32; 128] {
    let mut table = [0; 128];
    let mut i = 0u8;
    let mut power = 1;
    while i < 128 {
        table[(i.reverse_bits() >> 1) as usize] = power;
        power = (power * 17) % Q;
        i += 1;
    }
    table
}
const ZETA: [u32; 128] = twiddles();

fn ntt(f: &mut Poly) {
    let mut k = 1;
    for len in [128, 64, 32, 16, 8, 4, 2] {
        for part in f.chunks_exact_mut(2 * len) {
            let z = ZETA[k];
            k += 1;
            for j in 0..len {
                let t = z * part[j + len] % Q;
                part[j + len] = (part[j] + Q - t) % Q;
                part[j] = (part[j] + t) % Q;
            }
        }
    }
}

fn noise(seed: &[u8], index: u8, eta: usize) -> Poly {
    let mut xof = Sponge::new(136);
    xof.absorb(seed);
    xof.absorb(&[index]);
    xof.finish(31);
    let mut bytes = [0; 192];
    xof.read(&mut bytes[..64 * eta]);
    let bit = |j: usize| u32::from((bytes[j / 8] >> (j % 8)) & 1);
    let mut f = std::array::from_fn(|i| {
        let start = i * 2 * eta;
        let mut x = Q;
        for j in start..start + eta {
            x += bit(j);
            x -= bit(j + eta);
        }
        x % Q
    });
    ntt(&mut f);
    f
}

fn decode([a, b, c]: [u8; 3]) -> [u32; 2] {
    [
        a as u32 + 256 * (b as u32 & 15),
        b as u32 / 16 + 16 * c as u32,
    ]
}

fn sample(rho: &[u8], row: usize, col: usize) -> Poly {
    let mut xof = Sponge::new(168);
    xof.absorb(rho);
    xof.absorb(&[col as u8, row as u8]);
    xof.finish(31);
    let mut f = [0; 256];
    let mut next = 0;
    // Rejection sampling depends only on the public matrix seed.
    loop {
        let mut triple = [0; 3];
        xof.read(&mut triple);
        for x in decode(triple) {
            if x < Q {
                f[next] = x;
                next += 1;
                if next == 256 {
                    return f;
                }
            }
        }
    }
}

fn public_key(k: usize, d: &[u8]) -> Vec<u8> {
    let expanded = keccak::sha3(&[d, &[k as u8]].concat(), 64);
    let (rho, sigma) = expanded.split_at(32);
    let eta = if k == 2 { 3 } else { 2 };
    let secret: Vec<_> = (0..k).map(|j| noise(sigma, j as u8, eta)).collect();
    let mut out = Vec::with_capacity(k * 384 + 32);
    for row in 0..k {
        let mut t = noise(sigma, (k + row) as u8, eta);
        for (col, s) in secret.iter().enumerate() {
            let a = sample(rho, row, col);
            for i in (0..256).step_by(2) {
                // Multiply two degree-one representatives modulo X^2-gamma.
                let z = ZETA[64 + i / 4];
                let gamma = if i & 2 == 0 { z } else { Q - z };
                t[i] = (t[i] + a[i] * s[i] + (a[i + 1] * s[i + 1] % Q) * gamma) % Q;
                t[i + 1] = (t[i + 1] + a[i] * s[i + 1] + a[i + 1] * s[i]) % Q;
            }
        }
        for &[a, b] in t.as_chunks::<2>().0 {
            out.extend([a as u8, ((a >> 8) | (b << 4)) as u8, (b >> 4) as u8]);
        }
    }
    out.extend(rho);
    out
}

#[derive(Clone, Copy)]
pub(super) struct Kem {
    k: usize,
    traditional: usize,
}

impl Kem {
    pub(super) fn parse(name: &str) -> Option<Self> {
        let (k, traditional) = match name {
            "ML-KEM-512" => (2, 0),
            "ML-KEM-768" => (3, 0),
            "ML-KEM-1024" => (4, 0),
            "MLKEM768-X25519" => (3, 32),
            "MLKEM768-P256" => (3, 65),
            "MLKEM1024-P384" => (4, 97),
            _ => return None,
        };
        Some(Self { k, traditional })
    }
    pub(super) fn oid(self) -> Option<[u8; 2]> {
        (self.traditional == 0).then_some([4, self.k as u8 - 1])
    }
    pub(super) fn seed_len(self) -> usize {
        if self.traditional == 0 { 64 } else { 32 }
    }
    pub(super) fn public_len(self) -> usize {
        self.k * 384 + 32 + self.traditional
    }
    pub(super) fn validate_public(self, bytes: &[u8]) -> Result<()> {
        if bytes.len() != self.public_len()
            || bytes[..self.k * 384]
                .as_chunks::<3>()
                .0
                .iter()
                .any(|&p| decode(p).iter().any(|&v| v >= Q))
        {
            return Err(data_error("non-canonical ML-KEM public key"));
        }
        if self.traditional > 32 {
            let point = &bytes[self.k * 384 + 32..];
            ec::normalize_point(
                if self.traditional == 65 {
                    Curve::P256
                } else {
                    Curve::P384
                },
                point,
            )?;
        }
        Ok(())
    }
    pub(super) fn public(self, seed: &[u8]) -> Result<Vec<u8>> {
        if seed.len() != self.seed_len() {
            return Err(data_error("invalid KEM seed length"));
        }
        if self.traditional == 0 {
            return Ok(public_key(self.k, &seed[..32]));
        }
        // draft-irtf-cfrg-concrete-hybrid-kems-04 sections 3.1 and 4.
        let len = match self.traditional {
            32 => 32,
            65 => 128,
            _ => 48,
        };
        let expanded = keccak::xof(136, seed, 64 + len, &[], &[], None);
        let mut bytes = public_key(self.k, &expanded[..32]);
        let tail = &expanded[64..];
        if self.traditional == 32 {
            bytes.extend(okp_public(true, tail.try_into().unwrap()));
        } else {
            let curve = if self.traditional == 65 {
                Curve::P256
            } else {
                Curve::P384
            };
            let point = tail
                .chunks_exact(curve.field_bytes())
                .find_map(|v| ec::public_of(curve, v).ok())
                .ok_or_else(|| operation("failed to sample hybrid scalar"))?;
            bytes.extend(point);
        }
        Ok(bytes)
    }
}
