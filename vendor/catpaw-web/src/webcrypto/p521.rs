//! NIST SP 800-186 P-521, using the same RustCrypto fixed-width
//! Montgomery arithmetic as the other prime curves.
use super::{Result, data_error, der, fill_random};
use p256::elliptic_curve::{
    bigint::{
        Encoding, Limb, U576,
        modular::constant_mod::{Residue, ResidueParams},
    },
    subtle::{ConditionallySelectable, ConstantTimeEq},
};

// U576 has no double-width ConcatMixed implementation in the locked
// crypto-bigint. Form successive powers of R by reducing (0, R^i).
macro_rules! modulus {
    ($name:ident,$hex:literal) => {
        #[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
        pub struct $name;
        impl ResidueParams<{ U576::LIMBS }> for $name {
            const LIMBS: usize = U576::LIMBS;
            const MODULUS: U576 = U576::from_be_hex($hex);
            const R: U576 = U576::const_rem_wide((U576::ZERO, U576::ONE), &Self::MODULUS).0;
            const R2: U576 = U576::const_rem_wide((U576::ZERO, Self::R), &Self::MODULUS).0;
            const R3: U576 = U576::const_rem_wide((U576::ZERO, Self::R2), &Self::MODULUS).0;
            const MOD_NEG_INV: Limb = Limb(
                Self::MODULUS
                    .inv_mod2k_vartime(Limb::BITS as usize)
                    .as_limbs()[0]
                    .0
                    .wrapping_neg(),
            );
        }
    };
}
modulus!(
    Prime,
    "00000000000001ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
);
modulus!(
    Order,
    "00000000000001fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffa51868783bf2f966b7fcc0148f709a5d03bb5c9b8899c47aebb6fb71e91386409"
);
type F = Residue<Prime, { U576::LIMBS }>;
type Scalar = Residue<Order, { U576::LIMBS }>;
const B: F = F::new(&U576::from_be_hex(
    "0000000000000051953eb9618e1c9a1f929a21a0b68540eea2da725b99b315f3b8b489918ef109e156193951ec7e937b1652c0bd3bb1bf073573df883d2c34f1ef451fd46b503f00",
));
const BASE: Point = Point(
    F::new(&U576::from_be_hex(
        "00000000000000c6858e06b70404e9cd9e3ecb662395b4429c648139053fb521f828af606b4d3dbaa14b5e77efe75928fe1dc127a2ffa8de3348b3c1856a429bf97e7e31c2e5bd66",
    )),
    F::new(&U576::from_be_hex(
        "000000000000011839296a789a3bc0045c8a5fb42c7d1bd998f54449579b446817afbd17273e662c97ee72995ef42640c550b9013fad0761353c7086a272c24088be94769fd16650",
    )),
    F::ONE,
);

fn integer(bytes: &[u8]) -> U576 {
    let mut buf = [0u8; 72];
    buf[72 - bytes.len()..].copy_from_slice(bytes);
    U576::from_be_slice(&buf)
}
fn encode(n: U576) -> Vec<u8> {
    n.to_be_bytes()[6..].to_vec()
}
fn scalar(bytes: &[u8]) -> Result<Scalar> {
    if bytes.len() != 66 {
        return Err(data_error("invalid P-521 scalar length"));
    }
    let n = integer(bytes);
    let s = Scalar::new(&n);
    if bool::from(n.ct_eq(&s.retrieve()) & !s.ct_eq(&Scalar::ZERO)) {
        Ok(s)
    } else {
        Err(data_error("invalid P-521 scalar"))
    }
}

fn random_scalar() -> Result<Scalar> {
    let mut bytes = [0; 66];
    loop {
        fill_random(&mut bytes)?;
        bytes[0] &= 1;
        if let Ok(s) = scalar(&bytes) {
            return Ok(s);
        }
    }
}

fn triple(x: F) -> F {
    x + x + x
}
#[derive(Clone, Copy)]
struct Point(F, F, F);
impl Point {
    const IDENTITY: Self = Self(F::ZERO, F::ONE, F::ZERO);

    // Complete homogeneous addition for a = -3 (Renes, Costello and
    // Batina, Algorithm 4), also valid for doubling and infinity.
    fn add(self, rhs: Self) -> Self {
        let Self(x, y, z) = self;
        let Self(u, v, w) = rhs;
        let (xx, yy, zz) = (x * u, y * v, z * w);
        let xy = (x + y) * (u + v) - xx - yy;
        let yz = (y + z) * (v + w) - yy - zz;
        let zx = (z + x) * (w + u) - zz - xx;
        let a = triple(zx - B * zz);
        let b = triple(B * zx - xx - triple(zz));
        let c = triple(xx - zz);
        Self(
            xy * (yy + a) - yz * b,
            (yy - a) * (yy + a) + c * b,
            yz * (yy - a) + xy * c,
        )
    }
    fn mul(self, s: Scalar) -> Self {
        let n = s.retrieve();
        let mut r = Self::IDENTITY;
        for i in (0..521).rev() {
            let d = r.add(r);
            let sum = d.add(self);
            let choose = |x: &F, y: &F| F::conditional_select(x, y, n.bit(i).into());
            r = Self(
                choose(&d.0, &sum.0),
                choose(&d.1, &sum.1),
                choose(&d.2, &sum.2),
            );
        }
        r
    }
    fn affine(self) -> Result<(U576, U576)> {
        let (iz, ok) = self.2.invert();
        if !bool::from(ok) {
            return Err(data_error("P-521 point at infinity"));
        }
        Ok(((self.0 * iz).retrieve(), (self.1 * iz).retrieve()))
    }
    fn encoded(self) -> Result<Vec<u8>> {
        let (x, y) = self.affine()?;
        Ok([vec![4], encode(x), encode(y)].concat())
    }
    fn read(bytes: &[u8]) -> Result<Self> {
        if !matches!(
            (bytes.first(), bytes.len()),
            (Some(4), 133) | (Some(2 | 3), 67)
        ) {
            return Err(data_error("invalid P-521 point encoding"));
        }
        let field = |bytes: &[u8]| {
            let n = integer(bytes);
            let v = F::new(&n);
            if v.retrieve() != n {
                Err(data_error("P-521 coordinate out of range"))
            } else {
                Ok(v)
            }
        };
        let x = field(&bytes[1..67])?;
        let rhs = x.square() * x - triple(x) + B;
        let y = if bytes[0] == 4 {
            field(&bytes[67..])?
        } else {
            // (p+1)/4 is 2^519.
            let mut y = rhs;
            for _ in 0..519 {
                y = y.square();
            }
            if y.retrieve().bit_vartime(0) != (bytes[0] == 3) {
                -y
            } else {
                y
            }
        };
        if y.square() != rhs {
            return Err(data_error("point is not on P-521"));
        }
        Ok(Self(x, y, F::ONE))
    }
}

