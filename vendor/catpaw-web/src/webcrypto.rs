//! `crypto.subtle` (<https://w3c.github.io/webcrypto/>): keys and the
//! operations on them. Use the available RustCrypto primitives directly,
//! with additional algorithms implemented in the sibling modules.
//!
//! The same validation and format handlers serve import, derivation,
//! wrapping and unwrapping. Algorithm names are ASCII case-insensitive.
//!
//! Every operation runs to completion on the page thread and settles its
//! promise at once; the spec's asynchrony is only in the promise.

mod aead;
mod argon2;
mod keccak;
mod kem;
mod mldsa;
use mldsa::Dsa;
mod p521;
use kem::Kem;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use catpaw_js::{Exception, Fallible, ObjectId, PromiseRef, Value};
use cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hmac::Mac;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::crypto::{SubtleCryptoObject, algorithm_name, fill_random};
use crate::generated as web;
use crate::page::Cx;
use crate::{Web, platform_object};

type Result<T> = std::result::Result<T, Exception>;

fn not_supported(what: impl std::fmt::Display) -> Exception {
    Exception::not_supported(format!("{what}"))
}

fn operation(what: impl std::fmt::Display) -> Exception {
    Exception::dom("OperationError", format!("{what}"))
}

fn data_error(what: impl std::fmt::Display) -> Exception {
    Exception::dom("DataError", format!("{what}"))
}

fn invalid_access(what: impl std::fmt::Display) -> Exception {
    Exception::dom("InvalidAccessError", format!("{what}"))
}

// ------------------------------------------------------------------ hashes

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    fn parse(name: &str) -> Result<Self> {
        Ok(match name.to_ascii_uppercase().as_str() {
            "SHA-1" => Hash::Sha1,
            "SHA-256" => Hash::Sha256,
            "SHA-384" => Hash::Sha384,
            "SHA-512" => Hash::Sha512,
            other => {
                return Err(not_supported(format!(
                    "the hash `{other}` is not supported"
                )));
            }
        })
    }

    fn name(self) -> &'static str {
        match self {
            Hash::Sha1 => "SHA-1",
            Hash::Sha256 => "SHA-256",
            Hash::Sha384 => "SHA-384",
            Hash::Sha512 => "SHA-512",
        }
    }

    fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            Hash::Sha1 => Sha1::digest(data).to_vec(),
            Hash::Sha256 => Sha256::digest(data).to_vec(),
            Hash::Sha384 => Sha384::digest(data).to_vec(),
            Hash::Sha512 => Sha512::digest(data).to_vec(),
        }
    }

    /// The block size in bits: HMAC's default key length.
    fn block_bits(self) -> u32 {
        match self {
            Hash::Sha1 | Hash::Sha256 => 512,
            Hash::Sha384 | Hash::Sha512 => 1024,
        }
    }

    fn hmac(self, key: &[u8], data: &[u8]) -> Vec<u8> {
        macro_rules! mac {
            ($d:ty) => {{
                let mut m = <hmac::Hmac<$d> as Mac>::new_from_slice(key).expect("any key length");
                m.update(data);
                m.finalize().into_bytes().to_vec()
            }};
        }
        match self {
            Hash::Sha1 => mac!(Sha1),
            Hash::Sha256 => mac!(Sha256),
            Hash::Sha384 => mac!(Sha384),
            Hash::Sha512 => mac!(Sha512),
        }
    }

    fn pbkdf2(self, password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
        match self {
            Hash::Sha1 => pbkdf2::pbkdf2_hmac::<Sha1>(password, salt, iterations, out),
            Hash::Sha256 => pbkdf2::pbkdf2_hmac::<Sha256>(password, salt, iterations, out),
            Hash::Sha384 => pbkdf2::pbkdf2_hmac::<Sha384>(password, salt, iterations, out),
            Hash::Sha512 => pbkdf2::pbkdf2_hmac::<Sha512>(password, salt, iterations, out),
        }
    }

    fn hkdf(self, ikm: &[u8], salt: &[u8], info: &[u8], out: &mut [u8]) -> Result<()> {
        macro_rules! expand {
            ($d:ty) => {
                hkdf::Hkdf::<$d>::new(Some(salt), ikm)
                    .expand(info, out)
                    .map_err(|_| operation("the HKDF output is too long"))
            };
        }
        match self {
            Hash::Sha1 => expand!(Sha1),
            Hash::Sha256 => expand!(Sha256),
            Hash::Sha384 => expand!(Sha384),
            Hash::Sha512 => expand!(Sha512),
        }
    }

    /// The JWK algorithm suffix (`HS256`, `RS256`, ...).
    fn jwk_suffix(self) -> &'static str {
        match self {
            Hash::Sha1 => "1",
            Hash::Sha256 => "256",
            Hash::Sha384 => "384",
            Hash::Sha512 => "512",
        }
    }
}

// -------------------------------------------------------------------- keys

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Curve {
    P256,
    P384,
    P521,
}

impl Curve {
    fn parse(name: &str) -> Result<Self> {
        match name {
            "P-256" => Ok(Curve::P256),
            "P-384" => Ok(Curve::P384),
            "P-521" => Ok(Curve::P521),
            other => Err(not_supported(format!(
                "the curve `{other}` is not supported"
            ))),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Curve::P256 => "P-256",
            Curve::P384 => "P-384",
            Curve::P521 => "P-521",
        }
    }

    fn field_bytes(self) -> usize {
        match self {
            Curve::P256 => 32,
            Curve::P384 => 48,
            Curve::P521 => 66,
        }
    }
}

// Seed-based key pairs share the AKP JWK and NIST DER representations.
#[derive(Clone, Copy)]
enum SeedAlgorithm {
    Kem(Kem),
    Signature(Dsa),
}
impl SeedAlgorithm {
    fn parse(name: &str) -> Option<Self> {
        Kem::parse(name)
            .map(Self::Kem)
            .or_else(|| Dsa::parse(name).map(Self::Signature))
    }
    fn oid(self) -> Option<[u8; 2]> {
        match self {
            Self::Kem(k) => k.oid(),
            Self::Signature(s) => Some(s.oid()),
        }
    }
    fn seed_len(self) -> usize {
        match self {
            Self::Kem(k) => k.seed_len(),
            Self::Signature(_) => 32,
        }
    }
    fn public_len(self) -> usize {
        match self {
            Self::Kem(k) => k.public_len(),
            Self::Signature(s) => s.public_len(),
        }
    }
    fn public(self, seed: &[u8]) -> Result<Vec<u8>> {
        match self {
            Self::Kem(k) => k.public(seed),
            Self::Signature(s) => s.public(seed),
        }
    }
    fn validate_public(self, key: &[u8]) -> Result<()> {
        match self {
            Self::Kem(k) => k.validate_public(key),
            Self::Signature(s) if key.len() == s.public_len() => Ok(()),
            Self::Signature(_) => Err(data_error("invalid ML-DSA public key length")),
        }
    }
    fn usages(self, private: bool) -> &'static [&'static str] {
        match (self, private) {
            (Self::Kem(_), true) => &["decapsulateBits", "decapsulateKey"],
            (Self::Kem(_), false) => &["encapsulateBits", "encapsulateKey"],
            (Self::Signature(_), true) => &["sign"],
            (Self::Signature(_), false) => &["verify"],
        }
    }
}

/// What a key holds.
#[derive(Clone)]
enum Material {
    Secret(Vec<u8>),
    /// The scalar, big-endian, field size long.
    EcPrivate {
        curve: Curve,
        scalar: Vec<u8>,
    },
    /// The point, SEC1 uncompressed (`04 || x || y`).
    EcPublic {
        curve: Curve,
        point: Vec<u8>,
    },
    RsaPrivate(Box<rsa::RsaPrivateKey>),
    RsaPublic(rsa::RsaPublicKey),
    EdPrivate([u8; 32]),
    EdPublic([u8; 32]),
    XPrivate([u8; 32]),
    XPublic([u8; 32]),
    SeedPair {
        public: Vec<u8>,
        seed: Option<Vec<u8>>,
    },
}

/// A key's algorithm as `key.algorithm` describes it.
#[derive(Clone, Debug)]
struct Algorithm {
    name: String,
    hash: Option<Hash>,
    length: Option<u32>,
    curve: Option<Curve>,
    modulus_length: Option<u32>,
    public_exponent: Option<Vec<u8>>,
}

impl Algorithm {
    fn named(name: &str) -> Self {
        Self {
            name: name.to_string(),
            hash: None,
            length: None,
            curve: None,
            modulus_length: None,
            public_exponent: None,
        }
    }

    fn to_value(&self) -> Value {
        let mut fields = vec![("name".to_string(), Value::String(self.name.clone()))];
        if let Some(hash) = self.hash {
            fields.push((
                "hash".to_string(),
                Value::Record(vec![(
                    "name".to_string(),
                    Value::String(hash.name().to_string()),
                )]),
            ));
        }
        if let Some(length) = self.length {
            fields.push(("length".to_string(), Value::Number(f64::from(length))));
        }
        if let Some(curve) = self.curve {
            fields.push((
                "namedCurve".to_string(),
                Value::String(curve.name().to_string()),
            ));
        }
        if let Some(bits) = self.modulus_length {
            fields.push(("modulusLength".to_string(), Value::Number(f64::from(bits))));
        }
        if let Some(e) = &self.public_exponent {
            fields.push(("publicExponent".to_string(), Value::Uint8Array(e.clone())));
        }
        Value::Record(fields)
    }
}

pub struct CryptoKeyObject {
    kind: &'static str,
    extractable: bool,
    algorithm: Algorithm,
    usages: Vec<String>,
    material: Material,
}
platform_object!(CryptoKeyObject, CryptoKey);

impl web::CryptoKeyImpl for Web {
    fn type_(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        cx.page
            .with::<CryptoKeyObject, _>(this, |k| k.kind.to_string())
    }

    fn extractable(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        cx.page.with::<CryptoKeyObject, _>(this, |k| k.extractable)
    }

    fn algorithm(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        cx.page
            .with::<CryptoKeyObject, _>(this, |k| k.algorithm.to_value())
    }

    fn usages(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Value> {
        cx.page.with::<CryptoKeyObject, _>(this, |k| {
            Value::Array(k.usages.iter().map(|u| Value::String(u.clone())).collect())
        })
    }
}

fn key_of(cx: &Cx<'_>, id: ObjectId) -> Result<KeySnapshot> {
    cx.page.with::<CryptoKeyObject, _>(id, |k| KeySnapshot {
        extractable: k.extractable,
        algorithm: k.algorithm.clone(),
        usages: k.usages.clone(),
        material: k.material.clone(),
    })
}

/// A key's state, copied out of the arena for an operation.
#[derive(Clone)]
struct KeySnapshot {
    extractable: bool,
    algorithm: Algorithm,
    usages: Vec<String>,
    material: Material,
}

impl KeySnapshot {
    fn require_usage(&self, usage: &str) -> Result<()> {
        if self.usages.iter().any(|u| u == usage) {
            Ok(())
        } else {
            Err(invalid_access(format!("the key does not allow `{usage}`")))
        }
    }

    fn require_algorithm(&self, name: &str) -> Result<()> {
        if self.algorithm.name.eq_ignore_ascii_case(name) {
            Ok(())
        } else {
            Err(invalid_access(format!(
                "the key is for {}, not {name}",
                self.algorithm.name
            )))
        }
    }
}

fn make_key(
    cx: &Cx<'_>,
    kind: &'static str,
    extractable: bool,
    algorithm: Algorithm,
    usages: Vec<String>,
    material: Material,
) -> ObjectId {
    cx.page.alloc(CryptoKeyObject {
        kind,
        extractable,
        algorithm,
        usages,
        material,
    })
}

/// Checks `usages` against what the algorithm allows for the key kind,
/// keeping the spec's order and dropping duplicates.
fn check_usages(usages: &[String], allowed: &[&str]) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for usage in usages {
        if !allowed.contains(&usage.as_str()) {
            return Err(Exception::dom(
                "SyntaxError",
                format!("the usage `{usage}` is not allowed for this key"),
            ));
        }
        if !out.contains(usage) {
            out.push(usage.clone());
        }
    }
    Ok(out)
}

// -------------------------------------------------------------- parameters

/// An algorithm's parameters: its name and the object that carries the
/// rest (a string carries nothing).
struct Params {
    name: String,
    object: Option<Value>,
}

// Bound allocations controlled by a bit count independently of input size.
fn output_bytes(bits: u32) -> Result<usize> {
    let size = bits.div_ceil(8) as usize;
    if size > 64 * 1024 * 1024 {
        return Err(operation(
            "requested crypto output exceeds the browser buffer limit",
        ));
    }
    Ok(size)
}

fn enforce_range(number: f64, max: u32, field: &str) -> Result<u32> {
    let n = number.trunc();
    if !(0.0..=f64::from(max)).contains(&n) {
        return Err(Exception::type_error(format!("{field} out of range")));
    }
    Ok(n as u32)
}

impl Params {
    fn read(cx: &mut Cx<'_>, algorithm: &Value) -> Result<Self> {
        let name = algorithm_name(cx, algorithm)?;
        let object = match algorithm {
            Value::String(_) => None,
            other => Some(other.clone()),
        };
        Ok(Self { name, object })
    }

    fn get(&self, cx: &mut Cx<'_>, field: &str) -> Result<Option<Value>> {
        let Some(object) = self.object.as_ref() else {
            return Ok(None);
        };
        Ok(match cx.script.get_property(object, field)? {
            Value::Undefined => None,
            value => Some(value),
        })
    }

    fn string(&self, cx: &mut Cx<'_>, field: &str) -> Result<Option<String>> {
        match self.get(cx, field)? {
            None | Some(Value::Null) => Ok(None),
            Some(value) => Ok(Some(cx.script.to_dom_string(&value)?)),
        }
    }

    // Web IDL [EnforceRange] truncates towards zero before checking bounds.
    fn uint(&self, cx: &mut Cx<'_>, field: &str, max: u32) -> Result<Option<u32>> {
        let Some(value) = self.get(cx, field)? else {
            return Ok(None);
        };
        let number = match value {
            Value::Null => 0.0,
            Value::Number(n) => n,
            Value::Bool(b) => u8::from(b) as f64,
            _ => {
                let text = cx.script.to_dom_string(&value)?;
                if text.trim().is_empty() {
                    0.0
                } else {
                    text.trim().parse().unwrap_or(f64::NAN)
                }
            }
        };
        enforce_range(number, max, field).map(Some)
    }

    fn required_uint(&self, cx: &mut Cx<'_>, field: &str, max: u32) -> Result<u32> {
        self.uint(cx, field, max)?
            .ok_or_else(|| Exception::type_error(format!("{field} is required")))
    }

    fn optional_bytes(&self, cx: &mut Cx<'_>, field: &str) -> Result<Option<Vec<u8>>> {
        self.get(cx, field)?
            .map(|value| {
                cx.script
                    .buffer_bytes(&value)
                    .ok_or_else(|| Exception::type_error(format!("{field} must be a buffer")))
            })
            .transpose()
    }

    fn output_length(&self, cx: &mut Cx<'_>) -> Result<usize> {
        let bits = self.required_uint(cx, "outputLength", u32::MAX)?;
        if !bits.is_multiple_of(8) {
            return Err(not_supported("outputLength must be byte aligned"));
        }
        output_bytes(bits)
    }

    fn required_bytes(&self, cx: &mut Cx<'_>, field: &str) -> Result<Vec<u8>> {
        self.optional_bytes(cx, field)?.ok_or_else(|| {
            Exception::type_error(format!("`{field}` is required and must be a buffer"))
        })
    }

    /// The `hash` member: a name or an object with one.
    fn hash(&self, cx: &mut Cx<'_>) -> Result<Option<Hash>> {
        let Some(value) = self.get(cx, "hash")? else {
            return Ok(None);
        };
        let name = algorithm_name(cx, &value)?;
        Ok(Some(Hash::parse(&name)?))
    }

