//! The one place that names the ML-DSA library (ebab8 12-05 15:59: the repo uses one ML-DSA
//! implementation, the choice is still open; changing it touches this file only).
//! The ticket code ([`crate`]) sees a public key, a `verify` and, in tests, a signer.
//!
//! ML-DSA-65 (FIPS 204), pure signing mode with a context string. Sizes: public key
//! [`PUBLIC_LEN`], signature [`SIGNATURE_LEN`].

use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa65};

pub const PUBLIC_LEN: usize = 1952;
pub const SIGNATURE_LEN: usize = 3309;

pub struct PublicKey(ml_dsa::VerifyingKey<MlDsa65>);

impl PublicKey {
    /// The FIPS 204 encoding of the public key; `None` for any other length.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let enc = EncodedVerifyingKey::<MlDsa65>::try_from(bytes).ok()?;
        Some(Self(ml_dsa::VerifyingKey::<MlDsa65>::decode(&enc)))
    }

    /// True only for a well-formed signature of `message` under `context` by this key.
    pub fn verify(&self, message: &[u8], context: &[u8], signature: &[u8]) -> bool {
        if signature.len() != SIGNATURE_LEN {
            return false;
        }
        let Ok(enc) = EncodedSignature::<MlDsa65>::try_from(signature) else {
            return false;
        };
        let Some(sig) = ml_dsa::Signature::<MlDsa65>::decode(&enc) else {
            return false;
        };
        self.0.verify_with_context(message, context, &sig)
    }
}

/// The issuing side's key (aibd `ctl login-key init`, slice 3 commit 2), made from its 32-byte
/// seed (FIPS 204 ξ): the seed is all aibd keeps. Signing comes with the ticket (commit 3).
pub struct SigningKey(ml_dsa::ExpandedSigningKey<MlDsa65>);

impl SigningKey {
    /// Bytes of the seed a key is made from.
    pub const SEED_LEN: usize = 32;

    pub fn from_seed(seed: &[u8; Self::SEED_LEN]) -> Self {
        Self(ml_dsa::ExpandedSigningKey::<MlDsa65>::from_seed(
            &ml_dsa::Seed::from(*seed),
        ))
    }

    /// The public key, [`PUBLIC_LEN`] bytes: what the host's `mldsa65` key file carries.
    pub fn public_bytes(&self) -> Vec<u8> {
        self.0.verifying_key().encode().as_slice().to_vec()
    }

    /// ML-DSA.Sign (FIPS 204 Algorithm 2, pure mode) of `message` with `context`, `rnd` the 32
    /// bytes the caller drew (this crate does no I/O). Hedged when `rnd` is random (c2f0b 07:40:
    /// a real ticket is always signed so); all zeros is the standard's deterministic variant, for
    /// fixtures and tests only. `None`: a context longer than 255 bytes.
    pub fn sign(&self, message: &[u8], context: &[u8], rnd: &[u8; 32]) -> Option<Vec<u8>> {
        let len = u8::try_from(context.len()).ok()?;
        // M' = 0 || |ctx| || ctx || M (Algorithm 2 line 10)
        let sig = self
            .0
            .sign_internal(&[&[0, len], context, message], &(*rnd).into());
        Some(sig.encode().as_slice().to_vec())
    }
}

/// Test signer: a key from a 32-byte seed, deterministic signatures.
#[cfg(any(test, feature = "testkit"))]
pub struct TestSigner(ml_dsa::ExpandedSigningKey<MlDsa65>);

