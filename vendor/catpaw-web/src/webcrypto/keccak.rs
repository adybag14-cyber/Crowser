//! FIPS 202 sponge and the byte-oriented SP 800-185 encodings.
const RC: [u64; 24] = [
    0x1,
    0x8082,
    0x800000000000808a,
    0x8000000080008000,
    0x808b,
    0x80000001,
    0x8000000080008081,
    0x8000000000008009,
    0x8a,
    0x88,
    0x80008009,
    0x8000000a,
    0x8000808b,
    0x800000000000008b,
    0x8000000000008089,
    0x8000000000008003,
    0x8000000000008002,
    0x8000000000000080,
    0x800a,
    0x800000008000000a,
    0x8000000080008081,
    0x8000000000008080,
    0x80000001,
    0x8000000080008008,
];

fn permute(a: &mut [u64; 25], rounds: usize) {
    const RHO: [u32; 25] = [
        0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56,
        14,
    ];
    for &rc in &RC[24 - rounds..] {
        let c: [u64; 5] =
            std::array::from_fn(|i| a[i] ^ a[i + 5] ^ a[i + 10] ^ a[i + 15] ^ a[i + 20]);
        let mut b = [0; 25];
        for x in 0..5 {
            let d = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                let i = x + 5 * y;
                b[y + 5 * ((2 * x + 3 * y) % 5)] = (a[i] ^ d).rotate_left(RHO[i]);
            }
        }
        for (row, src) in a.chunks_exact_mut(5).zip(b.chunks_exact(5)) {
            for i in 0..5 {
                row[i] = src[i] ^ (!src[(i + 1) % 5] & src[(i + 2) % 5]);
            }
        }
        a[0] ^= rc;
    }
}

pub(super) struct Sponge {
    lanes: [u64; 25],
    rate: usize,
    pos: usize,
    rounds: usize,
}

impl Sponge {
    pub(super) fn new(rate: usize) -> Self {
        Self {
            lanes: [0; 25],
            rate,
            pos: 0,
            rounds: 24,
        }
    }
    fn xor(&mut self, b: u8) {
        self.lanes[self.pos / 8] ^= u64::from(b) << (8 * (self.pos % 8));
    }
    pub(super) fn absorb(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.xor(b);
            self.pos += 1;
            if self.pos == self.rate {
                permute(&mut self.lanes, self.rounds);
                self.pos = 0;
            }
        }
    }
    pub(super) fn finish(&mut self, domain: u8) {
        self.xor(domain);
        self.pos = self.rate - 1;
        self.xor(0x80);
        self.pos = self.rate;
    }
    pub(super) fn read(&mut self, out: &mut [u8]) {
        for b in out {
            if self.pos == self.rate {
                permute(&mut self.lanes, self.rounds);
                self.pos = 0;
            }
            *b = (self.lanes[self.pos / 8] >> (8 * (self.pos % 8))) as u8;
            self.pos += 1;
        }
    }
    fn encode(&mut self, n: usize, right: bool) {
        let bytes = n.to_be_bytes();
        let len = (usize::BITS - n.leading_zeros()).div_ceil(8).max(1) as u8;
        if !right {
            self.absorb(&[len]);
        }
        self.absorb(&bytes[bytes.len() - len as usize..]);
        if right {
            self.absorb(&[len]);
        }
    }
    fn bytepad(&mut self, strings: &[&[u8]]) {
        self.encode(self.rate, false);
        for bytes in strings {
            self.encode(bytes.len() * 8, false);
            self.absorb(bytes);
        }
        if self.pos != 0 {
            self.absorb(&[0; 168][..self.rate - self.pos]);
        }
    }
    fn output(mut self, domain: u8, length: usize) -> Vec<u8> {
        self.finish(domain);
        let mut output = vec![0; length];
        self.read(&mut output);
        output
    }
}

pub(super) fn sha3(input: &[u8], size: usize) -> Vec<u8> {
    let mut sponge = Sponge::new(200 - 2 * size);
    sponge.absorb(input);
    sponge.output(6, size)
}

pub(super) fn xof(
    rate: usize,
    data: &[u8],
    size: usize,
    name: &[u8],
    custom: &[u8],
    turbo: Option<u8>,
) -> Vec<u8> {
    let mut sponge = Sponge::new(rate);
    let domain = if let Some(d) = turbo {
        sponge.rounds = 12;
        d
    } else if name.is_empty() && custom.is_empty() {
        0x1f
    } else {
        sponge.bytepad(&[name, custom]);
        4
    };
    sponge.absorb(data);
    sponge.output(domain, size)
}

/// RFC 9861 §3. The first chunk is absorbed directly into the final node.
/// Later chunks contribute one chaining value each. Keep at most one
/// partial chunk when crossing from the message to the customization.
pub(super) fn kangaroo(rate: usize, data: &[u8], custom: &[u8], size: usize) -> Vec<u8> {
    const CHUNK: usize = 8192;
    let mut root = Sponge::new(rate);
    root.rounds = 12;
    // length_encode(0) is just 00, unlike SP 800-185 right_encode(0).
    let count = (usize::BITS - custom.len().leading_zeros()).div_ceil(8) as usize;
    let len = custom.len().to_be_bytes();
    let mut buf = Vec::with_capacity(CHUNK);
    let mut nodes = 0;
    for mut input in [data, custom, &len[len.len() - count..], &[count as u8]] {
        while !input.is_empty() {
            if buf.len() == CHUNK {
                if nodes == 0 {
                    root.absorb(&buf);
                    root.absorb(&[3, 0, 0, 0, 0, 0, 0, 0]);
                } else {
                    root.absorb(&xof(rate, &buf, 200 - rate, &[], &[], Some(11)));
                }
                nodes += 1;
                buf.clear();
            }
            let (part, rest) = input.split_at(input.len().min(CHUNK - buf.len()));
            buf.extend_from_slice(part);
            input = rest;
        }
    }
    if nodes == 0 {
        root.absorb(&buf);
        return root.output(7, size);
    }
    root.absorb(&xof(rate, &buf, 200 - rate, &[], &[], Some(11)));
    root.encode(nodes, true);
    root.absorb(&[0xff, 0xff]);
    root.output(6, size)
}

pub(super) fn kmac(rate: usize, key: &[u8], data: &[u8], size: usize, custom: &[u8]) -> Vec<u8> {
    let mut sponge = Sponge::new(rate);
    sponge.bytepad(&[b"KMAC", custom]);
    sponge.bytepad(&[key]);
    sponge.absorb(data);
    sponge.encode(size * 8, true);
    sponge.output(4, size)
}