    fn required_hash(&self, cx: &mut Cx<'_>) -> Result<Hash> {
        self.hash(cx)?
            .ok_or_else(|| Exception::type_error("`hash` is required"))
    }

    /// A `CryptoKey` member (`public` for key agreement).
    fn key(&self, cx: &mut Cx<'_>, field: &str) -> Result<KeySnapshot> {
        match self.get(cx, field)? {
            Some(Value::Object(id)) => key_of(cx, id),
            _ => Err(Exception::type_error(format!(
                "`{field}` must be a CryptoKey"
            ))),
        }
    }
}

// ------------------------------------------------------------------ base64

fn b64(bytes: &[u8]) -> Value {
    Value::String(URL_SAFE_NO_PAD.encode(bytes))
}

fn unb64(text: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| data_error("a JWK member is not base64url"))
}

/// Snapshot the Web IDL dictionary once, before examining key material.
#[derive(Default)]
struct Jwk {
    fields: std::collections::BTreeMap<&'static str, String>,
    ext: Option<bool>,
    ops: Option<Vec<String>>,
}

impl Jwk {
    fn read(cx: &mut Cx<'_>, object: &Value) -> Result<Self> {
        let mut jwk = Self::default();
        for field in [
            "alg", "crv", "d", "dp", "dq", "e", "ext", "k", "key_ops", "kty", "n", "oth", "p",
            "priv", "pub", "q", "qi", "use", "x", "y",
        ] {
            let value = cx.script.get_property(object, field)?;
            if matches!(value, Value::Undefined) {
                continue;
            }
            match field {
                "key_ops" => jwk.ops = Some(cx.script.to_string_sequence(&value)?),
                "ext" => {
                    jwk.ext = Some(match value {
                        Value::Bool(b) => b,
                        Value::Null => false,
                        Value::Number(n) => n != 0.0 && !n.is_nan(),
                        Value::String(s) => !s.is_empty(),
                        _ => true,
                    })
                }
                "oth" => return Err(data_error("multi-prime RSA keys are unsupported")),
                _ => {
                    jwk.fields.insert(field, cx.script.to_dom_string(&value)?);
                }
            }
        }
        Ok(jwk)
    }
    fn get(&self, field: &str) -> Option<&str> {
        self.fields.get(field).map(String::as_str)
    }
    fn required(&self, field: &str) -> Result<Vec<u8>> {
        unb64(
            self.get(field)
                .ok_or_else(|| data_error(format!("missing {field}")))?,
        )
    }
    fn validate(&self, kty: &str, usage: &str, extractable: bool, usages: &[String]) -> Result<()> {
        if self.get("kty") != Some(kty)
            || (extractable && self.ext == Some(false))
            || (!usages.is_empty() && self.get("use").is_some_and(|u| u != usage))
        {
            return Err(data_error("incompatible JWK parameters"));
        }
        if let Some(ops) = &self.ops {
            let mut seen = std::collections::HashSet::new();
            if ops.iter().any(|op| !seen.insert(op)) || usages.iter().any(|u| !seen.contains(u)) {
                return Err(data_error("duplicate or missing JWK key operation"));
            }
        }
        Ok(())
    }
    fn check_alg(&self, expected: &str) -> Result<()> {
        if self
            .get("alg")
            .is_some_and(|alg| alg != expected && !(expected == "Ed25519" && alg == "EdDSA"))
        {
            return Err(data_error("incorrect JWK algorithm"));
        }
        Ok(())
    }
}

fn jwk_record(fields: Vec<(&str, Value)>) -> Value {
    Value::Record(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

// ------------------------------------------------------------------- DER

/// A minimal DER writer for the OKP key formats, whose crates do not
/// offer PKCS#8.
fn der_len(len: usize) -> Vec<u8> {
    if len < 128 {
        vec![len as u8]
    } else if len < 256 {
        vec![0x81, len as u8]
    } else {
        vec![0x82, (len >> 8) as u8, len as u8]
    }
}

fn der(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend(der_len(body.len()));
    out.extend_from_slice(body);
    out
}

/// `AlgorithmIdentifier` of an OKP curve: Ed25519 is 1.3.101.112, X25519
/// is 1.3.101.110.
fn okp_algorithm(x25519: bool) -> Vec<u8> {
    der(
        0x30,
        &der(0x06, &[0x2b, 0x65, if x25519 { 0x6e } else { 0x70 }]),
    )
}

fn okp_pkcs8(x25519: bool, secret: &[u8; 32]) -> Vec<u8> {
    let mut body = der(0x02, &[0]);
    body.extend(okp_algorithm(x25519));
    body.extend(der(0x04, &der(0x04, secret)));
    der(0x30, &body)
}

fn okp_spki(x25519: bool, public: &[u8; 32]) -> Vec<u8> {
    let mut body = okp_algorithm(x25519);
    let mut bits = vec![0u8];
    bits.extend_from_slice(public);
    body.extend(der(0x03, &bits));
    der(0x30, &body)
}

/// Reads the 32 key bytes out of an OKP PKCS#8 or SPKI document, checking
/// the curve.
fn okp_from_der(x25519: bool, der_bytes: &[u8], private: bool) -> Result<[u8; 32]> {
    // These RFC 8410 encodings have a fixed prefix. Reject trailing
    // data, non-canonical lengths, parameters and nested lookalike OIDs.
    let key: [u8; 32] = der_bytes
        .last_chunk()
        .copied()
        .ok_or_else(|| data_error("truncated key"))?;
    let expected = if private {
        okp_pkcs8(x25519, &key)
    } else {
        okp_spki(x25519, &key)
    };
    if expected != der_bytes {
        return Err(data_error("invalid key encoding or curve"));
    }
    Ok(key)
}

// ------------------------------------------------------------ EC helpers

mod ec {
    use super::p521;
    use super::{Curve, Result, data_error, operation};
    use ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
    use p256::elliptic_curve::sec1::ToEncodedPoint as _;

    pub fn generate(curve: Curve) -> Result<(Vec<u8>, Vec<u8>)> {
        let mut rng = crate::crypto::RealmRng;
        Ok(match curve {
            Curve::P521 => return p521::generate(),
            Curve::P256 => {
                let secret = p256::SecretKey::random(&mut rng);
                let point = secret.public_key().to_encoded_point(false);
                (secret.to_bytes().to_vec(), point.as_bytes().to_vec())
            }
            Curve::P384 => {
                let secret = p384::SecretKey::random(&mut rng);
                let point = secret.public_key().to_encoded_point(false);
                (secret.to_bytes().to_vec(), point.as_bytes().to_vec())
            }
        })
    }

    /// The public point of a scalar.
    pub fn public_of(curve: Curve, scalar: &[u8]) -> Result<Vec<u8>> {
        Ok(match curve {
            Curve::P521 => p521::public(scalar)?,
            Curve::P256 => p256::SecretKey::from_slice(scalar)
                .map_err(|_| data_error("the private key is not valid"))?
                .public_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
            Curve::P384 => p384::SecretKey::from_slice(scalar)
                .map_err(|_| data_error("the private key is not valid"))?
                .public_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
        })
    }

    /// Validates a point and returns it uncompressed.
    pub fn normalize_point(curve: Curve, point: &[u8]) -> Result<Vec<u8>> {
        Ok(match curve {
            Curve::P521 => p521::normalize(point)?,
            Curve::P256 => p256::PublicKey::from_sec1_bytes(point)
                .map_err(|_| data_error("the public key is not a point on the curve"))?
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
            Curve::P384 => p384::PublicKey::from_sec1_bytes(point)
                .map_err(|_| data_error("the public key is not a point on the curve"))?
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
        })
    }

    /// The x and y coordinates of an uncompressed point.
    pub fn coordinates(curve: Curve, point: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let n = curve.field_bytes();
        (point[1..1 + n].to_vec(), point[1 + n..1 + 2 * n].to_vec())
    }

    pub fn sign(curve: Curve, scalar: &[u8], digest: &[u8]) -> Result<Vec<u8>> {
        Ok(match curve {
            Curve::P521 => p521::sign(scalar, digest)?,
            Curve::P256 => {
                let key = p256::ecdsa::SigningKey::from_slice(scalar)
                    .map_err(|_| operation("the signing key is not valid"))?;
                let signature: p256::ecdsa::Signature = key
                    .sign_prehash(digest)
                    .map_err(|e| operation(format!("signing failed: {e}")))?;
                signature.to_bytes().to_vec()
            }
            Curve::P384 => {
                let key = p384::ecdsa::SigningKey::from_slice(scalar)
                    .map_err(|_| operation("the signing key is not valid"))?;
                let signature: p384::ecdsa::Signature = key
                    .sign_prehash(digest)
                    .map_err(|e| operation(format!("signing failed: {e}")))?;
                signature.to_bytes().to_vec()
            }
        })
    }

    pub fn verify(curve: Curve, point: &[u8], digest: &[u8], signature: &[u8]) -> bool {
        match curve {
            Curve::P521 => p521::verify(point, digest, signature),
            Curve::P256 => {
                let Ok(key) = p256::ecdsa::VerifyingKey::from_sec1_bytes(point) else {
                    return false;
                };
                let Ok(signature) = p256::ecdsa::Signature::from_slice(signature) else {
                    return false;
                };
                key.verify_prehash(digest, &signature).is_ok()
            }
            Curve::P384 => {
                let Ok(key) = p384::ecdsa::VerifyingKey::from_sec1_bytes(point) else {
                    return false;
                };
                let Ok(signature) = p384::ecdsa::Signature::from_slice(signature) else {
                    return false;
                };
                key.verify_prehash(digest, &signature).is_ok()
            }
        }
    }

    pub fn agree(curve: Curve, scalar: &[u8], point: &[u8]) -> Result<Vec<u8>> {
        Ok(match curve {
            Curve::P521 => p521::agree(scalar, point)?,
            Curve::P256 => {
                let secret = p256::SecretKey::from_slice(scalar)
                    .map_err(|_| operation("the private key is not valid"))?;
                let public = p256::PublicKey::from_sec1_bytes(point)
                    .map_err(|_| operation("the public key is not valid"))?;
                p256::ecdh::diffie_hellman(secret.to_nonzero_scalar(), public.as_affine())
                    .raw_secret_bytes()
                    .to_vec()
            }
            Curve::P384 => {
                let secret = p384::SecretKey::from_slice(scalar)
                    .map_err(|_| operation("the private key is not valid"))?;
                let public = p384::PublicKey::from_sec1_bytes(point)
                    .map_err(|_| operation("the public key is not valid"))?;
                p384::ecdh::diffie_hellman(secret.to_nonzero_scalar(), public.as_affine())
                    .raw_secret_bytes()
                    .to_vec()
            }
        })
    }

    pub fn private_pkcs8(curve: Curve, scalar: &[u8]) -> Result<Vec<u8>> {
        use p256::pkcs8::EncodePrivateKey as _;
        Ok(match curve {
            Curve::P521 => p521::private(scalar)?,
            Curve::P256 => p256::SecretKey::from_slice(scalar)
                .map_err(|_| operation("the private key is not valid"))?
                .to_pkcs8_der()
                .map_err(|e| operation(format!("encoding failed: {e}")))?
                .as_bytes()
                .to_vec(),
            Curve::P384 => p384::SecretKey::from_slice(scalar)
                .map_err(|_| operation("the private key is not valid"))?
                .to_pkcs8_der()
                .map_err(|e| operation(format!("encoding failed: {e}")))?
                .as_bytes()
                .to_vec(),
        })
    }

    pub fn private_from_pkcs8(curve: Curve, der: &[u8]) -> Result<Vec<u8>> {
        use p256::pkcs8::DecodePrivateKey as _;
        Ok(match curve {
            Curve::P521 => p521::read_private(der)?,
            Curve::P256 => p256::SecretKey::from_pkcs8_der(der)
                .map_err(|_| data_error("the PKCS#8 key is not a P-256 key"))?
                .to_bytes()
                .to_vec(),
            Curve::P384 => p384::SecretKey::from_pkcs8_der(der)
                .map_err(|_| data_error("the PKCS#8 key is not a P-384 key"))?
                .to_bytes()
                .to_vec(),
        })
    }

    pub fn public_spki(curve: Curve, point: &[u8]) -> Result<Vec<u8>> {
        use p256::pkcs8::EncodePublicKey as _;
        Ok(match curve {
            Curve::P521 => p521::spki(point),
            Curve::P256 => p256::PublicKey::from_sec1_bytes(point)
                .map_err(|_| operation("the public key is not valid"))?
                .to_public_key_der()
                .map_err(|e| operation(format!("encoding failed: {e}")))?
                .as_bytes()
                .to_vec(),
            Curve::P384 => p384::PublicKey::from_sec1_bytes(point)
                .map_err(|_| operation("the public key is not valid"))?
                .to_public_key_der()
                .map_err(|e| operation(format!("encoding failed: {e}")))?
                .as_bytes()
                .to_vec(),
        })
    }

    pub fn public_from_spki(curve: Curve, der: &[u8]) -> Result<Vec<u8>> {
        use p256::pkcs8::DecodePublicKey as _;
        Ok(match curve {
            Curve::P521 => p521::read_spki(der)?,
            Curve::P256 => p256::PublicKey::from_public_key_der(der)
                .map_err(|_| data_error("the SPKI key is not a P-256 key"))?
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
            Curve::P384 => p384::PublicKey::from_public_key_der(der)
                .map_err(|_| data_error("the SPKI key is not a P-384 key"))?
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
        })
    }
}

// ----------------------------------------------------------- RSA helpers

mod rsa_ops {
    use super::{Hash, Result, data_error, operation};
    use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey};
    use rsa::traits::{PrivateKeyParts, PublicKeyParts};
    use rsa::{BigUint, Oaep, Pkcs1v15Sign, Pss, RsaPrivateKey, RsaPublicKey};
    use sha1::Sha1;
    use sha2::{Sha256, Sha384, Sha512};

    pub fn generate(bits: usize, exponent: &[u8]) -> Result<RsaPrivateKey> {
        let e = BigUint::from_bytes_be(exponent);
        let mut rng = crate::crypto::RealmRng;
        RsaPrivateKey::new_with_exp(&mut rng, bits, &e)
            .map_err(|e| operation(format!("RSA key generation failed: {e}")))
    }

    pub fn pkcs1v15_sign(key: &RsaPrivateKey, hash: Hash, digest: &[u8]) -> Result<Vec<u8>> {
        let scheme = match hash {
            Hash::Sha1 => Pkcs1v15Sign::new::<Sha1>(),
            Hash::Sha256 => Pkcs1v15Sign::new::<Sha256>(),
            Hash::Sha384 => Pkcs1v15Sign::new::<Sha384>(),
            Hash::Sha512 => Pkcs1v15Sign::new::<Sha512>(),
        };
        key.sign(scheme, digest)
            .map_err(|e| operation(format!("signing failed: {e}")))
    }

    pub fn pkcs1v15_verify(
        key: &RsaPublicKey,
        hash: Hash,
        digest: &[u8],
        signature: &[u8],
    ) -> bool {
        let scheme = match hash {
            Hash::Sha1 => Pkcs1v15Sign::new::<Sha1>(),
            Hash::Sha256 => Pkcs1v15Sign::new::<Sha256>(),
            Hash::Sha384 => Pkcs1v15Sign::new::<Sha384>(),
            Hash::Sha512 => Pkcs1v15Sign::new::<Sha512>(),
        };
        key.verify(scheme, digest, signature).is_ok()
    }

    pub fn pss_sign(
        key: &RsaPrivateKey,
        hash: Hash,
        salt: usize,
        digest: &[u8],
    ) -> Result<Vec<u8>> {
        if salt.saturating_add(digest.len() + 2) > key.size() {
            return Err(operation("RSA-PSS salt too long"));
        }
        let scheme = match hash {
            Hash::Sha1 => Pss::new_with_salt::<Sha1>(salt),
            Hash::Sha256 => Pss::new_with_salt::<Sha256>(salt),
            Hash::Sha384 => Pss::new_with_salt::<Sha384>(salt),
            Hash::Sha512 => Pss::new_with_salt::<Sha512>(salt),
        };
        let mut rng = crate::crypto::RealmRng;
        key.sign_with_rng(&mut rng, scheme, digest)
            .map_err(|e| operation(format!("signing failed: {e}")))
    }

    pub fn pss_verify(
        key: &RsaPublicKey,
        hash: Hash,
        salt: usize,
        digest: &[u8],
        signature: &[u8],
    ) -> bool {
        if salt.saturating_add(digest.len() + 2) > key.size() {
            return false;
        }
        let scheme = match hash {
            Hash::Sha1 => Pss::new_with_salt::<Sha1>(salt),
            Hash::Sha256 => Pss::new_with_salt::<Sha256>(salt),
            Hash::Sha384 => Pss::new_with_salt::<Sha384>(salt),
            Hash::Sha512 => Pss::new_with_salt::<Sha512>(salt),
        };
        key.verify(scheme, digest, signature).is_ok()
    }

    fn oaep(hash: Hash, label: Option<Vec<u8>>) -> Oaep {
        let mut scheme = match hash {
            Hash::Sha1 => Oaep::new::<Sha1>(),
            Hash::Sha256 => Oaep::new::<Sha256>(),
            Hash::Sha384 => Oaep::new::<Sha384>(),
            Hash::Sha512 => Oaep::new::<Sha512>(),
        };
        // rsa 0.9 accepts only a String label, but hashes it by updating
        // this fresh digest and then finalizing. Absorb the actual octets
        // here and leave its text suffix empty. MGF1 has a separate digest.
        if let Some(label) = label {
            scheme.digest.update(&label);
        }
        scheme
    }

    pub fn oaep_encrypt(
        key: &RsaPublicKey,
        hash: Hash,
        label: Option<Vec<u8>>,
        data: &[u8],
    ) -> Result<Vec<u8>> {
        let mut rng = crate::crypto::RealmRng;
        let scheme = oaep(hash, label);
        if data.len() + 2 * scheme.digest.output_size() + 2 > key.size() {
            return Err(operation("message too long for RSA-OAEP"));
        }
        key.encrypt(&mut rng, scheme, data)
            .map_err(|e| operation(format!("encryption failed: {e}")))
    }

    pub fn oaep_decrypt(
        key: &RsaPrivateKey,
        hash: Hash,
        label: Option<Vec<u8>>,
        data: &[u8],
    ) -> Result<Vec<u8>> {
        if data.len() != key.size() {
            return Err(operation("decryption failed"));
        }
        key.decrypt_blinded(&mut crate::crypto::RealmRng, oaep(hash, label), data)
            .map_err(|_| operation("decryption failed"))
    }

    pub fn private_pkcs8(key: &RsaPrivateKey) -> Result<Vec<u8>> {
        Ok(key
            .to_pkcs8_der()
            .map_err(|e| operation(format!("encoding failed: {e}")))?
            .as_bytes()
            .to_vec())
    }

    pub fn private_from_pkcs8(der: &[u8]) -> Result<RsaPrivateKey> {
        RsaPrivateKey::from_pkcs8_der(der)
            .map_err(|_| data_error("the PKCS#8 key is not an RSA key"))
    }

    pub fn public_spki(key: &RsaPublicKey) -> Result<Vec<u8>> {
        Ok(key
            .to_public_key_der()
            .map_err(|e| operation(format!("encoding failed: {e}")))?
            .as_bytes()
            .to_vec())
    }

    pub fn public_from_spki(der: &[u8]) -> Result<RsaPublicKey> {
        RsaPublicKey::from_public_key_der(der)
            .map_err(|_| data_error("the SPKI key is not an RSA key"))
    }

    pub fn public_jwk(key: &RsaPublicKey) -> (Vec<u8>, Vec<u8>) {
        (key.n().to_bytes_be(), key.e().to_bytes_be())
    }

    /// `n, e, d, p, q, dp, dq, qi`.
    pub fn private_jwk(key: &RsaPrivateKey) -> Vec<Vec<u8>> {
        let primes = key.primes();
        let (p, q) = (primes[0].clone(), primes[1].clone());
        let dp = key.dp().cloned().unwrap_or_else(|| key.d() % (&p - 1u32));
        let dq = key.dq().cloned().unwrap_or_else(|| key.d() % (&q - 1u32));
        let qi = key
            .qinv()
            .map(|qi| qi.to_biguint().unwrap_or_default())
            .unwrap_or_default();
        vec![
            key.n().to_bytes_be(),
            key.e().to_bytes_be(),
            key.d().to_bytes_be(),
            p.to_bytes_be(),
            q.to_bytes_be(),
            dp.to_bytes_be(),
            dq.to_bytes_be(),
            qi.to_bytes_be(),
        ]
    }

    pub fn private_from_parts(
        n: &[u8],
        e: &[u8],
        d: &[u8],
        p: &[u8],
        q: &[u8],
    ) -> Result<RsaPrivateKey> {
        let p = BigUint::from_bytes_be(p);
        let q = BigUint::from_bytes_be(q);
        if p <= BigUint::from(1u8) || q <= BigUint::from(1u8) || p == q {
            return Err(data_error("invalid RSA factors"));
        }
        RsaPrivateKey::from_components(
            BigUint::from_bytes_be(n),
            BigUint::from_bytes_be(e),
            BigUint::from_bytes_be(d),
            vec![p, q],
        )
        .map_err(|_| data_error("the RSA JWK is not consistent"))
    }

    pub fn public_from_parts(n: &[u8], e: &[u8]) -> Result<RsaPublicKey> {
        RsaPublicKey::new(BigUint::from_bytes_be(n), BigUint::from_bytes_be(e))
            .map_err(|_| data_error("the RSA JWK is not valid"))
    }

    pub fn modulus_bits(key: &RsaPublicKey) -> u32 {
        key.n().bits() as u32
    }

    pub fn exponent(key: &RsaPublicKey) -> Vec<u8> {
        key.e().to_bytes_be()
    }
}

// ----------------------------------------------------------- AES helpers

fn aes_key_length(key: &[u8]) -> Result<()> {
    if matches!(key.len(), 16 | 24 | 32) {
        Ok(())
    } else {
        Err(data_error("an AES key must be 128, 192 or 256 bits"))
    }
}

fn ghash_mul(x: u128, y: u128) -> u128 {
    let mut z = 0u128;
    let mut v = y;
    for i in 0..128 {
        z ^= v & 0u128.wrapping_sub((x >> (127 - i)) & 1);
        let lsb = v & 1;
        v >>= 1;
        v ^= 0xe100_0000_0000_0000_0000_0000_0000_0000 & 0u128.wrapping_sub(lsb);
    }
    z
}

fn ghash_update(y: &mut u128, h: u128, data: &[u8]) {
    let mut chunks = data.chunks_exact(16);
    for chunk in &mut chunks {
        let block = u128::from_be_bytes(chunk.try_into().unwrap());
        *y = ghash_mul(*y ^ block, h);
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut padded = [0u8; 16];
        padded[..rem.len()].copy_from_slice(rem);
        *y = ghash_mul(*y ^ u128::from_be_bytes(padded), h);
    }
}

fn gcm_inc32(ctr: &mut [u8; 16]) {
    let n = u32::from_be_bytes([ctr[12], ctr[13], ctr[14], ctr[15]]).wrapping_add(1);
    ctr[12..16].copy_from_slice(&n.to_be_bytes());
}

fn aes_gcm_nist<C>(
    key: &[u8],
    iv: &[u8],
    aad: &[u8],
    data: &[u8],
    tag_len: usize,
    encrypt: bool,
) -> Result<Vec<u8>>
where
    C: cipher::BlockEncrypt
        + cipher::KeyInit
        + cipher::BlockSizeUser<BlockSize = aes_gcm::aead::consts::U16>,
{
    let block_cipher = C::new_from_slice(key).map_err(|_| operation("bad key"))?;
    let encrypt_block = |blk: [u8; 16]| -> [u8; 16] {
        let mut g = cipher::generic_array::GenericArray::from(blk);
        block_cipher.encrypt_block(&mut g);
        g.into()
    };
    let h = u128::from_be_bytes(encrypt_block([0u8; 16]));
    let j0 = if iv.len() == 12 {
        let mut b = [0u8; 16];
        b[..12].copy_from_slice(iv);
        b[15] = 1;
        b
    } else {
        let mut y = 0u128;
        ghash_update(&mut y, h, iv);
        let mut lb = [0u8; 16];
        lb[8..16].copy_from_slice(&((iv.len() as u64).wrapping_mul(8)).to_be_bytes());
        y = ghash_mul(y ^ u128::from_be_bytes(lb), h);
        y.to_be_bytes()
    };
    let gctr = |input: &[u8]| -> Vec<u8> {
        let mut out = input.to_vec();
        let mut ctr = j0;
        gcm_inc32(&mut ctr);
        for chunk in out.chunks_mut(16) {
            let ks = encrypt_block(ctr);
            for (b, k) in chunk.iter_mut().zip(ks) {
                *b ^= k;
            }
            gcm_inc32(&mut ctr);
        }
        out
    };
    let tag_mask = u128::from_be_bytes(encrypt_block(j0));
    let compute_tag = |ciphertext: &[u8]| -> [u8; 16] {
        let mut y = 0u128;
        ghash_update(&mut y, h, aad);
        ghash_update(&mut y, h, ciphertext);
        let mut lb = [0u8; 16];
        lb[..8].copy_from_slice(&((aad.len() as u64).wrapping_mul(8)).to_be_bytes());
        lb[8..16].copy_from_slice(&((ciphertext.len() as u64).wrapping_mul(8)).to_be_bytes());
        y = ghash_mul(y ^ u128::from_be_bytes(lb), h);
        (y ^ tag_mask).to_be_bytes()
    };
    if encrypt {
        let mut out = gctr(data);
        let full_tag = compute_tag(&out);
        out.extend_from_slice(&full_tag[..tag_len]);
        Ok(out)
    } else {
        if data.len() < tag_len {
            return Err(operation("AES-GCM failed: ciphertext shorter than tag"));
        }
        let (ct, provided) = data.split_at(data.len() - tag_len);
        let full_tag = compute_tag(ct);
        let diff = provided
            .iter()
            .zip(&full_tag[..tag_len])
            .fold(0u8, |acc, (&a, &b)| acc | (a ^ b));
        if diff != 0 {
            return Err(operation("AES-GCM failed: the data or tag is wrong"));
        }
        Ok(gctr(ct))
    }
}

fn aes_gcm_tag_length(cx: &mut Cx<'_>, params: &Params) -> Result<usize> {
    let bits = params.uint(cx, "tagLength", 255)?.unwrap_or(128);
    match bits {
        32 | 64 | 96 | 104 | 112 | 120 | 128 => Ok((bits / 8) as usize),
        _ => Err(operation("invalid AES-GCM tagLength")),
    }
}

fn aes_gcm(
    key: &[u8],
    iv: &[u8],
    aad: &[u8],
    data: &[u8],
    tag_len: usize,
    encrypt: bool,
) -> Result<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    if iv.is_empty() {
        return Err(operation("AES-GCM IV must not be empty"));
    }
    if iv.len() == 12 && tag_len == 16 {
        let nonce = aes_gcm::Nonce::from_slice(iv);
        let payload = Payload { msg: data, aad };
        macro_rules! run {
            ($cipher:ty) => {{
                let cipher = <$cipher>::new_from_slice(key).map_err(|_| operation("bad key"))?;
                if encrypt {
                    cipher.encrypt(nonce, payload)
                } else {
                    cipher.decrypt(nonce, payload)
                }
                .map_err(|_| operation("AES-GCM failed: the data or tag is wrong"))
            }};
        }
        return match key.len() {
            16 => run!(aes_gcm::Aes128Gcm),
            24 => run!(aes_gcm::AesGcm<aes::Aes192, aes_gcm::aead::consts::U12>),
            32 => run!(aes_gcm::Aes256Gcm),
            _ => Err(operation("bad key length")),
        };
    }
    match key.len() {
        16 => aes_gcm_nist::<aes::Aes128>(key, iv, aad, data, tag_len, encrypt),
        24 => aes_gcm_nist::<aes::Aes192>(key, iv, aad, data, tag_len, encrypt),
        32 => aes_gcm_nist::<aes::Aes256>(key, iv, aad, data, tag_len, encrypt),
        _ => Err(operation("bad key length")),
    }
}

