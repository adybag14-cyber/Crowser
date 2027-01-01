//! Pure ML-DSA (FIPS 204). Keep the 32-byte seed as the private key and
//! expand it only for public key generation and hedged signing.
use super::{Result, constant_time_eq, data_error, fill_random, keccak::Sponge, operation};

const Q: i32 = 8_380_417;
type Poly = [i32; 256];

#[derive(Clone, Copy)]
pub(super) struct Dsa {
    k: usize,
    l: usize,
    eta: i32,
    tau: usize,
    omega: usize,
    gamma1: i32,
    gamma2: i32,
    challenge_bytes: usize,
}

fn shake(rate: usize, parts: &[&[u8]]) -> Sponge {
    let mut s = Sponge::new(rate);
    for part in parts {
        s.absorb(part);
    }
    s.finish(31);
    s
}

fn hash(parts: &[&[u8]], length: usize) -> Vec<u8> {
    let mut bytes = vec![0; length];
    shake(136, parts).read(&mut bytes);
    bytes
}

fn center(x: i32) -> i32 {
    (x + Q / 2).rem_euclid(Q) - Q / 2
}
const fn mul(x: i32, y: i32) -> i32 {
    (x as i64 * y as i64).rem_euclid(Q as i64) as i32
}

const ZETA: [i32; 256] = {
    let mut table = [0; 256];
    let mut power = 1;
    let mut i = 0;
    while i < 256 {
        table[(i as u8).reverse_bits() as usize] = power;
        power = mul(power, 1753);
        i += 1;
    }
    table
};

// Algorithms 41 and 42. All polynomial products below are pointwise
// products in the transform domain followed by one inverse transform.
fn ntt(mut f: Poly) -> Poly {
    let mut k = 1;
    for len in [128, 64, 32, 16, 8, 4, 2, 1] {
        for part in f.chunks_exact_mut(2 * len) {
            let z = ZETA[k];
            k += 1;
            for j in 0..len {
                let t = mul(z, part[j + len]);
                part[j + len] = part[j] - t;
                part[j] += t;
            }
        }
    }
    f
}

fn inverse(mut f: Poly) -> Poly {
    let mut k = 256;
    for len in [1, 2, 4, 8, 16, 32, 64, 128] {
        for part in f.chunks_exact_mut(2 * len) {
            k -= 1;
            for j in 0..len {
                let t = part[j];
                part[j] = (t + part[j + len]).rem_euclid(Q);
                part[j + len] = mul(ZETA[k], part[j + len] - t);
            }
        }
    }
    f.map(|v| mul(v, 8_347_681))
}

fn product(a: &Poly, b: &Poly) -> Poly {
    inverse(std::array::from_fn(|i| mul(a[i], b[i])))
}

fn matrix_product(matrix: &[Vec<Poly>], v: &[Poly]) -> Vec<Poly> {
    matrix
        .iter()
        .map(|row| {
            let mut out = [0; 256];
            for (a, b) in row.iter().zip(v) {
                for i in 0..256 {
                    out[i] += mul(a[i], b[i]);
                }
            }
            inverse(out)
        })
        .collect()
}

// BitPack and BitUnpack use little-endian coefficient and bit order.
fn pack(out: &mut Vec<u8>, poly: &Poly, bits: usize) {
    let (mut acc, mut n) = (0u32, 0);
    for &v in poly {
        acc |= (v as u32) << n;
        n += bits;
        while n >= 8 {
            out.push(acc as u8);
            acc >>= 8;
            n -= 8;
        }
    }
}

fn unpack(input: &[u8], bits: usize) -> Poly {
    let (mut acc, mut n, mut i) = (0u32, 0, 0);
    std::array::from_fn(|_| {
        while n < bits {
            acc |= u32::from(input[i]) << n;
            i += 1;
            n += 8;
        }
        let v = acc & ((1 << bits) - 1);
        acc >>= bits;
        n -= bits;
        v as i32
    })
}

fn bounded(seed: &[u8], index: usize, eta: i32) -> Poly {
    let mut xof = shake(136, &[seed, &(index as u16).to_le_bytes()]);
    let mut bytes = [0; 136];
    let mut poly = [0; 256];
    let mut i = 0;
    loop {
        xof.read(&mut bytes);
        for b in bytes {
            for n in [b & 15, b >> 4] {
                if (eta == 2 && n < 15) || (eta == 4 && n < 9) {
                    poly[i] = eta - i32::from(n) % (2 * eta + 1);
                    i += 1;
                    if i == 256 {
                        return poly;
                    }
                }
            }
        }
    }
}