pub(super) fn generate() -> Result<(Vec<u8>, Vec<u8>)> {
    let d = random_scalar()?;
    Ok((encode(d.retrieve()), BASE.mul(d).encoded()?))
}
pub(super) fn public(d: &[u8]) -> Result<Vec<u8>> {
    BASE.mul(scalar(d)?).encoded()
}
pub(super) fn normalize(q: &[u8]) -> Result<Vec<u8>> {
    Point::read(q)?.encoded()
}
pub(super) fn agree(d: &[u8], q: &[u8]) -> Result<Vec<u8>> {
    Ok(encode(Point::read(q)?.mul(scalar(d)?).affine()?.0))
}
pub(super) fn sign(d: &[u8], digest: &[u8]) -> Result<Vec<u8>> {
    let secret = scalar(d)?;
    let z = Scalar::new(&integer(digest));
    loop {
        let k = random_scalar()?;
        let r = Scalar::new(&BASE.mul(k).affine()?.0);
        let s = k.invert().0 * (z + r * secret);
        if !bool::from(r.ct_eq(&Scalar::ZERO) | s.ct_eq(&Scalar::ZERO)) {
            return Ok([encode(r.retrieve()), encode(s.retrieve())].concat());
        }
    }
}
pub(super) fn verify(q: &[u8], digest: &[u8], sig: &[u8]) -> bool {
    if sig.len() != 132 {
        return false;
    }
    let (Ok(r), Ok(s), Ok(point)) = (scalar(&sig[..66]), scalar(&sig[66..]), Point::read(q)) else {
        return false;
    };
    let inv = s.invert().0;
    let z = Scalar::new(&integer(digest));
    let result = BASE.mul(z * inv).add(point.mul(r * inv));
    result.affine().is_ok_and(|(x, _)| Scalar::new(&x) == r)
}

// id-ecPublicKey and secp521r1.
const ALGORITHM: &[u8] = &[
    48, 16, 6, 7, 42, 134, 72, 206, 61, 2, 1, 6, 5, 43, 129, 4, 0, 35,
];
fn bits(point: &[u8]) -> Vec<u8> {
    der(3, &[&[0][..], point].concat())
}
pub(super) fn spki(point: &[u8]) -> Vec<u8> {
    der(48, &[ALGORITHM, &bits(point)].concat())
}
pub(super) fn read_spki(bytes: &[u8]) -> Result<Vec<u8>> {
    for size in [133, 67] {
        if bytes.len() > size {
            let point = &bytes[bytes.len() - size..];
            if spki(point) == bytes {
                return normalize(point);
            }
        }
    }
    Err(data_error("invalid P-521 SPKI"))
}
fn pkcs8(d: &[u8], point: Option<&[u8]>) -> Vec<u8> {
    let mut inner = der(2, &[1]);
    inner.extend(der(4, d));
    if let Some(q) = point {
        inner.extend(der(0xa1, &bits(q)));
    }
    der(
        48,
        &[der(2, &[0]), ALGORITHM.to_vec(), der(4, &der(48, &inner))].concat(),
    )
}
pub(super) fn private(d: &[u8]) -> Result<Vec<u8>> {
    Ok(pkcs8(d, Some(&public(d)?)))
}
pub(super) fn read_private(bytes: &[u8]) -> Result<Vec<u8>> {
    // The only variable-size component following the fixed width scalar
    // is the optional SEC1 public key. Recheck the full DER and key pair.
    for size in [0, 67, 133] {
        let suffix = if size == 0 {
            0
        } else {
            der(0xa1, &bits(&vec![0; size])).len()
        };
        let Some(start) = bytes.len().checked_sub(66 + suffix) else {
            continue;
        };
        let d = &bytes[start..start + 66];
        let point = (size != 0).then(|| &bytes[bytes.len() - size..]);
        if bytes == pkcs8(d, point) {
            scalar(d)?;
            if let Some(q) = point
                && normalize(q)? != public(d)?
            {
                return Err(data_error("inconsistent P-521 key pair"));
            }
            return Ok(d.to_vec());
        }
    }
    Err(data_error("invalid P-521 PKCS#8"))
}