fn aes_cbc(key: &[u8], iv: &[u8], data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    use cipher::block_padding::NoPadding;
    if iv.len() != 16 {
        return Err(operation("an AES-CBC IV must be 16 bytes"));
    }
    if encrypt {
        // PKCS#7 padding, always at least one byte.
        let pad = 16 - data.len() % 16;
        let mut buf = data.to_vec();
        buf.extend(std::iter::repeat_n(pad as u8, pad));
        let len = buf.len();
        macro_rules! run {
            ($c:ty) => {{
                let enc = cbc::Encryptor::<$c>::new_from_slices(key, iv)
                    .map_err(|_| operation("bad key"))?;
                enc.encrypt_padded_mut::<NoPadding>(&mut buf, len)
                    .map_err(|_| operation("encryption failed"))?;
            }};
        }
        match key.len() {
            16 => run!(aes::Aes128),
            24 => run!(aes::Aes192),
            32 => run!(aes::Aes256),
            _ => return Err(operation("bad key length")),
        }
        Ok(buf)
    } else {
        if data.is_empty() || !data.len().is_multiple_of(16) {
            return Err(operation("the data is not a whole number of blocks"));
        }
        let mut buf = data.to_vec();
        macro_rules! run {
            ($c:ty) => {{
                let dec = cbc::Decryptor::<$c>::new_from_slices(key, iv)
                    .map_err(|_| operation("bad key"))?;
                dec.decrypt_padded_mut::<NoPadding>(&mut buf)
                    .map_err(|_| operation("decryption failed"))?;
            }};
        }
        match key.len() {
            16 => run!(aes::Aes128),
            24 => run!(aes::Aes192),
            32 => run!(aes::Aes256),
            _ => return Err(operation("bad key length")),
        }
        // Inspect the entire last block even for invalid padding.
        let pad = buf[buf.len() - 1];
        let mut invalid = u8::from(pad == 0 || pad > 16);
        for (i, &value) in buf.iter().rev().take(16).enumerate() {
            invalid |= (pad ^ value) & 0u8.wrapping_sub(u8::from((i as u8) < pad));
        }
        if invalid != 0 {
            return Err(operation("the padding is wrong"));
        }
        buf.truncate(buf.len() - usize::from(pad));
        Ok(buf)
    }
}

fn aes_ctr(key: &[u8], counter: &[u8], length: u32, data: &[u8]) -> Result<Vec<u8>> {
    use cipher::{BlockEncrypt, KeyInit};
    let initial = u128::from_be_bytes(
        counter
            .try_into()
            .map_err(|_| operation("an AES-CTR counter must be 16 bytes"))?,
    );
    if !(1..=128).contains(&length) {
        return Err(operation("invalid counter length"));
    }
    let mask = u128::MAX >> (128 - length);
    if data.len().div_ceil(16).saturating_sub(1) as u128 > mask {
        return Err(operation("AES-CTR would repeat a counter block"));
    }
    let mut out = data.to_vec();
    macro_rules! run {
        ($aes:ty) => {{
            let cipher = <$aes>::new_from_slice(key).map_err(|_| operation("invalid AES key"))?;
            for (index, chunk) in out.chunks_mut(16).enumerate() {
                let value = (initial & !mask) | (initial.wrapping_add(index as u128) & mask);
                let mut block = value.to_be_bytes().into();
                cipher.encrypt_block(&mut block);
                for (b, k) in chunk.iter_mut().zip(block) {
                    *b ^= k;
                }
            }
        }};
    }
    match key.len() {
        16 => run!(aes::Aes128),
        24 => run!(aes::Aes192),
        32 => run!(aes::Aes256),
        _ => return Err(operation("invalid AES key")),
    }
    Ok(out)
}