fn challenge(seed: &[u8], tau: usize) -> Poly {
    let mut xof = shake(136, &[seed]);
    let mut signs = [0; 8];
    xof.read(&mut signs);
    let mut c = [0; 256];
    for (n, i) in (256 - tau..256).enumerate() {
        let mut b = [0];
        loop {
            xof.read(&mut b);
            if usize::from(b[0]) <= i {
                break;
            }
        }
        let j = usize::from(b[0]);
        c[i] = c[j];
        c[j] = 1 - 2 * i32::from((signs[n / 8] >> (n % 8)) & 1);
    }
    ntt(c)
}

struct Expanded {
    matrix: Vec<Vec<Poly>>,
    public: Vec<u8>,
    key: Vec<u8>,
    s1: Vec<Poly>,
    s2: Vec<Poly>,
    t0: Vec<Poly>,
}

impl Dsa {
    pub(super) fn parse(name: &str) -> Option<Self> {
        let (k, l, eta, tau, omega, challenge_bytes) = match name {
            "ML-DSA-44" => (4, 4, 2, 39, 80, 32),
            "ML-DSA-65" => (6, 5, 4, 49, 55, 48),
            "ML-DSA-87" => (8, 7, 2, 60, 75, 64),
            _ => return None,
        };
        let (gamma1, gamma2) = if k == 4 {
            (1 << 17, (Q - 1) / 88)
        } else {
            (1 << 19, (Q - 1) / 32)
        };
        Some(Self {
            k,
            l,
            eta,
            tau,
            omega,
            gamma1,
            gamma2,
            challenge_bytes,
        })
    }
    pub(super) fn oid(self) -> [u8; 2] {
        [3, 15 + self.k as u8 / 2]
    }
    pub(super) fn public_len(self) -> usize {
        32 + 320 * self.k
    }
    fn z_bits(self) -> usize {
        self.gamma1.ilog2() as usize + 1
    }
    fn high(self, x: i32) -> i32 {
        ((x.rem_euclid(Q) + self.gamma2 - 1) / (2 * self.gamma2)) % ((Q - 1) / (2 * self.gamma2))
    }
    fn matrix(self, rho: &[u8]) -> Vec<Vec<Poly>> {
        (0..self.k)
            .map(|i| {
                (0..self.l)
                    .map(|j| {
                        let mut xof = shake(168, &[rho, &[j as u8, i as u8]]);
                        std::array::from_fn(|_| {
                            loop {
                                let mut b = [0; 4];
                                xof.read(&mut b[..3]);
                                let v = i32::from_le_bytes(b) & 0x7fffff;
                                if v < Q {
                                    break v;
                                }
                            }
                        })
                    })
                    .collect()
            })
            .collect()
    }

    // Algorithm 6. The packed public key stores the high ten bits of t.
    fn expand(self, seed: &[u8]) -> Result<Expanded> {
        if seed.len() != 32 {
            return Err(data_error("invalid ML-DSA seed length"));
        }
        let expanded = hash(&[seed, &[self.k as u8, self.l as u8]], 128);
        let mut public = expanded[..32].to_vec();
        let matrix = self.matrix(&public);
        let sample = |i| bounded(&expanded[32..96], i, self.eta);
        let s1: Vec<_> = (0..self.l).map(|i| ntt(sample(i))).collect();
        let mut s2 = Vec::new();
        let mut t0 = Vec::new();
        for (i, row) in matrix_product(&matrix, &s1).iter().enumerate() {
            let noise = sample(self.l + i);
            let t: Poly = std::array::from_fn(|j| (row[j] + noise[j]).rem_euclid(Q));
            let high = t.map(|x| (x + 4095) >> 13);
            pack(&mut public, &high, 10);
            t0.push(ntt(std::array::from_fn(|j| t[j] - (high[j] << 13))));
            s2.push(ntt(noise));
        }
        Ok(Expanded {
            matrix,
            public,
            key: expanded[96..].to_vec(),
            s1,
            s2,
            t0,
        })
    }
    pub(super) fn public(self, seed: &[u8]) -> Result<Vec<u8>> {
        Ok(self.expand(seed)?.public)
    }

    fn message(public: &[u8], context: &[u8], message: &[u8]) -> Result<Vec<u8>> {
        if context.len() > 255 {
            return Err(operation("ML-DSA context exceeds 255 bytes"));
        }
        Ok(hash(
            &[
                &hash(&[public], 64),
                &[0, context.len() as u8],
                context,
                message,
            ],
            64,
        ))
    }