#[cfg(any(test, feature = "testkit"))]
#[allow(clippy::unwrap_used)] // test support only: was cfg(test), where clippy allows unwrap
impl TestSigner {
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self(ml_dsa::ExpandedSigningKey::<MlDsa65>::from_seed(
            &ml_dsa::Seed::from(seed),
        ))
    }

    pub fn public_bytes(&self) -> Vec<u8> {
        self.0.verifying_key().encode().as_slice().to_vec()
    }

    pub fn sign(&self, message: &[u8], context: &[u8]) -> Vec<u8> {
        self.0
            .sign_deterministic(message, context)
            .unwrap()
            .encode()
            .as_slice()
            .to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(h: &str) -> Vec<u8> {
        if h == "-" {
            return Vec::new();
        }
        assert!(h.len().is_multiple_of(2), "reason: even hex");
        (0..h.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The issuing key made from a seed is the test signer's key from the same seed.
    #[test]
    fn a_signing_key_from_a_seed_has_the_test_signers_public_key() {
        let seed = [9u8; SigningKey::SEED_LEN];
        let k = SigningKey::from_seed(&seed);
        assert_eq!(k.public_bytes().len(), PUBLIC_LEN, "reason: public_len");
        assert_eq!(
            k.public_bytes(),
            TestSigner::from_seed(seed).public_bytes(),
            "reason: same_seed_same_key"
        );
        assert!(
            PublicKey::from_bytes(&k.public_bytes()).is_some(),
            "reason: decodes"
        );
        assert_ne!(
            SigningKey::from_seed(&[8u8; SigningKey::SEED_LEN]).public_bytes(),
            k.public_bytes(),
            "reason: another_seed_another_key"
        );
    }

    /// All-zero rnd is the standard's deterministic variant: the same bytes the library's own
    /// sign_deterministic gives, so M' is put together as FIPS 204 says.
    #[test]
    fn signing_with_zero_rnd_is_the_deterministic_variant() {
        let seed = [11u8; SigningKey::SEED_LEN];
        let ours = SigningKey::from_seed(&seed)
            .sign(b"text", b"ctx", &[0u8; 32])
            .unwrap();
        assert_eq!(
            ours,
            TestSigner::from_seed(seed).sign(b"text", b"ctx"),
            "reason: zero_rnd_is_deterministic"
        );
        assert_eq!(ours.len(), SIGNATURE_LEN, "reason: signature_len");
    }

    /// A hedged signature (random rnd) differs each time and still verifies.
    #[test]
    fn a_hedged_signature_differs_and_verifies() {
        let k = SigningKey::from_seed(&[12u8; SigningKey::SEED_LEN]);
        let public = PublicKey::from_bytes(&k.public_bytes()).unwrap();
        let a = k.sign(b"text", b"ctx", &[1u8; 32]).unwrap();
        let b = k.sign(b"text", b"ctx", &[2u8; 32]).unwrap();
        assert_ne!(a, b, "reason: hedged_differs");
        assert!(
            public.verify(b"text", b"ctx", &a),
            "reason: hedged_a_verifies"
        );
        assert!(
            public.verify(b"text", b"ctx", &b),
            "reason: hedged_b_verifies"
        );
        assert!(
            !public.verify(b"text", b"other", &a),
            "reason: context_bound"
        );
        assert!(
            k.sign(b"t", &[0u8; 256], &[0u8; 32]).is_none(),
            "reason: long_context"
        );
    }

    #[test]
    fn nist_acvp_sigver_vectors_give_nists_answers() {
        let file = include_str!("../fixtures/acvp-mldsa65-sigver.txt");
        let mut seen = Vec::new();
        for line in file.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = line.split(' ').collect();
            let [tc, want, pk, msg, ctx, sig] = f.as_slice() else {
                panic!("reason: six fields");
            };
            let k = PublicKey::from_bytes(&unhex(pk)).unwrap();
            let got = k.verify(&unhex(msg), &unhex(ctx), &unhex(sig));
            assert_eq!(got, *want == "pass", "reason: tc {tc}");
            seen.push((*tc, *want));
        }
        assert_eq!(
            seen,
            [
                ("32", "pass"),
                ("33", "fail"),
                ("40", "fail"),
                ("32ctx", "fail")
            ],
            "reason: the three NIST cases and the one derived from tc 32"
        );
    }

    /// The library is checked against a second, independent implementation (fips204): the same
    /// seed gives the same public key, and each verifies what the other signed, with a context.
    #[test]
    fn a_second_implementation_agrees_on_keys_and_signatures() {
        use fips204::ml_dsa_65;
        use fips204::traits::{KeyGen, SerDes, Signer, Verifier};
        let long = vec![0x5a_u8; 4096];
        let ctx255 = [0x33_u8; 255];
        let cases: [(&[u8], &[u8]); 4] = [
            (b"v=1\nrid=r1\n", b"ez2-login-ticket-v1"),
            (b"", b""),
            (b"m", b""),
            (&long, &ctx255),
        ];
        for seed in [[3_u8; 32], [0xa5; 32], [0; 32]] {
            let ours = TestSigner::from_seed(seed);
            let (pk2, sk2) = ml_dsa_65::KG::keygen_from_seed(&seed);
            let pk2_bytes = pk2.into_bytes();
            assert_eq!(ours.public_bytes(), pk2_bytes.to_vec(), "reason: same key");
            let theirs = ml_dsa_65::PublicKey::try_from_bytes(pk2_bytes).unwrap();
            let k = PublicKey::from_bytes(&pk2_bytes).unwrap();
            for (msg, ctx) in cases {
                // ours signs, theirs verifies
                let s1: [u8; SIGNATURE_LEN] = ours.sign(msg, ctx).try_into().unwrap();
                assert!(theirs.verify(msg, &s1, ctx), "reason: theirs takes ours");
                assert!(
                    !theirs.verify(msg, &s1, b"another"),
                    "reason: theirs, context"
                );
                // theirs signs (hedged), ours verifies
                let s2 = sk2.try_sign_with_seed(&[9; 32], msg, ctx).unwrap();
                assert!(k.verify(msg, ctx, &s2), "reason: ours takes theirs");
                assert!(!k.verify(msg, b"another", &s2), "reason: ours, context");
                // one flipped bit: both say no, on both signatures
                for i in [0, 40, SIGNATURE_LEN - 1] {
                    let (mut b1, mut b2) = (s1, s2);
                    b1[i] ^= 1;
                    b2[i] ^= 1;
                    assert_eq!(
                        (k.verify(msg, ctx, &b1), theirs.verify(msg, &b1, ctx)),
                        (false, false),
                        "reason: flipped ours at {i}"
                    );
                    assert_eq!(
                        (k.verify(msg, ctx, &b2), theirs.verify(msg, &b2, ctx)),
                        (false, false),
                        "reason: flipped theirs at {i}"
                    );
                }
            }
        }
    }

    /// A third implementation (AWS-LC), which signs and verifies with an empty context only.
    /// Unix only, as its dev-dependency is (it builds C); before slice 3 the whole module was unix-only.
    #[cfg(unix)]
    #[test]
    fn a_third_implementation_agrees_with_an_empty_context() {
        use aws_lc_rs::signature::{
            KeyPair, PqdsaKeyPair, UnparsedPublicKey, ML_DSA_65, ML_DSA_65_SIGNING,
        };
        for seed in [[3_u8; 32], [0xa5; 32]] {
            let ours = TestSigner::from_seed(seed);
            let kp = PqdsaKeyPair::from_seed(&ML_DSA_65_SIGNING, &seed).unwrap();
            let pk = kp.public_key().as_ref().to_vec();
            assert_eq!(ours.public_bytes(), pk, "reason: same key");
            let k = PublicKey::from_bytes(&pk).unwrap();
            let theirs = UnparsedPublicKey::new(&ML_DSA_65, &pk);
            for msg in [&b"v=1\nrid=r1\n"[..], b""] {
                let mut s2 = vec![0_u8; ML_DSA_65_SIGNING.signature_len()];
                let n = kp.sign(msg, &mut s2).unwrap();
                s2.truncate(n);
                assert!(k.verify(msg, b"", &s2), "reason: ours takes theirs");
                assert!(!k.verify(msg, b"another", &s2), "reason: ours, context");
                let s1 = ours.sign(msg, b"");
                assert!(theirs.verify(msg, &s1).is_ok(), "reason: theirs takes ours");
                let mut bad = s1.clone();
                bad[40] ^= 1;
                assert!(theirs.verify(msg, &bad).is_err(), "reason: theirs, flipped");
                assert!(!k.verify(msg, b"", &bad), "reason: ours, flipped");
            }
        }
    }

    #[test]
    fn sizes_are_the_fips_204_ml_dsa_65_sizes() {
        let s = TestSigner::from_seed([3; 32]);
        assert_eq!(s.public_bytes().len(), PUBLIC_LEN, "reason: public");
        assert_eq!(s.sign(b"m", b"c").len(), SIGNATURE_LEN, "reason: signature");
    }

    #[test]
    fn verify_is_true_only_for_this_key_message_context_and_length() {
        let s = TestSigner::from_seed([3; 32]);
        let k = PublicKey::from_bytes(&s.public_bytes()).unwrap();
        let sig = s.sign(b"m", b"c");
        assert!(k.verify(b"m", b"c", &sig), "reason: good");
        assert!(!k.verify(b"x", b"c", &sig), "reason: message");
        assert!(!k.verify(b"m", b"d", &sig), "reason: context");
        assert!(!k.verify(b"m", b"c", &sig[1..]), "reason: short");
        let other = TestSigner::from_seed([4; 32]);
        let ko = PublicKey::from_bytes(&other.public_bytes()).unwrap();
        assert!(!ko.verify(b"m", b"c", &sig), "reason: key");
        assert!(
            PublicKey::from_bytes(&s.public_bytes()[1..]).is_none(),
            "reason: key length"
        );
    }
}