// -------------------------------------------------------------- the API

fn settle(cx: &mut Cx<'_>, result: Result<Value>) -> PromiseRef {
    let promise = cx.script.new_promise();
    match result {
        Ok(value) => cx.script.resolve_promise(&promise, value),
        Err(e) => cx.script.reject_promise(&promise, e),
    }
    promise
}

fn aes_kw_block<C>(key: &[u8], data: &[u8], wrap: bool) -> Result<Vec<u8>>
where
    C: cipher::BlockEncrypt
        + cipher::BlockDecrypt
        + cipher::KeyInit
        + cipher::BlockSizeUser<BlockSize = aes_gcm::aead::consts::U16>,
{
    const IV: u64 = 0xA6A6_A6A6_A6A6_A6A6;
    let cipher = C::new_from_slice(key).map_err(|_| operation("bad key"))?;
    if wrap {
        if data.len() < 16 || !data.len().is_multiple_of(8) {
            return Err(operation(
                "AES-KW input must be a multiple of 8 bytes and at least 16 bytes",
            ));
        }
        let n = data.len() / 8;
        let mut a = IV;
        let mut r: Vec<[u8; 8]> = data
            .chunks_exact(8)
            .map(|c| c.try_into().unwrap())
            .collect();
        for j in 0..6u64 {
            for (i, slot) in r.iter_mut().enumerate() {
                let mut blk = [0u8; 16];
                blk[..8].copy_from_slice(&a.to_be_bytes());
                blk[8..].copy_from_slice(slot);
                let mut g = cipher::generic_array::GenericArray::from(blk);
                cipher.encrypt_block(&mut g);
                let out: [u8; 16] = g.into();
                let t = (n as u64) * j + (i as u64) + 1;
                a = u64::from_be_bytes(out[..8].try_into().unwrap()) ^ t;
                slot.copy_from_slice(&out[8..]);
            }
        }
        let mut out = Vec::with_capacity(data.len() + 8);
        out.extend_from_slice(&a.to_be_bytes());
        for slot in r {
            out.extend_from_slice(&slot);
        }
        Ok(out)
    } else {
        if data.len() < 24 || !data.len().is_multiple_of(8) {
            return Err(operation(
                "AES-KW ciphertext must be a multiple of 8 bytes and at least 24 bytes",
            ));
        }
        let n = data.len() / 8 - 1;
        let mut a = u64::from_be_bytes(data[..8].try_into().unwrap());
        let mut r: Vec<[u8; 8]> = data[8..]
            .chunks_exact(8)
            .map(|c| c.try_into().unwrap())
            .collect();
        for j in (0..6u64).rev() {
            for i in (0..n).rev() {
                let t = (n as u64) * j + (i as u64) + 1;
                let mut blk = [0u8; 16];
                blk[..8].copy_from_slice(&(a ^ t).to_be_bytes());
                blk[8..].copy_from_slice(&r[i]);
                let mut g = cipher::generic_array::GenericArray::from(blk);
                cipher.decrypt_block(&mut g);
                let out: [u8; 16] = g.into();
                a = u64::from_be_bytes(out[..8].try_into().unwrap());
                r[i].copy_from_slice(&out[8..]);
            }
        }
        if !constant_time_eq(&a.to_be_bytes(), &IV.to_be_bytes()) {
            return Err(operation("AES-KW integrity check failed"));
        }
        let mut out = Vec::with_capacity(n * 8);
        for slot in r {
            out.extend_from_slice(&slot);
        }
        Ok(out)
    }
}

fn aes_kw(key: &[u8], data: &[u8], wrap: bool) -> Result<Vec<u8>> {
    match key.len() {
        16 => aes_kw_block::<aes::Aes128>(key, data, wrap),
        24 => aes_kw_block::<aes::Aes192>(key, data, wrap),
        32 => aes_kw_block::<aes::Aes256>(key, data, wrap),
        _ => Err(operation("bad key length")),
    }
}

fn is_aes(name: &str) -> bool {
    matches!(
        name.to_ascii_uppercase().as_str(),
        "AES-GCM" | "AES-CBC" | "AES-CTR" | "AES-KW" | "AES-OCB"
    )
}

fn aes_allowed_usages(name: &str) -> &'static [&'static str] {
    if name.eq_ignore_ascii_case("AES-KW") {
        &["wrapKey", "unwrapKey"]
    } else {
        &["encrypt", "decrypt", "wrapKey", "unwrapKey"]
    }
}

fn canonical(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    match upper.as_str() {
        "RSASSA-PKCS1-V1_5" => "RSASSA-PKCS1-v1_5".to_string(),
        "CHACHA20-POLY1305" => "ChaCha20-Poly1305".into(),
        "ARGON2D" => "Argon2d".into(),
        "ARGON2I" => "Argon2i".into(),
        "ARGON2ID" => "Argon2id".into(),
        "ED25519" => "Ed25519".to_string(),
        other => other.to_string(),
    }
}

fn require_nonempty(usages: &[String]) -> Result<()> {
    if usages.is_empty() {
        return Err(Exception::dom(
            "SyntaxError",
            "secret and private keys require usages",
        ));
    }
    Ok(())
}

fn validate_rsa_params(bits: u32, exponent: &[u8]) -> Result<Vec<u8>> {
    if !(1024..=4096).contains(&bits) || !bits.is_multiple_of(8) {
        return Err(operation("unsupported RSA modulus length"));
    }
    let e = &exponent[exponent.iter().take_while(|&&b| b == 0).count()..];
    if !matches!(e, [3] | [1, 0, 1]) {
        return Err(operation("unsupported RSA public exponent"));
    }
    Ok(e.to_vec())
}

fn generate_key(
    cx: &mut Cx<'_>,
    params: Params,
    extractable: bool,
    usages: Vec<String>,
) -> Result<Value> {
    let name = canonical(&params.name);
    match name.as_str() {
        n if SeedAlgorithm::parse(n).is_some() => {
            let scheme = SeedAlgorithm::parse(n).unwrap();
            let usages = check_usages(
                &usages,
                &[scheme.usages(false), scheme.usages(true)].concat(),
            )?;
            let (pu, pr): (Vec<_>, Vec<_>) = usages
                .into_iter()
                .partition(|u| scheme.usages(false).contains(&u.as_str()));
            require_nonempty(&pr)?;
            let mut seed = vec![0; scheme.seed_len()];
            fill_random(&mut seed)?;
            let public = scheme.public(&seed)?;
            let algorithm = Algorithm::named(n);
            let pub_id = make_key(
                cx,
                "public",
                true,
                algorithm.clone(),
                pu,
                Material::SeedPair {
                    public: public.clone(),
                    seed: None,
                },
            );
            let priv_id = make_key(
                cx,
                "private",
                extractable,
                algorithm,
                pr,
                Material::SeedPair {
                    public,
                    seed: Some(seed),
                },
            );
            Ok(key_pair(pub_id, priv_id))
        }
        "ChaCha20-Poly1305" | "HMAC" | "KMAC128" | "KMAC256" => {
            let mut algorithm = Algorithm::named(&name);
            let (length, usages) = if name == "ChaCha20-Poly1305" {
                (256, check_usages(&usages, aes_allowed_usages(&name))?)
            } else {
                let default = match name.as_str() {
                    "KMAC128" => 128,
                    "KMAC256" => 256,
                    _ => {
                        let hash = params.required_hash(cx)?;
                        algorithm.hash = Some(hash);
                        hash.block_bits()
                    }
                };
                let length = params.uint(cx, "length", u32::MAX)?.unwrap_or(default);
                let usages = check_usages(&usages, &["sign", "verify"])?;
                if length == 0 {
                    return Err(operation("MAC key length cannot be zero"));
                }
                algorithm.length = Some(length);
                (length, usages)
            };
            require_nonempty(&usages)?;
            let mut bytes = vec![0; output_bytes(length)?];
            fill_random(&mut bytes)?;
            let last = bytes.last_mut().unwrap();
            *last &= 0xff << (8 - length % 8) % 8;
            Ok(Value::Object(make_key(
                cx,
                "secret",
                extractable,
                algorithm,
                usages,
                Material::Secret(bytes),
            )))
        }
        aes if is_aes(aes) => {
            let length = params.required_uint(cx, "length", 65535)?;
            let usages = check_usages(&usages, aes_allowed_usages(aes))?;
            if !matches!(length, 128 | 192 | 256) {
                return Err(operation("an AES key length must be 128, 192 or 256"));
            }
            if usages.is_empty() {
                return Err(Exception::dom("SyntaxError", "usages cannot be empty"));
            }
            let mut key = vec![0u8; (length / 8) as usize];
            fill_random(&mut key)?;
            let algorithm = Algorithm {
                length: Some(length),
                ..Algorithm::named(aes)
            };
            Ok(Value::Object(make_key(
                cx,
                "secret",
                extractable,
                algorithm,
                usages,
                Material::Secret(key),
            )))
        }
        "ECDSA" | "ECDH" => {
            let curve_name = params
                .string(cx, "namedCurve")?
                .ok_or_else(|| Exception::type_error("namedCurve is required"))?;
            let allowed: &[&str] = if name == "ECDSA" {
                &["sign", "verify"]
            } else {
                &["deriveKey", "deriveBits"]
            };
            let (public_usages, private_usages): (Vec<_>, Vec<_>) = check_usages(&usages, allowed)?
                .into_iter()
                .partition(|u| u == "verify");
            let curve = Curve::parse(&curve_name)?;
            require_nonempty(&private_usages)?;
            let (scalar, point) = ec::generate(curve)?;
            let algorithm = Algorithm {
                curve: Some(curve),
                ..Algorithm::named(&name)
            };
            let public = make_key(
                cx,
                "public",
                true,
                algorithm.clone(),
                public_usages,
                Material::EcPublic { curve, point },
            );
            let private = make_key(
                cx,
                "private",
                extractable,
                algorithm,
                private_usages,
                Material::EcPrivate { curve, scalar },
            );
            Ok(key_pair(public, private))
        }
        "RSASSA-PKCS1-v1_5" | "RSA-PSS" | "RSA-OAEP" => {
            let hash = params.required_hash(cx)?;
            let bits = params.required_uint(cx, "modulusLength", u32::MAX)?;
            let exponent = params.required_bytes(cx, "publicExponent")?;
            let allowed: &[&str] = if name == "RSA-OAEP" {
                &["encrypt", "decrypt", "wrapKey", "unwrapKey"]
            } else {
                &["sign", "verify"]
            };
            let usages = check_usages(&usages, allowed)?;
            let exponent = validate_rsa_params(bits, &exponent)?;
            let (public_usages, private_usages): (Vec<String>, Vec<String>) = usages
                .into_iter()
                .partition(|u| matches!(u.as_str(), "verify" | "encrypt" | "wrapKey"));
            if private_usages.is_empty() {
                return Err(Exception::dom(
                    "SyntaxError",
                    "private key usages cannot be empty",
                ));
            }
            let key = rsa_ops::generate(bits as usize, &exponent)?;
            let public = rsa::RsaPublicKey::from(&key);
            let algorithm = Algorithm {
                hash: Some(hash),
                modulus_length: Some(bits),
                public_exponent: Some(exponent),
                ..Algorithm::named(&name)
            };
            let public = make_key(
                cx,
                "public",
                true,
                algorithm.clone(),
                public_usages,
                Material::RsaPublic(public),
            );
            let private = make_key(
                cx,
                "private",
                extractable,
                algorithm,
                private_usages,
                Material::RsaPrivate(Box::new(key)),
            );
            Ok(key_pair(public, private))
        }
        "Ed25519" => {
            let usages = check_usages(&usages, &["sign", "verify"])?;
            let public_usages: Vec<String> =
                usages.iter().filter(|u| *u == "verify").cloned().collect();
            let private_usages: Vec<String> =
                usages.iter().filter(|u| *u == "sign").cloned().collect();
            if private_usages.is_empty() {
                return Err(Exception::dom(
                    "SyntaxError",
                    "private key usages cannot be empty",
                ));
            }
            let mut secret = [0u8; 32];
            fill_random(&mut secret)?;
            let public = ed25519_dalek::SigningKey::from_bytes(&secret)
                .verifying_key()
                .to_bytes();
            let algorithm = Algorithm::named("Ed25519");
            let public = make_key(
                cx,
                "public",
                true,
                algorithm.clone(),
                public_usages,
                Material::EdPublic(public),
            );
            let private = make_key(
                cx,
                "private",
                extractable,
                algorithm,
                private_usages,
                Material::EdPrivate(secret),
            );
            Ok(key_pair(public, private))
        }
        "X25519" => {
            let usages = check_usages(&usages, &["deriveKey", "deriveBits"])?;
            if usages.is_empty() {
                return Err(Exception::dom(
                    "SyntaxError",
                    "private key usages cannot be empty",
                ));
            }
            let mut secret = [0u8; 32];
            fill_random(&mut secret)?;
            let public =
                x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(secret)).to_bytes();
            let algorithm = Algorithm::named("X25519");
            let public = make_key(
                cx,
                "public",
                true,
                algorithm.clone(),
                Vec::new(),
                Material::XPublic(public),
            );
            let private = make_key(
                cx,
                "private",
                extractable,
                algorithm,
                usages,
                Material::XPrivate(secret),
            );
            Ok(key_pair(public, private))
        }
        other => Err(not_supported(format!(
            "the algorithm `{other}` is not supported"
        ))),
    }
}

fn key_pair(public: ObjectId, private: ObjectId) -> Value {
    Value::Record(vec![
        ("publicKey".to_string(), Value::Object(public)),
        ("privateKey".to_string(), Value::Object(private)),
    ])
}

// NIST algorithm OIDs have no parameters. The PKCS#8 key is the
// context-specific [0] seed alternative, not an expanded key.
fn seed_der(oid: [u8; 2], private: bool, key: &[u8]) -> Vec<u8> {
    let alg = der(0x30, &der(6, &[96, 134, 72, 1, 101, 3, 4, oid[0], oid[1]]));
    let body = if private {
        [der(2, &[0]), alg, der(4, &der(0x80, key))].concat()
    } else {
        [alg, der(3, &[&[0][..], key].concat())].concat()
    };
    der(0x30, &body)
}

fn parse_seed_der(oid: [u8; 2], private: bool, bytes: &[u8], size: usize) -> Result<Vec<u8>> {
    let key = bytes.get(bytes.len().saturating_sub(size)..).unwrap();
    if key.len() != size || bytes != seed_der(oid, private, key) {
        return Err(data_error("invalid key DER"));
    }
    Ok(key.to_vec())
}

fn validate_usage_names(usages: &[String]) -> Result<()> {
    for u in usages {
        if !matches!(
            u.as_str(),
            "encrypt"
                | "decrypt"
                | "sign"
                | "verify"
                | "deriveKey"
                | "deriveBits"
                | "wrapKey"
                | "unwrapKey"
                | "encapsulateKey"
                | "encapsulateBits"
                | "decapsulateKey"
                | "decapsulateBits"
        ) {
            return Err(Exception::type_error("unknown KeyUsage"));
        }
    }
    Ok(())
}

fn valid_format(format: &str) -> bool {
    matches!(
        format,
        "raw" | "raw-public" | "raw-secret" | "raw-seed" | "jwk" | "pkcs8" | "spki"
    )
}

fn raw_format<'a>(format: &'a str, name: &str) -> &'a str {
    match format {
        "raw-secret"
            if is_aes(name)
                || matches!(
                    name,
                    "HKDF" | "PBKDF2" | "HMAC" | "ChaCha20-Poly1305" | "KMAC128" | "KMAC256"
                ) =>
        {
            "raw"
        }
        "raw-public" if matches!(name, "Ed25519" | "X25519" | "ECDSA" | "ECDH") => "raw",
        _ => format,
    }
}