    // Algorithm 7 with fresh randomness for every signature. Reject the
    // entire candidate if any norm or hint bound is exceeded.
    pub(super) fn sign(self, seed: &[u8], context: &[u8], message: &[u8]) -> Result<Vec<u8>> {
        let sk = self.expand(seed)?;
        let mu = Self::message(&sk.public, context, message)?;
        let mut rnd = [0; 32];
        fill_random(&mut rnd)?;
        let rho = hash(&[&sk.key, &rnd, &mu], 64);
        let bits = self.z_bits();
        let beta = self.tau as i32 * self.eta;
        for attempt in 0..1024 {
            let y: Vec<_> = (0..self.l)
                .map(|i| {
                    let nonce = ((attempt * self.l + i) as u16).to_le_bytes();
                    unpack(&hash(&[&rho, &nonce], bits * 32), bits).map(|v| self.gamma1 - v)
                })
                .collect();
            let y_hat: Vec<_> = y.iter().copied().map(ntt).collect();
            let w = matrix_product(&sk.matrix, &y_hat);
            let mut encoded = Vec::new();
            for row in &w {
                pack(
                    &mut encoded,
                    &row.map(|x| self.high(x)),
                    if self.k == 4 { 6 } else { 4 },
                );
            }
            let mut sig = hash(&[&mu, &encoded], self.challenge_bytes);
            let c = challenge(&sig, self.tau);
            let mut reject = false;
            for (row, s) in y.iter().zip(&sk.s1) {
                let cs = product(&c, s);
                let z = std::array::from_fn(|j| {
                    let v = center(row[j] + cs[j]);
                    reject |= v.abs() >= self.gamma1 - beta;
                    self.gamma1 - v
                });
                pack(&mut sig, &z, bits);
            }
            let mut hints = vec![0; self.omega + self.k];
            let mut count = 0;
            for (i, row) in w.iter().enumerate() {
                let cs = product(&c, &sk.s2[i]);
                let ct = product(&c, &sk.t0[i]);
                for j in 0..256 {
                    let r = row[j] - cs[j];
                    let high = self.high(r);
                    reject |= center(r - 2 * self.gamma2 * high).abs() >= self.gamma2 - beta;
                    reject |= center(ct[j]).abs() >= self.gamma2;
                    if self.high(r + ct[j]) != high {
                        if count < self.omega {
                            hints[count] = j as u8;
                        }
                        count += 1;
                    }
                }
                hints[self.omega + i] = count as u8;
            }
            if !reject && count <= self.omega {
                sig.extend(hints);
                return Ok(sig);
            }
        }
        Err(operation("ML-DSA signing retry limit"))
    }

    // Algorithm 8. Hint indices must be strictly increasing within a
    // polynomial and every unused byte of the hint encoding must be zero.
    pub(super) fn verify(
        self,
        public: &[u8],
        context: &[u8],
        message: &[u8],
        sig: &[u8],
    ) -> Result<bool> {
        let mu = Self::message(public, context, message)?;
        let bits = self.z_bits();
        if public.len() != self.public_len()
            || sig.len() != self.challenge_bytes + 32 * bits * self.l + self.k + self.omega
        {
            return Ok(false);
        }
        let (digest, tail) = sig.split_at(self.challenge_bytes);
        let (encoded, hints) = tail.split_at(32 * bits * self.l);
        let mut z = Vec::new();
        for row in encoded.chunks_exact(32 * bits) {
            let poly = unpack(row, bits).map(|x| self.gamma1 - x);
            if poly
                .iter()
                .any(|x| x.abs() >= self.gamma1 - self.tau as i32 * self.eta)
            {
                return Ok(false);
            }
            z.push(ntt(poly));
        }
        let c = challenge(digest, self.tau);
        let az = matrix_product(&self.matrix(&public[..32]), &z);
        let mut start = 0;
        let mut w1 = Vec::new();
        for (i, row) in az.iter().enumerate() {
            let end = usize::from(hints[self.omega + i]);
            if end < start || end > self.omega || hints[start..end].windows(2).any(|w| w[0] >= w[1])
            {
                return Ok(false);
            }
            let mut hint = [false; 256];
            for &b in &hints[start..end] {
                hint[usize::from(b)] = true;
            }
            start = end;
            let t = unpack(&public[32 + i * 320..], 10).map(|x| x << 13);
            let ct = product(&c, &ntt(t));
            let hi = std::array::from_fn(|j| {
                let r = row[j] - ct[j];
                let high = self.high(r);
                if !hint[j] {
                    return high;
                }
                let low = center(r - 2 * self.gamma2 * high);
                (high + if low > 0 { 1 } else { -1 }).rem_euclid((Q - 1) / (2 * self.gamma2))
            });
            pack(&mut w1, &hi, if self.k == 4 { 6 } else { 4 });
        }
        Ok(hints[start..self.omega].iter().all(|&v| v == 0)
            && constant_time_eq(digest, &hash(&[&mu, &w1], self.challenge_bytes)))
    }
}