fn rsa_alg(name: &str, hash: Hash) -> String {
    match name {
        "RSASSA-PKCS1-v1_5" => format!("RS{}", hash.jwk_suffix()),
        "RSA-PSS" => format!("PS{}", hash.jwk_suffix()),
        _ if hash == Hash::Sha1 => "RSA-OAEP".to_string(),
        _ => format!("RSA-OAEP-{}", hash.jwk_suffix()),
    }
}

fn okp_public(x25519: bool, d: [u8; 32]) -> [u8; 32] {
    if x25519 {
        x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(d)).to_bytes()
    } else {
        ed25519_dalek::SigningKey::from_bytes(&d)
            .verifying_key()
            .to_bytes()
    }
}

fn import_key(
    cx: &mut Cx<'_>,
    format: &str,
    key_data: Value,
    params: Params,
    extractable: bool,
    usages: Vec<String>,
) -> Result<Value> {
    let name = canonical(&params.name);
    let format = raw_format(format, &name);
    let mut algorithm = Algorithm::named(&name);
    let mut length = None;
    if matches!(
        name.as_str(),
        "HMAC" | "RSA-OAEP" | "RSA-PSS" | "RSASSA-PKCS1-v1_5"
    ) {
        algorithm.hash = Some(params.required_hash(cx)?);
    }
    if matches!(name.as_str(), "HMAC" | "KMAC128" | "KMAC256") {
        length = params.uint(cx, "length", u32::MAX)?;
    }
    let named_curve = if matches!(name.as_str(), "ECDH" | "ECDSA") {
        Some(
            params
                .string(cx, "namedCurve")?
                .ok_or_else(|| Exception::type_error("namedCurve is required"))?,
        )
    } else {
        None
    };
    let jwk = if format == "jwk" {
        Jwk::read(cx, &key_data)?
    } else {
        Jwk::default()
    };
    let mut raw = || {
        cx.script
            .buffer_bytes(&key_data)
            .ok_or_else(|| Exception::type_error("expected key bytes"))
    };
    let private = format == "pkcs8" || jwk.get("d").is_some();
    let kind = if private { "private" } else { "public" };
    let unsupported = || not_supported(format!("unsupported {format} format for {name}"));
    let (kind, usages, material) = match name.as_str() {
        n if SeedAlgorithm::parse(n).is_some() => {
            let scheme = SeedAlgorithm::parse(n).unwrap();
            let private = format == "raw-seed" || format == "pkcs8" || jwk.get("priv").is_some();
            let usages = check_usages(&usages, scheme.usages(private))?;
            let key = match format {
                "raw-public" | "raw-seed" => raw()?,
                "spki" | "pkcs8" => parse_seed_der(
                    scheme.oid().ok_or_else(unsupported)?,
                    private,
                    &raw()?,
                    if private {
                        scheme.seed_len()
                    } else {
                        scheme.public_len()
                    },
                )?,
                "jwk" => {
                    jwk.validate(
                        "AKP",
                        if matches!(scheme, SeedAlgorithm::Signature(_)) {
                            "sig"
                        } else {
                            "enc"
                        },
                        extractable,
                        &usages,
                    )?;
                    if jwk.get("alg") != Some(n) {
                        return Err(data_error("wrong AKP algorithm"));
                    }
                    jwk.required(if private { "priv" } else { "pub" })?
                }
                _ => return Err(unsupported()),
            };
            if private {
                let public = scheme.public(&key)?;
                if format == "jwk" && jwk.required("pub")? != public {
                    return Err(data_error("mismatched AKP public key"));
                }
                (
                    "private",
                    usages,
                    Material::SeedPair {
                        public,
                        seed: Some(key),
                    },
                )
            } else {
                scheme.validate_public(&key)?;
                (
                    "public",
                    usages,
                    Material::SeedPair {
                        public: key,
                        seed: None,
                    },
                )
            }
        }
        "PBKDF2" | "HKDF" | "Argon2d" | "Argon2i" | "Argon2id" => {
            let required = if name.starts_with("Argon2") {
                "raw-secret"
            } else {
                "raw"
            };
            if format != required {
                return Err(unsupported());
            }
            if extractable {
                return Err(Exception::dom(
                    "SyntaxError",
                    "derivation keys cannot be extractable",
                ));
            }
            let usages = check_usages(&usages, &["deriveKey", "deriveBits"])?;
            ("secret", usages, Material::Secret(raw()?))
        }
        "HMAC" | "KMAC128" | "KMAC256" | "ChaCha20-Poly1305" | "AES-GCM" | "AES-KW" | "AES-CTR"
        | "AES-CBC" | "AES-OCB" => {
            let mac = matches!(name.as_str(), "HMAC" | "KMAC128" | "KMAC256");
            let usages = check_usages(
                &usages,
                if mac {
                    &["sign", "verify"]
                } else {
                    aes_allowed_usages(&name)
                },
            )?;
            let mut bytes = match format {
                "raw" => raw()?,
                "jwk" => {
                    jwk.validate("oct", if mac { "sig" } else { "enc" }, extractable, &usages)?;
                    jwk.required("k")?
                }
                _ => return Err(unsupported()),
            };
            let bits = (bytes.len() * 8) as u32;
            if mac {
                let length = length.unwrap_or(bits);
                if length == 0 || length > bits || bits - length >= 8 {
                    return Err(data_error("inconsistent MAC key length"));
                }
                if let Some(last) = bytes.last_mut() {
                    *last &= 0xff << (bits - length);
                }
                algorithm.length = Some(length);
                if let Some(hash) = algorithm.hash {
                    jwk.check_alg(&format!("HS{}", hash.jwk_suffix()))?
                } else {
                    jwk.check_alg(&format!("K{}", &name[4..]))?
                }
            } else if name == "ChaCha20-Poly1305" {
                if bits != 256 {
                    return Err(data_error("expected a 256-bit ChaCha20 key"));
                }
                jwk.check_alg("C20P")?;
            } else {
                aes_key_length(&bytes)?;
                algorithm.length = Some(bits);
                jwk.check_alg(&format!("A{bits}{}", &name[4..]))?;
            }
            ("secret", usages, Material::Secret(bytes))
        }
        "ECDSA" | "ECDH" | "Ed25519" | "X25519" => {
            if !matches!(format, "raw" | "jwk" | "spki" | "pkcs8") {
                return Err(unsupported());
            }
            let signing = matches!(name.as_str(), "ECDSA" | "Ed25519");
            let allowed: &[&str] = match (signing, private) {
                (true, true) => &["sign"],
                (true, false) => &["verify"],
                (false, true) => &["deriveKey", "deriveBits"],
                (false, false) => &[],
            };
            let usages = check_usages(&usages, allowed)?;
            if format == "jwk" {
                jwk.validate(
                    if named_curve.is_some() { "EC" } else { "OKP" },
                    if signing { "sig" } else { "enc" },
                    extractable,
                    &usages,
                )?;
                if jwk.get("crv") != Some(named_curve.as_deref().unwrap_or(&name)) {
                    return Err(data_error("incorrect JWK curve"));
                }
            }
            let material = if let Some(curve_name) = named_curve {
                let curve = Curve::parse(&curve_name)?;
                algorithm.curve = Some(curve);
                match format {
                    "raw" => Material::EcPublic {
                        curve,
                        point: ec::normalize_point(curve, &raw()?)?,
                    },
                    "spki" => Material::EcPublic {
                        curve,
                        point: ec::public_from_spki(curve, &raw()?)?,
                    },
                    "pkcs8" => Material::EcPrivate {
                        curve,
                        scalar: ec::private_from_pkcs8(curve, &raw()?)?,
                    },
                    _ => {
                        if signing {
                            jwk.check_alg(match curve {
                                Curve::P256 => "ES256",
                                Curve::P384 => "ES384",
                                Curve::P521 => "ES512",
                            })?
                        }
                        let field = |k| -> Result<Vec<u8>> {
                            let v = jwk.required(k)?;
                            if v.len() != curve.field_bytes() {
                                return Err(data_error("wrong EC field length"));
                            }
                            Ok(v)
                        };
                        let point = ec::normalize_point(
                            curve,
                            &[vec![4], field("x")?, field("y")?].concat(),
                        )?;
                        if private {
                            let scalar = field("d")?;
                            if ec::public_of(curve, &scalar)? != point {
                                return Err(data_error("inconsistent EC key pair"));
                            }
                            Material::EcPrivate { curve, scalar }
                        } else {
                            Material::EcPublic { curve, point }
                        }
                    }
                }
            } else {
                let x25519 = name == "X25519";
                let key32 = |v: Vec<u8>| {
                    <[u8; 32]>::try_from(v).map_err(|_| data_error("wrong OKP key length"))
                };
                let bytes = match format {
                    "raw" => key32(raw()?)?,
                    "spki" | "pkcs8" => okp_from_der(x25519, &raw()?, private)?,
                    _ => {
                        if !x25519 {
                            jwk.check_alg("Ed25519")?
                        }
                        let x = key32(jwk.required("x")?)?;
                        if private {
                            let d = key32(jwk.required("d")?)?;
                            if okp_public(x25519, d) != x {
                                return Err(data_error("inconsistent OKP key pair"));
                            }
                            d
                        } else {
                            x
                        }
                    }
                };
                match (x25519, private) {
                    (true, true) => Material::XPrivate(bytes),
                    (true, false) => Material::XPublic(bytes),
                    (false, true) => Material::EdPrivate(bytes),
                    (false, false) => {
                        ed25519_dalek::VerifyingKey::from_bytes(&bytes)
                            .map_err(|_| data_error("invalid Ed25519 public key"))?;
                        Material::EdPublic(bytes)
                    }
                }
            };
            (kind, usages, material)
        }
        "RSA-OAEP" | "RSA-PSS" | "RSASSA-PKCS1-v1_5" => {
            if !matches!(format, "jwk" | "spki" | "pkcs8") {
                return Err(unsupported());
            }
            let oaep = name == "RSA-OAEP";
            let allowed: &[&str] = match (oaep, private) {
                (true, true) => &["decrypt", "unwrapKey"],
                (true, false) => &["encrypt", "wrapKey"],
                (false, true) => &["sign"],
                (false, false) => &["verify"],
            };
            let usages = check_usages(&usages, allowed)?;
            if format == "jwk" {
                jwk.validate(
                    "RSA",
                    if oaep { "enc" } else { "sig" },
                    extractable,
                    &usages,
                )?;
                jwk.check_alg(&rsa_alg(&name, algorithm.hash.unwrap()))?;
            }
            let (public, material) = if private {
                let key = if format == "pkcs8" {
                    rsa_ops::private_from_pkcs8(&raw()?)?
                } else {
                    let key = rsa_ops::private_from_parts(
                        &jwk.required("n")?,
                        &jwk.required("e")?,
                        &jwk.required("d")?,
                        &jwk.required("p")?,
                        &jwk.required("q")?,
                    )?;
                    let parts = rsa_ops::private_jwk(&key);
                    for (field, part) in ["dp", "dq", "qi"].iter().zip(&parts[5..]) {
                        if jwk.required(field)? != *part {
                            return Err(data_error("inconsistent RSA CRT parameters"));
                        }
                    }
                    key
                };
                (
                    rsa::RsaPublicKey::from(&key),
                    Material::RsaPrivate(Box::new(key)),
                )
            } else {
                let public = if format == "spki" {
                    rsa_ops::public_from_spki(&raw()?)?
                } else {
                    rsa_ops::public_from_parts(&jwk.required("n")?, &jwk.required("e")?)?
                };
                (public.clone(), Material::RsaPublic(public))
            };
            algorithm.modulus_length = Some(rsa_ops::modulus_bits(&public));
            algorithm.public_exponent = Some(rsa_ops::exponent(&public));
            (kind, usages, material)
        }
        _ => return Err(not_supported(format!("unsupported algorithm {name}"))),
    };
    if kind != "public" {
        require_nonempty(&usages)?
    }
    Ok(Value::Object(make_key(
        cx,
        kind,
        extractable,
        algorithm,
        usages,
        material,
    )))
}

fn jwk_common(key: &KeySnapshot, mut fields: Vec<(&'static str, Value)>) -> Value {
    if key.algorithm.name == "Ed25519" {
        fields.push(("alg", Value::String("Ed25519".to_string())))
    }
    fields.push(("ext", Value::Bool(key.extractable)));
    fields.push((
        "key_ops",
        Value::Array(
            key.usages
                .iter()
                .map(|u| Value::String(u.clone()))
                .collect(),
        ),
    ));
    jwk_record(fields)
}

fn export_key(format: &str, key: &KeySnapshot) -> Result<Value> {
    if matches!(
        key.algorithm.name.as_str(),
        "HKDF" | "PBKDF2" | "Argon2d" | "Argon2i" | "Argon2id"
    ) {
        return Err(not_supported("derivation keys cannot be exported"));
    }
    let format = raw_format(format, &key.algorithm.name);
    if !key.extractable {
        return Err(invalid_access("the key is not extractable"));
    }
    let name = key.algorithm.name.as_str();
    let unsupported = || {
        Err(not_supported(format!(
            "the `{format}` format is not supported for {name} keys"
        )))
    };
    match &key.material {
        Material::SeedPair { public, seed } => match (format, seed) {
            ("raw-public", None) => Ok(Value::ArrayBuffer(public.clone())),
            ("raw-seed", Some(d)) => Ok(Value::ArrayBuffer(d.clone())),
            ("spki", None) | ("pkcs8", Some(_)) => {
                let Some(oid) = SeedAlgorithm::parse(name).and_then(SeedAlgorithm::oid) else {
                    return unsupported();
                };
                Ok(Value::ArrayBuffer(seed_der(
                    oid,
                    seed.is_some(),
                    seed.as_ref().unwrap_or(public),
                )))
            }
            ("jwk", _) => {
                let mut fields = vec![
                    ("kty", Value::String("AKP".into())),
                    ("alg", Value::String(name.into())),
                    ("pub", b64(public)),
                ];
                if let Some(d) = seed {
                    fields.push(("priv", b64(d)));
                }
                Ok(jwk_common(key, fields))
            }
            _ => unsupported(),
        },
        Material::Secret(bytes) => match format {
            "raw" => Ok(Value::ArrayBuffer(bytes.clone())),
            "jwk" => {
                let alg = match (name, key.algorithm.hash) {
                    ("ChaCha20-Poly1305", _) => Some("C20P".into()),
                    ("KMAC128" | "KMAC256", _) => Some(format!("K{}", &name[4..])),
                    ("HMAC", Some(hash)) => Some(format!("HS{}", hash.jwk_suffix())),
                    (aes, _) if is_aes(aes) => {
                        key.algorithm.length.map(|l| format!("A{l}{}", &aes[4..]))
                    }
                    _ => None,
                };
                let mut fields = vec![("kty", Value::String("oct".to_string())), ("k", b64(bytes))];
                if let Some(alg) = alg {
                    fields.push(("alg", Value::String(alg)));
                }
                Ok(jwk_common(key, fields))
            }
            _ => unsupported(),
        },
        Material::EcPublic { curve, point } => match format {
            "raw" => Ok(Value::ArrayBuffer(point.clone())),
            "spki" => Ok(Value::ArrayBuffer(ec::public_spki(*curve, point)?)),
            "jwk" => {
                let (x, y) = ec::coordinates(*curve, point);
                Ok(jwk_common(
                    key,
                    vec![
                        ("kty", Value::String("EC".to_string())),
                        ("crv", Value::String(curve.name().to_string())),
                        ("x", b64(&x)),
                        ("y", b64(&y)),
                    ],
                ))
            }
            _ => unsupported(),
        },
        Material::EcPrivate { curve, scalar } => match format {
            "pkcs8" => Ok(Value::ArrayBuffer(ec::private_pkcs8(*curve, scalar)?)),
            "jwk" => {
                let point = ec::public_of(*curve, scalar)?;
                let (x, y) = ec::coordinates(*curve, &point);
                Ok(jwk_common(
                    key,
                    vec![
                        ("kty", Value::String("EC".to_string())),
                        ("crv", Value::String(curve.name().to_string())),
                        ("x", b64(&x)),
                        ("y", b64(&y)),
                        ("d", b64(scalar)),
                    ],
                ))
            }
            _ => unsupported(),
        },
        Material::RsaPublic(public) => match format {
            "spki" => Ok(Value::ArrayBuffer(rsa_ops::public_spki(public)?)),
            "jwk" => {
                let (n, e) = rsa_ops::public_jwk(public);
                Ok(jwk_common(
                    key,
                    rsa_jwk_fields(key, vec![("n", b64(&n)), ("e", b64(&e))]),
                ))
            }
            _ => unsupported(),
        },
        Material::RsaPrivate(private) => match format {
            "pkcs8" => Ok(Value::ArrayBuffer(rsa_ops::private_pkcs8(private)?)),
            "jwk" => {
                let parts = rsa_ops::private_jwk(private);
                let names = ["n", "e", "d", "p", "q", "dp", "dq", "qi"];
                let fields: Vec<(&'static str, Value)> = names
                    .iter()
                    .zip(parts.iter())
                    .map(|(k, v)| (*k, b64(v)))
                    .collect();
                Ok(jwk_common(key, rsa_jwk_fields(key, fields)))
            }
            _ => unsupported(),
        },
        Material::EdPublic(bytes) | Material::XPublic(bytes) => {
            let x25519 = matches!(key.material, Material::XPublic(_));
            match format {
                "raw" => Ok(Value::ArrayBuffer(bytes.to_vec())),
                "spki" => Ok(Value::ArrayBuffer(okp_spki(x25519, bytes))),
                "jwk" => Ok(jwk_common(
                    key,
                    vec![
                        ("kty", Value::String("OKP".to_string())),
                        ("crv", Value::String(name.to_string())),
                        ("x", b64(bytes)),
                    ],
                )),
                _ => unsupported(),
            }
        }
        Material::EdPrivate(bytes) | Material::XPrivate(bytes) => {
            let x25519 = matches!(key.material, Material::XPrivate(_));
            let public = if x25519 {
                x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(*bytes)).to_bytes()
            } else {
                ed25519_dalek::SigningKey::from_bytes(bytes)
                    .verifying_key()
                    .to_bytes()
            };
            match format {
                "pkcs8" => Ok(Value::ArrayBuffer(okp_pkcs8(x25519, bytes))),
                "jwk" => Ok(jwk_common(
                    key,
                    vec![
                        ("kty", Value::String("OKP".to_string())),
                        ("crv", Value::String(name.to_string())),
                        ("x", b64(&public)),
                        ("d", b64(bytes)),
                    ],
                )),
                _ => unsupported(),
            }
        }
    }
}

fn rsa_jwk_fields(
    key: &KeySnapshot,
    mut fields: Vec<(&'static str, Value)>,
) -> Vec<(&'static str, Value)> {
    let alg = key
        .algorithm
        .hash
        .map(|hash| rsa_alg(&key.algorithm.name, hash));
    let mut out = vec![("kty", Value::String("RSA".to_string()))];
    if let Some(alg) = alg {
        out.push(("alg", Value::String(alg)));
    }
    out.append(&mut fields);
    out
}

fn encrypt_or_decrypt(
    cx: &mut Cx<'_>,
    params: Params,
    key: KeySnapshot,
    data: Vec<u8>,
    encrypt: bool,
) -> Result<Value> {
    let usage = if encrypt { "encrypt" } else { "decrypt" };
    encrypt_or_decrypt_bytes(cx, params, key, data, encrypt, usage, false).map(Value::ArrayBuffer)
}

fn encrypt_or_decrypt_bytes(
    cx: &mut Cx<'_>,
    params: Params,
    key: KeySnapshot,
    data: Vec<u8>,
    encrypt: bool,
    usage: &str,
    allow_kw: bool,
) -> Result<Vec<u8>> {
    let name = canonical(&params.name);
    if !(matches!(
        name.as_str(),
        "AES-GCM" | "AES-CTR" | "AES-CBC" | "AES-OCB" | "ChaCha20-Poly1305" | "RSA-OAEP"
    ) || allow_kw && name == "AES-KW")
    {
        return Err(not_supported("unsupported cipher"));
    }
    key.require_algorithm(&name)?;
    key.require_usage(usage)?;
    let out = match (name.as_str(), &key.material) {
        ("AES-OCB" | "ChaCha20-Poly1305", Material::Secret(k)) => {
            let iv = params.required_bytes(cx, "iv")?;
            let aad = params
                .optional_bytes(cx, "additionalData")?
                .unwrap_or_default();
            let bits = params.uint(cx, "tagLength", 255)?.unwrap_or(128);
            if name == "ChaCha20-Poly1305" {
                if bits != 128 {
                    return Err(operation("invalid Poly1305 tag length"));
                }
                aead::chacha(k, &iv, &aad, &data, encrypt)?
            } else {
                if !bits.is_multiple_of(8) {
                    return Err(operation("invalid OCB tag length"));
                }
                let tag = bits as usize / 8;
                match k.len() {
                    16 => aead::ocb::<aes::Aes128>(k, &iv, &aad, &data, tag, encrypt)?,
                    24 => aead::ocb::<aes::Aes192>(k, &iv, &aad, &data, tag, encrypt)?,
                    32 => aead::ocb::<aes::Aes256>(k, &iv, &aad, &data, tag, encrypt)?,
                    _ => return Err(operation("invalid AES key")),
                }
            }
        }
        ("AES-GCM", Material::Secret(k)) => {
            let iv = params.required_bytes(cx, "iv")?;
            let aad = params
                .optional_bytes(cx, "additionalData")?
                .unwrap_or_default();
            let tag_len = aes_gcm_tag_length(cx, &params)?;
            aes_gcm(k, &iv, &aad, &data, tag_len, encrypt)?
        }
        ("AES-CBC", Material::Secret(k)) => {
            let iv = params.required_bytes(cx, "iv")?;
            aes_cbc(k, &iv, &data, encrypt)?
        }
        ("AES-CTR", Material::Secret(k)) => {
            let counter = params.required_bytes(cx, "counter")?;
            aes_ctr(k, &counter, params.required_uint(cx, "length", 255)?, &data)?
        }
        ("AES-KW", Material::Secret(k)) if allow_kw => aes_kw(k, &data, encrypt)?,
        ("RSA-OAEP", Material::RsaPublic(public)) if encrypt => {
            let hash = key
                .algorithm
                .hash
                .ok_or_else(|| operation("the key has no hash"))?;
            rsa_ops::oaep_encrypt(public, hash, params.optional_bytes(cx, "label")?, &data)?
        }
        ("RSA-OAEP", Material::RsaPrivate(private)) if !encrypt => {
            let hash = key
                .algorithm
                .hash
                .ok_or_else(|| operation("the key has no hash"))?;
            rsa_ops::oaep_decrypt(private, hash, params.optional_bytes(cx, "label")?, &data)?
        }
        ("RSA-OAEP", _) => return Err(invalid_access("the key kind does not fit the operation")),
        (other, _) => return Err(not_supported(format!("`{other}` does not encrypt"))),
    };
    Ok(out)
}

fn value_to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::Null | Value::Undefined => serde_json::Value::Null,
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Number(n) => serde_json::Number::from_f64(*n)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Value::String(s) => serde_json::Value::String(s.clone()),
        Value::Array(items) => serde_json::Value::Array(items.iter().map(value_to_json).collect()),
        Value::Record(fields) => {
            let mut map = serde_json::Map::new();
            for (k, v) in fields {
                map.insert(k.clone(), value_to_json(v));
            }
            serde_json::Value::Object(map)
        }
        _ => serde_json::Value::Null,
    }
}

fn json_to_value(value: serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(b),
        serde_json::Value::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(s) => Value::String(s),
        serde_json::Value::Array(items) => {
            Value::Array(items.into_iter().map(json_to_value).collect())
        }
        serde_json::Value::Object(map) => Value::Record(
            map.into_iter()
                .map(|(k, v)| (k, json_to_value(v)))
                .collect(),
        ),
    }
}

fn sign_or_verify(
    cx: &mut Cx<'_>,
    params: Params,
    key: KeySnapshot,
    data: Vec<u8>,
    signature: Option<Vec<u8>>,
) -> Result<Value> {
    let name = canonical(&params.name);
    if let Some(dsa) = Dsa::parse(&name) {
        let context = params.optional_bytes(cx, "context")?.unwrap_or_default();
        key.require_algorithm(&name)?;
        key.require_usage(if signature.is_some() {
            "verify"
        } else {
            "sign"
        })?;
        return match (&key.material, signature) {
            (Material::SeedPair { public, seed: None }, Some(sig)) => {
                dsa.verify(public, &context, &data, &sig).map(Value::Bool)
            }
            (
                Material::SeedPair {
                    seed: Some(seed), ..
                },
                None,
            ) => dsa.sign(seed, &context, &data).map(Value::ArrayBuffer),
            _ => Err(invalid_access("wrong ML-DSA key type")),
        };
    }
    if !matches!(
        name.as_str(),
        "ECDSA" | "Ed25519" | "RSASSA-PKCS1-v1_5" | "RSA-PSS" | "HMAC" | "KMAC128" | "KMAC256"
    ) {
        return Err(not_supported("unsupported signing algorithm"));
    }
    key.require_algorithm(&name)?;
    let verifying = signature.is_some();
    key.require_usage(if verifying { "verify" } else { "sign" })?;
    let produced: Option<Vec<u8>>;
    let verified: Option<bool>;
    match (name.as_str(), &key.material) {
        ("KMAC128" | "KMAC256", Material::Secret(k)) => {
            let size = params.output_length(cx)?;
            let custom = params
                .optional_bytes(cx, "customization")?
                .unwrap_or_default();
            let mac = keccak::kmac(
                if name == "KMAC128" { 168 } else { 136 },
                k,
                &data,
                size,
                &custom,
            );
            return Ok(if let Some(sig) = signature {
                Value::Bool(constant_time_eq(&mac, &sig))
            } else {
                Value::ArrayBuffer(mac)
            });
        }
        ("HMAC", Material::Secret(k)) => {
            let hash = key
                .algorithm
                .hash
                .ok_or_else(|| operation("the key has no hash"))?;
            let mac = hash.hmac(k, &data);
            match &signature {
                Some(sig) => {
                    verified = Some(sig.len() == mac.len() && constant_time_eq(sig, &mac));
                    produced = None;
                }
                None => {
                    produced = Some(mac);
                    verified = None;
                }
            }
        }
        ("ECDSA", Material::EcPrivate { curve, scalar }) if !verifying => {
            let hash = params.required_hash(cx)?;
            produced = Some(ec::sign(*curve, scalar, &hash.digest(&data))?);
            verified = None;
        }
        ("ECDSA", Material::EcPublic { curve, point }) if verifying => {
            let hash = params.required_hash(cx)?;
            let sig = signature.unwrap_or_default();
            verified = Some(ec::verify(*curve, point, &hash.digest(&data), &sig));
            produced = None;
        }
        ("RSASSA-PKCS1-v1_5", Material::RsaPrivate(private)) if !verifying => {
            let hash = key
                .algorithm
                .hash
                .ok_or_else(|| operation("the key has no hash"))?;
            produced = Some(rsa_ops::pkcs1v15_sign(private, hash, &hash.digest(&data))?);
            verified = None;
        }
        ("RSASSA-PKCS1-v1_5", Material::RsaPublic(public)) if verifying => {
            let hash = key
                .algorithm
                .hash
                .ok_or_else(|| operation("the key has no hash"))?;
            verified = Some(rsa_ops::pkcs1v15_verify(
                public,
                hash,
                &hash.digest(&data),
                &signature.unwrap_or_default(),
            ));
            produced = None;
        }
        ("RSA-PSS", Material::RsaPrivate(private)) if !verifying => {
            let hash = key
                .algorithm
                .hash
                .ok_or_else(|| operation("the key has no hash"))?;
            let salt = params.required_uint(cx, "saltLength", u32::MAX)? as usize;
            produced = Some(rsa_ops::pss_sign(private, hash, salt, &hash.digest(&data))?);
            verified = None;
        }
        ("RSA-PSS", Material::RsaPublic(public)) if verifying => {
            let hash = key
                .algorithm
                .hash
                .ok_or_else(|| operation("the key has no hash"))?;
            let salt = params.required_uint(cx, "saltLength", u32::MAX)? as usize;
            verified = Some(rsa_ops::pss_verify(
                public,
                hash,
                salt,
                &hash.digest(&data),
                &signature.unwrap_or_default(),
            ));
            produced = None;
        }
        ("Ed25519", Material::EdPrivate(secret)) if !verifying => {
            use ed25519_dalek::Signer as _;
            let key = ed25519_dalek::SigningKey::from_bytes(secret);
            produced = Some(key.sign(&data).to_bytes().to_vec());
            verified = None;
        }
        ("Ed25519", Material::EdPublic(public)) if verifying => {
            let sig = signature.unwrap_or_default();
            verified = Some(
                match (
                    ed25519_dalek::VerifyingKey::from_bytes(public),
                    ed25519_dalek::Signature::from_slice(&sig),
                ) {
                    (Ok(key), Ok(sig)) => key.verify_strict(&data, &sig).is_ok(),
                    _ => false,
                },
            );
            produced = None;
        }
        ("HMAC" | "ECDSA" | "RSASSA-PKCS1-v1_5" | "RSA-PSS" | "Ed25519", _) => {
            return Err(invalid_access("the key kind does not fit the operation"));
        }
        (other, _) => return Err(not_supported(format!("`{other}` does not sign"))),
    }
    Ok(match (produced, verified) {
        (Some(bytes), _) => Value::ArrayBuffer(bytes),
        (None, Some(ok)) => Value::Bool(ok),
        _ => Value::Undefined,
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// `deriveBits`; `length` in bits, `None` for all the algorithm gives.
fn derive_bits(
    cx: &mut Cx<'_>,
    params: Params,
    key: KeySnapshot,
    length: Option<u32>,
) -> Result<Vec<u8>> {
    let name = canonical(&params.name);
    if !matches!(
        name.as_str(),
        "ECDH" | "X25519" | "HKDF" | "PBKDF2" | "Argon2d" | "Argon2i" | "Argon2id"
    ) {
        return Err(not_supported("unsupported derivation"));
    }
    key.require_algorithm(&name)?;

    match (name.as_str(), &key.material) {
        ("Argon2d" | "Argon2i" | "Argon2id", Material::Secret(password)) => {
            let ad = params
                .optional_bytes(cx, "associatedData")?
                .unwrap_or_default();
            let memory = params.required_uint(cx, "memory", u32::MAX)?;
            let nonce = params.required_bytes(cx, "nonce")?;
            let lanes = params.required_uint(cx, "parallelism", u32::MAX)?;
            let passes = params.required_uint(cx, "passes", u32::MAX)?;
            let secret = params
                .optional_bytes(cx, "secretValue")?
                .unwrap_or_default();
            let version = params.uint(cx, "version", 255)?.unwrap_or(19);
            let bits = length.unwrap_or(0);
            if version != 19 || bits < 32 || !bits.is_multiple_of(8) {
                return Err(operation("invalid Argon2 version or tag length"));
            }
            let kind = match name.as_str() {
                "Argon2d" => 0,
                "Argon2i" => 1,
                _ => 2,
            };
            argon2::Config {
                kind,
                memory,
                passes,
                lanes,
            }
            .derive([password, &nonce, &secret, &ad], output_bytes(bits)?)
            .ok_or_else(|| operation("invalid Argon2 parameters or resource limit exceeded"))
        }
        ("PBKDF2", Material::Secret(password)) => {
            let length = length.ok_or_else(|| operation("PBKDF2 needs a length"))?;
            let hash = params.required_hash(cx)?;
            let salt = params.required_bytes(cx, "salt")?;
            let iterations = params.required_uint(cx, "iterations", u32::MAX)?;
            if iterations == 0 || !length.is_multiple_of(8) {
                return Err(operation("invalid PBKDF2 iterations or bit length"));
            }
            let mut out = vec![0u8; output_bytes(length)?];
            hash.pbkdf2(password, &salt, iterations, &mut out);
            Ok(out)
        }
        ("HKDF", Material::Secret(ikm)) => {
            let length = length.ok_or_else(|| operation("HKDF needs a length"))?;
            if !length.is_multiple_of(8) {
                return Err(operation("the length must be a multiple of 8"));
            }
            let hash = params.required_hash(cx)?;
            let salt = params.required_bytes(cx, "salt")?;
            let info = params.required_bytes(cx, "info")?;
            if length / 8 > 255 * hash.digest(&[]).len() as u32 {
                return Err(operation("the HKDF output is too long"));
            }
            let mut out = vec![0u8; output_bytes(length)?];
            hash.hkdf(ikm, &salt, &info, &mut out)?;
            Ok(out)
        }
        ("ECDH", Material::EcPrivate { curve, scalar }) => {
            let public = params.key(cx, "public")?;
            let Material::EcPublic {
                curve: other,
                point,
            } = &public.material
            else {
                return Err(invalid_access("`public` must be an ECDH public key"));
            };
            if other != curve || !public.algorithm.name.eq_ignore_ascii_case("ECDH") {
                return Err(invalid_access("the public key is not on the same curve"));
            }
            let secret = ec::agree(*curve, scalar, point)?;
            truncate_bits(secret, length)
        }
        ("X25519", Material::XPrivate(secret)) => {
            let public = params.key(cx, "public")?;
            let Material::XPublic(point) = &public.material else {
                return Err(invalid_access("`public` must be an X25519 public key"));
            };
            let shared = x25519_dalek::StaticSecret::from(*secret)
                .diffie_hellman(&x25519_dalek::PublicKey::from(*point));
            if !shared.was_contributory() {
                return Err(operation("the shared secret is all zeros"));
            }
            truncate_bits(shared.to_bytes().to_vec(), length)
        }
        ("PBKDF2" | "HKDF" | "ECDH" | "X25519", _) => {
            Err(invalid_access("the key kind does not fit the operation"))
        }
        (other, _) => Err(not_supported(format!("`{other}` does not derive bits"))),
    }
}

fn truncate_bits(mut secret: Vec<u8>, length: Option<u32>) -> Result<Vec<u8>> {
    match length {
        None => Ok(secret),
        Some(bits) => {
            let bytes = bits.div_ceil(8) as usize;
            if bytes > secret.len() {
                return Err(operation(
                    "the requested length is longer than the shared secret",
                ));
            }
            secret.truncate(bytes);
            if !bits.is_multiple_of(8)
                && let Some(last) = secret.last_mut()
            {
                *last &= 0xffu8 << (8 - bits % 8);
            }
            Ok(secret)
        }
    }
}

/// The key length in bits a derived key of `params` type needs.
fn derived_length(cx: &mut Cx<'_>, params: &Params) -> Result<Option<u32>> {
    let name = canonical(&params.name);
    let bits = match name.as_str() {
        "ChaCha20-Poly1305" => 256,
        "KMAC128" | "KMAC256" => params
            .uint(cx, "length", u32::MAX)?
            .unwrap_or(if name == "KMAC128" { 128 } else { 256 }),
        "HMAC" => {
            let hash = params.required_hash(cx)?;
            let bits = params
                .uint(cx, "length", u32::MAX)?
                .unwrap_or(hash.block_bits());
            if bits == 0 {
                return Err(Exception::type_error("invalid HMAC key length"));
            }
            bits
        }
        aes if is_aes(aes) => {
            let bits = params.required_uint(cx, "length", 65535)?;
            if !matches!(bits, 128 | 192 | 256) {
                return Err(operation("invalid AES key length"));
            }
            bits
        }
        "HKDF" | "PBKDF2" | "Argon2d" | "Argon2i" | "Argon2id" => return Ok(None),
        other => return Err(not_supported(format!("{other} keys cannot be derived"))),
    };
    Ok(Some(bits))
}

impl web::SubtleCryptoImpl for Web {
    fn digest(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        data: Vec<u8>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            let params = Params::read(cx, &algorithm)?;
            let name = canonical(&params.name);
            let output = match name.as_str() {
                "SHA3-256" => keccak::sha3(&data, 32),
                "SHA3-384" => keccak::sha3(&data, 48),
                "SHA3-512" => keccak::sha3(&data, 64),
                "KT128" | "KT256" => {
                    let rate = if name == "KT128" { 168 } else { 136 };
                    let custom = params
                        .optional_bytes(cx, "customization")?
                        .unwrap_or_default();
                    let size = params.output_length(cx)?;
                    keccak::kangaroo(rate, &data, &custom, size)
                }
                "CSHAKE128" | "CSHAKE256" | "TURBOSHAKE128" | "TURBOSHAKE256" => {
                    let rate = if name.ends_with("128") { 168 } else { 136 };
                    if name.starts_with("TURBO") {
                        let bits = params.required_uint(cx, "outputLength", u32::MAX)?;
                        let domain = params.uint(cx, "domainSeparation", 255)?.unwrap_or(31);
                        if bits == 0 || bits % 8 != 0 || !(1..=127).contains(&domain) {
                            return Err(operation("invalid TurboSHAKE parameters"));
                        }
                        keccak::xof(
                            rate,
                            &data,
                            output_bytes(bits)?,
                            &[],
                            &[],
                            Some(domain as u8),
                        )
                    } else {
                        let size = params.output_length(cx)?;
                        let custom = params
                            .optional_bytes(cx, "customization")?
                            .unwrap_or_default();
                        let function = params
                            .optional_bytes(cx, "functionName")?
                            .unwrap_or_default();
                        keccak::xof(rate, &data, size, &function, &custom, None)
                    }
                }
                _ => Hash::parse(&name)?.digest(&data),
            };
            Ok(Value::ArrayBuffer(output))
        })();
        Ok(settle(cx, result))
    }

    fn encrypt(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        key: ObjectId,
        data: Vec<u8>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            let params = Params::read(cx, &algorithm)?;
            let key = key_of(cx, key)?;
            encrypt_or_decrypt(cx, params, key, data, true)
        })();
        Ok(settle(cx, result))
    }

    fn decrypt(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        key: ObjectId,
        data: Vec<u8>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            let params = Params::read(cx, &algorithm)?;
            let key = key_of(cx, key)?;
            encrypt_or_decrypt(cx, params, key, data, false)
        })();
        Ok(settle(cx, result))
    }

    fn sign(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        key: ObjectId,
        data: Vec<u8>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            let params = Params::read(cx, &algorithm)?;
            let key = key_of(cx, key)?;
            sign_or_verify(cx, params, key, data, None)
        })();
        Ok(settle(cx, result))
    }

    fn verify(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        key: ObjectId,
        signature: Vec<u8>,
        data: Vec<u8>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            let params = Params::read(cx, &algorithm)?;
            let key = key_of(cx, key)?;
            sign_or_verify(cx, params, key, data, Some(signature))
        })();
        Ok(settle(cx, result))
    }

    fn generate_key(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        extractable: bool,
        key_usages: Vec<String>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            validate_usage_names(&key_usages)?;
            let params = Params::read(cx, &algorithm)?;
            generate_key(cx, params, extractable, key_usages)
        })();
        Ok(settle(cx, result))
    }

    fn derive_key(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        base_key: ObjectId,
        derived_key_type: Value,
        extractable: bool,
        key_usages: Vec<String>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            validate_usage_names(&key_usages)?;
            let params = Params::read(cx, &algorithm)?;
            let key = key_of(cx, base_key)?;
            key.require_usage("deriveKey")?;
            let derived = Params::read(cx, &derived_key_type)?;
            let length = derived_length(cx, &derived)?;
            let bits = derive_bits(cx, params, key, length)?;
            import_key(
                cx,
                "raw",
                Value::ArrayBuffer(bits),
                derived,
                extractable,
                key_usages,
            )
        })();
        Ok(settle(cx, result))
    }

    fn derive_bits(
        cx: &mut Cx<'_>,
        this: ObjectId,
        algorithm: Value,
        base_key: ObjectId,
        length: Option<u32>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            let params = Params::read(cx, &algorithm)?;
            let key = key_of(cx, base_key)?;
            key.require_usage("deriveBits")?;
            derive_bits(cx, params, key, length).map(Value::ArrayBuffer)
        })();
        Ok(settle(cx, result))
    }

    fn import_key(
        cx: &mut Cx<'_>,
        this: ObjectId,
        format: String,
        key_data: Value,
        algorithm: Value,
        extractable: bool,
        key_usages: Vec<String>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            validate_usage_names(&key_usages)?;
            if !valid_format(&format) {
                return Err(Exception::type_error(format!(
                    "`{format}` is not a key format"
                )));
            }
            let params = Params::read(cx, &algorithm)?;
            import_key(cx, &format, key_data, params, extractable, key_usages)
        })();
        Ok(settle(cx, result))
    }

    fn export_key(
        cx: &mut Cx<'_>,
        this: ObjectId,
        format: String,
        key: ObjectId,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            if !valid_format(&format) {
                return Err(Exception::type_error(format!(
                    "`{format}` is not a key format"
                )));
            }
            let key = key_of(cx, key)?;
            export_key(&format, &key)
        })();
        Ok(settle(cx, result))
    }

    fn wrap_key(
        cx: &mut Cx<'_>,
        this: ObjectId,
        format: String,
        key: ObjectId,
        wrapping_key: ObjectId,
        wrap_algorithm: Value,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            if !valid_format(&format) {
                return Err(Exception::type_error(format!(
                    "`{format}` is not a key format"
                )));
            }
            let wrap_params = Params::read(cx, &wrap_algorithm)?;
            let target = key_of(cx, key)?;
            let wrapper = key_of(cx, wrapping_key)?;
            let wrap_name = canonical(&wrap_params.name);
            wrapper.require_algorithm(&wrap_name)?;
            wrapper.require_usage("wrapKey")?;
            let exported = export_key(&format, &target)?;
            let bytes = match exported {
                Value::ArrayBuffer(b) => b,
                other if format == "jwk" => {
                    let mut json = serde_json::to_vec(&value_to_json(&other))
                        .map_err(|_| operation("failed to serialize JWK"))?;
                    if wrap_name == "AES-KW" {
                        json.resize(json.len().next_multiple_of(8), b' ');
                    }
                    json
                }
                _ => return Err(operation("unexpected exported key representation")),
            };
            encrypt_or_decrypt_bytes(cx, wrap_params, wrapper, bytes, true, "wrapKey", true)
                .map(Value::ArrayBuffer)
        })();
        Ok(settle(cx, result))
    }

    fn unwrap_key(
        cx: &mut Cx<'_>,
        this: ObjectId,
        format: String,
        wrapped_key: Vec<u8>,
        unwrapping_key: ObjectId,
        unwrap_algorithm: Value,
        unwrapped_key_algorithm: Value,
        extractable: bool,
        key_usages: Vec<String>,
    ) -> Fallible<PromiseRef> {
        cx.page.with::<SubtleCryptoObject, _>(this, |_| ())?;
        let result = (|| {
            validate_usage_names(&key_usages)?;
            if !valid_format(&format) {
                return Err(Exception::type_error(format!(
                    "`{format}` is not a key format"
                )));
            }
            let unwrap_params = Params::read(cx, &unwrap_algorithm)?;
            let unwrapped_params = Params::read(cx, &unwrapped_key_algorithm)?;
            let unwrapper = key_of(cx, unwrapping_key)?;
            let bytes = encrypt_or_decrypt_bytes(
                cx,
                unwrap_params,
                unwrapper,
                wrapped_key,
                false,
                "unwrapKey",
                true,
            )?;
            let key_data = if format == "jwk" {
                let text = std::str::from_utf8(&bytes)
                    .map_err(|_| data_error("wrapped JWK is not UTF-8"))?;
                let parsed: serde_json::Value = serde_json::from_str(text)
                    .map_err(|_| data_error("wrapped JWK is not valid JSON"))?;
                if !parsed.is_object() {
                    return Err(data_error("wrapped JWK must be a JSON object"));
                }
                json_to_value(parsed)
            } else {
                Value::ArrayBuffer(bytes)
            };
            import_key(
                cx,
                &format,
                key_data,
                unwrapped_params,
                extractable,
                key_usages,
            )
        })();
        Ok(settle(cx, result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        assert!(s.len().is_multiple_of(2));
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn key_parameters_and_permissions() {
        assert_eq!(enforce_range(255.9, 255, "bits").unwrap(), 255);
        for n in [f64::NAN, f64::INFINITY, -1.0, 4294967424.0] {
            assert!(matches!(
                enforce_range(n, u32::MAX, "length"),
                Err(Exception::Type(_))
            ));
        }
        for e in [&[0][..], &[1], &[1, 0, 0], &[4]] {
            assert!(validate_rsa_params(2048, e).is_err());
        }
        assert_eq!(validate_rsa_params(2048, &[0, 1, 0, 1]).unwrap(), [1, 0, 1]);
        assert!(validate_usage_names(&["bogus".into()]).is_err());
        assert!(output_bytes(u32::MAX).is_err());
        assert!(validate_rsa_params(513, &[3]).is_err());
        assert!(matches!(
            require_nonempty(&[]),
            Err(Exception::Dom {
                name: "SyntaxError",
                ..
            })
        ));
        assert!(check_usages(&["encrypt".into()], aes_allowed_usages("AES-KW")).is_err());
        assert_eq!(
            check_usages(&["sign".into(), "sign".into()], &["sign"]).unwrap(),
            ["sign"]
        );
        assert_eq!(canonical("rsassa-pkcs1-V1_5"), "RSASSA-PKCS1-v1_5");
        assert_eq!(raw_format("raw-secret", "HMAC"), "raw");
        assert_eq!(raw_format("raw-public", "Ed25519"), "raw");
        assert_ne!(raw_format("raw-secret", "ECDSA"), "raw");
        let key = KeySnapshot {
            algorithm: Algorithm::named("HKDF"),
            material: Material::Secret(vec![1]),
            usages: vec!["deriveKey".into()],
            extractable: false,
        };
        assert!(key.require_usage("deriveBits").is_err());
        assert!(matches!(
            export_key("raw", &key),
            Err(Exception::Dom {
                name: "NotSupportedError",
                ..
            })
        ));
    }

    #[test]
    fn jwk_constraints_and_algorithm_identifiers() {
        let mut jwk = Jwk::default();
        jwk.fields.insert("kty", "OKP".into());
        jwk.fields.insert("alg", "EdDSA".into());
        jwk.fields.insert("use", "sig".into());
        jwk.ext = Some(false);
        let ops = ["sign".into()];
        jwk.ops = Some(ops.to_vec());
        assert!(jwk.check_alg("Ed25519").is_ok());
        assert!(jwk.check_alg("ES256").is_err());
        assert!(jwk.validate("OKP", "sig", false, &ops).is_ok());
        assert!(jwk.validate("OKP", "sig", true, &ops).is_err());
        assert!(jwk.validate("EC", "sig", false, &ops).is_err());
        assert!(jwk.validate("OKP", "enc", false, &ops).is_err());
        assert!(
            jwk.validate("OKP", "sig", false, &["verify".into()])
                .is_err()
        );
        jwk.ops = Some(vec!["sign".into(), "sign".into()]);
        assert!(jwk.validate("OKP", "sig", false, &ops).is_err());
        assert_eq!(rsa_alg("RSA-OAEP", Hash::Sha1), "RSA-OAEP");
        assert_eq!(rsa_alg("RSA-OAEP", Hash::Sha384), "RSA-OAEP-384");
        assert_eq!(rsa_alg("RSA-PSS", Hash::Sha512), "PS512");
        assert_eq!(rsa_alg("RSASSA-PKCS1-v1_5", Hash::Sha256), "RS256");
    }

    #[test]
    fn okp_der_requires_exact_oid_and_structure() {
        for x in [true, false] {
            for private in [true, false] {
                let mut encoded = if private {
                    okp_pkcs8(x, &[3; 32])
                } else {
                    okp_spki(x, &[3; 32])
                };
                assert_eq!(okp_from_der(x, &encoded, private).unwrap(), [3; 32]);
                assert!(okp_from_der(!x, &encoded, private).is_err());
                encoded[1] -= 1;
                assert!(okp_from_der(x, &encoded, private).is_err());
            }
        }
    }

    #[test]
    fn derivation_lengths_and_vectors() {
        assert_eq!(truncate_bits(vec![1, 255], None).unwrap(), [1, 255]);
        assert!(truncate_bits(vec![255], Some(0)).unwrap().is_empty());
        assert_eq!(truncate_bits(vec![1, 255], Some(11)).unwrap(), [1, 224]);
        assert!(truncate_bits(vec![1], Some(9)).is_err());
        let mut out = [0; 42];
        Hash::Sha256
            .hkdf(
                &[0x0b; 22],
                &hex("000102030405060708090a0b0c"),
                &hex("f0f1f2f3f4f5f6f7f8f9"),
                &mut out,
            )
            .unwrap();
        assert_eq!(
            out.as_slice(),
            hex(
                "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
            )
        );
        Hash::Sha1.pbkdf2(b"password", b"salt", 1, &mut out[..20]);
        assert_eq!(&out[..20], hex("0c60c80f961f0e71f3a9b524af6012062fe037a6"));
    }

    #[test]
    fn ctr_wraps_only_the_low_bits() {
        let k = [0; 16];
        let initial = [0xff; 16];
        let got = aes_ctr(&k, &initial, 3, &[0; 32]).unwrap();
        let mut next = initial;
        next[15] = 0xf8;
        assert_eq!(&got[16..], aes_ctr(&k, &next, 128, &[0; 16]).unwrap());
        assert!(aes_ctr(&k, &initial, 1, &[0; 33]).is_err());
        for n in [0, 129] {
            assert!(aes_ctr(&k, &initial, n, &[]).is_err());
        }
        assert!(aes_ctr(&k, &[0; 15], 128, &[]).is_err());
    }

    #[test]
    fn cbc_gcm_and_kw_integrity() {
        let key = [0; 16];
        let mut ct = aes_cbc(&key, &key, &[5; 16], true).unwrap();
        assert_eq!(ct.len(), 32);
        ct[15] ^= 1;
        assert!(aes_cbc(&key, &key, &ct, false).is_err());
        assert!(aes_cbc(&key, &[], &ct, false).is_err());
        assert_eq!(
            aes_gcm(&key, &[0; 12], &[], &[], 4, true).unwrap(),
            hex("58e2fcce")
        );
        for tag in [4, 8, 12, 13, 14, 15, 16] {
            let mut ct = aes_gcm(&key, &[1; 32], b"aad", b"text", tag, true).unwrap();
            assert_eq!(
                aes_gcm(&key, &[1; 32], b"aad", &ct, tag, false).unwrap(),
                b"text"
            );
            ct[0] ^= 1;
            assert!(aes_gcm(&key, &[1; 32], b"aad", &ct, tag, false).is_err());
        }
        let kek = hex("000102030405060708090a0b0c0d0e0f");
        let data = hex("00112233445566778899aabbccddeeff");
        let mut wrapped = aes_kw(&kek, &data, true).unwrap();
        assert_eq!(
            wrapped,
            hex("1fa68b0a8112b447aef34bd8fb5a7b829d3e862371d2cfe5")
        );
        assert_eq!(aes_kw(&kek, &wrapped, false).unwrap(), data);
        wrapped[1] ^= 1;
        assert!(aes_kw(&kek, &wrapped, false).is_err());
    }

    #[test]
    fn oaep_binary_label_and_modulus_bound() {
        let private = rsa_ops::generate(1024, &[1, 0, 1]).unwrap();
        let public = rsa::RsaPublicKey::from(&private);
        let hash = Hash::Sha256;
        let label = Some(vec![0xff, 0, 0x80]);
        let ciphertext = rsa_ops::oaep_encrypt(&public, hash, label.clone(), &[1; 62]).unwrap();
        assert_eq!(
            rsa_ops::oaep_decrypt(&private, hash, label, &ciphertext).unwrap(),
            [1; 62]
        );
        assert!(
            rsa_ops::oaep_decrypt(&private, hash, Some(vec![0xfe, 0, 0x80]), &ciphertext).is_err()
        );
        assert!(rsa_ops::oaep_encrypt(&public, hash, None, &[1; 63]).is_err());
        assert!(rsa_ops::oaep_decrypt(&private, hash, None, &ciphertext[1..]).is_err());
    }

    #[test]
    fn pss_salt_bounds_and_crt_validation() {
        let key = rsa_ops::generate(1024, &[1, 0, 1]).unwrap();
        let public = rsa::RsaPublicKey::from(&key);
        let hash = Hash::Sha256;
        let digest = hash.digest(b"message");
        let sig = rsa_ops::pss_sign(&key, hash, 94, &digest).unwrap();
        assert!(rsa_ops::pss_verify(&public, hash, 94, &digest, &sig));
        assert!(!rsa_ops::pss_verify(
            &public,
            hash,
            usize::MAX,
            &digest,
            &sig
        ));
        assert!(rsa_ops::pss_sign(&key, hash, 95, &digest).is_err());
        let parts = rsa_ops::private_jwk(&key);
        assert!(
            rsa_ops::private_from_parts(&parts[0], &parts[1], &parts[2], &[1], &parts[4]).is_err()
        );
    }

    #[test]
    fn chacha20_poly1305_rfc8439() {
        let k = (0x80..=0x9f).collect::<Vec<_>>();
        let iv = hex("070000004041424344454647");
        let aad = hex("50515253c0c1c2c3c4c5c6c7");
        let msg = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let mut ct = aead::chacha(&k, &iv, &aad, msg, true).unwrap();
        assert_eq!(
            ct,
            hex(concat!(
                "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d6",
                "3dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b36",
                "92ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc",
                "3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691"
            ))
        );
        assert_eq!(aead::chacha(&k, &iv, &aad, &ct, false).unwrap(), msg);
        ct[0] ^= 1;
        assert!(aead::chacha(&k, &iv, &aad, &ct, false).is_err());
        assert!(aead::chacha(&k, &iv[1..], &aad, msg, true).is_err());
    }

    #[test]
    fn ocb_rfc7253() {
        let key = (0..16).collect::<Vec<_>>();
        for (suffix, size, expected) in [
            (0, 0, "785407bfffc8ad9edcc5520ac9111ee6"),
            (1, 8, "6820b3657b6f615a5725bda0d3b4eb3a257c9af1f8f03009"),
            (
                4,
                16,
                "571d535b60b277188be5147170a9a22c3ad7a4ff3835b8c5701c1ccec8fc3358",
            ),
            (
                7,
                24,
                "1ca2207308c87c010756104d8840ce1952f09673a448a122c92c62241051f57356d7f3c90bb0e07f",
            ),
        ] {
            let mut iv = hex("bbaa99887766554433221100");
            iv[11] = suffix;
            let msg = (0..size).collect::<Vec<_>>();
            let mut ct = aead::ocb::<aes::Aes128>(&key, &iv, &msg, &msg, 16, true).unwrap();
            assert_eq!(ct, hex(expected));
            assert_eq!(
                aead::ocb::<aes::Aes128>(&key, &iv, &msg, &ct, 16, false).unwrap(),
                msg
            );
            ct[0] ^= 1;
            assert!(aead::ocb::<aes::Aes128>(&key, &iv, &msg, &ct, 16, false).is_err());
        }
        assert!(aead::ocb::<aes::Aes128>(&key, &key, &[], &[], 16, true).is_err());
    }

    #[test]
    fn sha3_shake_and_kmac_vectors() {
        for (length, expected) in [
            (
                32,
                "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532",
            ),
            (
                48,
                "ec01498288516fc926459f58e2c6ad8df9b473cb0fc08c2596da7cf0e49be4b298d88cea927ac7f539f1edf228376d25",
            ),
            (
                64,
                "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0",
            ),
        ] {
            assert_eq!(keccak::sha3(b"abc", length), hex(expected));
        }
        let x = [0, 1, 2, 3];
        let k: Vec<_> = (0x40..=0x5f).collect();
        assert_eq!(
            keccak::xof(168, &x, 32, &[], b"Email Signature", None),
            hex("c1c36925b6409a04f1b504fcbca9d82b4017277cb5ed2b2065fc1d3814d5aaf5")
        );
        assert_eq!(
            keccak::xof(136, &x, 64, &[], b"Email Signature", None),
            hex(
                "d008828e2b80ac9d2218ffee1d070c48b8e4c87bff32c9699d5b6896eee0edd164020e2be0560858d9c00c037e34a96937c561a74c412bb4c746469527281c8c"
            )
        );
        assert_eq!(
            keccak::xof(168, &[], 32, &[], &[], Some(31)),
            hex("1e415f1c5983aff2169217277d17bb538cd945a397ddec541f1ce41af2c1b74c")
        );
        assert_eq!(
            keccak::xof(136, &[], 64, &[], &[], Some(31)),
            hex(
                "367a329dafea871c7802ec67f905ae13c57695dc2c6663c61035f59a18f8e7db11edc0e12e91ea60eb6b32df06dd7f002fbafabb6e13ec1cc20d995547600db0"
            )
        );
        assert_eq!(
            keccak::kmac(168, &k, &x, 32, &[]),
            hex("e5780b0d3ea6f7d3a429c5706aa43a00fadbd7d49628839e3187243f456ee14e")
        );
        assert_eq!(
            keccak::kmac(136, &k, &x, 64, b"My Tagged Application"),
            hex(
                "20c570c31346f703c9ac36c61c03cb64c3970d0cfc787e9b79599d273a68d2f7f69d4cc3de9d104a351689f27cf6f5951f0103f33f4f24871024d9c27773a8dd"
            )
        );
    }
    #[test]
    fn p521_encoding_agreement_and_signatures() {
        let mut d = [0; 66];
        d[65] = 1;
        let base = p521::public(&d).unwrap();
        assert_eq!(base.len(), 133);
        assert_eq!(
            &base[1..67],
            hex(
                "00c6858e06b70404e9cd9e3ecb662395b4429c648139053fb521f828af606b4d3dbaa14b5e77efe75928fe1dc127a2ffa8de3348b3c1856a429bf97e7e31c2e5bd66"
            )
        );
        let (other, q) = p521::generate().unwrap();
        assert_eq!(p521::agree(&other, &base).unwrap(), &q[1..67]);
        let pkcs8 = p521::private(&d).unwrap();
        assert_eq!(p521::read_private(&pkcs8).unwrap(), d);
        assert_eq!(p521::read_spki(&p521::spki(&base)).unwrap(), base);
        let mut bad = base.clone();
        bad[3] ^= 1;
        assert!(p521::normalize(&bad).is_err());
        assert!(p521::public(&[0; 66]).is_err());
        let digest = Sha512::digest(b"test");
        let sig = p521::sign(&d, &digest).unwrap();
        assert!(p521::verify(&base, &digest, &sig));
        assert!(!p521::verify(&base, &[0; 64], &sig));
    }

    #[test]
    fn ml_dsa_keys_and_signatures() {
        // SHA-256 over the raw public keys from WPT 9aa0ce3053.
        for (name, seed, fingerprint, size) in [
            (
                "ML-DSA-44",
                "99155f633096da7cbe087a8948b84f767b10f901c823c240b1dd2bc87005c93e",
                "4d57af75764e4550564150f6e3033cd6fec18f43e566e7d45b1424876bb5070a",
                2420,
            ),
            (
                "ML-DSA-65",
                "84a4894b7b46a4b2039cce10c31a85bab0c36630fe231d42671143982607828b",
                "4b473850530cb7ad97ec77e8bd636e8766709c9e94b57934cd3a4ad7d7e5453c",
                3309,
            ),
            (
                "ML-DSA-87",
                "a1506d914c6d658c7527e43397dd6d4c25f6a47974335a4cd03bfe6983441251",
                "7a4f48e6e8afd10e2bd0f815f06ef4791573ebb42cfccef16c5e1617990f9f73",
                4627,
            ),
        ] {
            let dsa = Dsa::parse(name).unwrap();
            let seed = hex(seed);
            let key = dsa.public(&seed).unwrap();
            assert_eq!(Sha256::digest(&key).to_vec(), hex(fingerprint), "{name}");
            let mut sig = dsa.sign(&seed, b"context", b"example").unwrap();
            assert_eq!(sig.len(), size);
            assert!(dsa.verify(&key, b"context", b"example", &sig).unwrap());
            assert!(!dsa.verify(&key, b"", b"example", &sig).unwrap());
            assert!(dsa.verify(&key, &[0; 256], b"example", &sig).is_err());
            sig[size - 1] = 255;
            assert!(!dsa.verify(&key, b"context", b"example", &sig).unwrap());
        }
    }

    #[test]
    fn kem_public_keys_match_wpt_fixtures() {
        // SHA-256 fingerprints of the raw-public fixtures at WPT 9aa0ce3053.
        for (name, seed, fingerprint) in [
            (
                "ML-KEM-512",
                "a526c1a4847a68ad53d6e31fe7b798e4608c4117538308cdf5c07ae2f45e866d763cadcb194bbd901625a3354e95b95082eba1318da00b2898128e1e38fc81d3",
                "05da6bf3c3214ffeb92feed9676872406a98b683a14f17b4adae5abb5256686c",
            ),
            (
                "ML-KEM-768",
                "a6c81d64c63050a48fd7026c6aa2e76b6f8f020eb7fd9c115bd54bc87059f337c909f0aac05634e47a10498b1e0be0758f027c153f5bd25ea07b63bdac3debbf",
                "ff808255d773257122a4d6ed48589a9e210bee2186a68ee880fbb6270e659bd2",
            ),
            (
                "ML-KEM-1024",
                "9875b2e6b586f481a77da608b55fced28870db7d06767a5326f439cd32623b2ee8421191ccfca2b97474f21c84c1fb4127036591ae15c390ea0e9e2031398e71",
                "13f1bfe5bf3fbc7586a325b41ffb0e368c950dc21a425b97cd30a3b8aa033cc7",
            ),
            (
                "MLKEM768-X25519",
                "",
                "3bb0b003f553f49f38bab31546b7f4fdd323c74cbf4aaf97d9703ede4e83eff7",
            ),
            (
                "MLKEM768-P256",
                "",
                "2627712d7aa5b010d292dfaef982ff9dd66ccdadb35804780b9d891c7fe29526",
            ),
            (
                "MLKEM1024-P384",
                "",
                "9275d0f9dfe19bd24a15364a9e010baf1ec4b78211c03263c3d6a94025de98f8",
            ),
        ] {
            let kem = Kem::parse(name).unwrap();
            let seed = if seed.is_empty() {
                vec![0; 32]
            } else {
                hex(seed)
            };
            let mut pubkey = kem.public(&seed).unwrap();
            assert_eq!(Sha256::digest(&pubkey).to_vec(), hex(fingerprint), "{name}");
            kem.validate_public(&pubkey).unwrap();
            assert!(kem.public(&seed[1..]).is_err());
            if let Some(oid) = kem.oid() {
                for (priv_key, input) in [(true, &seed), (false, &pubkey)] {
                    let encoded = seed_der(oid, priv_key, input);
                    assert_eq!(
                        &parse_seed_der(oid, priv_key, &encoded, input.len()).unwrap(),
                        input
                    );
                    assert!(parse_seed_der(oid, priv_key, &encoded[1..], input.len()).is_err());
                }
            }
            pubkey[..3].fill(255);
            assert!(kem.validate_public(&pubkey).is_err());
        }
    }
}
