//! `X25519MLKEM768`, the hybrid key exchange every outbound connection offers first (#2213,
//! RFC-0081 §4).
//!
//! RFC 10024 defines the group. Its three layouts are the whole of the glue, and each puts the
//! ML-KEM element first and the X25519 element second:
//!
//! | | ML-KEM-768 | X25519 | Total |
//! |---|---|---|---|
//! | Client share (§4.1) | encapsulation key, 1184 B | public key, 32 B | 1216 B |
//! | Server share (§4.2) | ciphertext, 1088 B | public key, 32 B | 1120 B |
//! | Shared secret (§4.3) | 32 B | 32 B | 64 B |
//!
//! ML-KEM-768 is RustCrypto's `ml-kem`; X25519 is rustls's own `ring` group, used whole, and the
//! randomness is `ring`'s. The session key is derived from both secrets, so a flaw in the
//! unaudited ML-KEM half leaves a connection at X25519 strength and no weaker.
//!
//! # The X25519 share is reused
//!
//! rustls sends the classical half of a hybrid share a second time, as its own `X25519` entry,
//! when the group's [`ActiveKeyExchange::hybrid_component`] names it and the provider also offers
//! `X25519` (`client/hs.rs` in rustls 0.23.46). A server without the hybrid picks that entry, and
//! rustls finishes with [`ActiveKeyExchange::complete_hybrid_component`]: one X25519 key pair
//! serves both offers, and a classical-only server costs no `HelloRetryRequest`. rustls's own
//! `aws_lc_rs::pq::hybrid` does the same, and this module is meant to be read against it.
//!
//! # Failures
//!
//! RFC 10024 §4.2 asks for `illegal_parameter` on a share of the wrong length, an encapsulation
//! key that fails FIPS 203 §7.2's check, or a bad X25519 share. Each is returned here as
//! [`PeerMisbehaved::InvalidKeyShare`], which rustls answers with that alert. ML-KEM
//! decapsulation itself cannot fail: a forged ciphertext yields an unrelated secret (implicit
//! rejection) and the handshake fails at `Finished`.

use ml_kem::array::Array;
use ml_kem::kem::Decapsulate;
use ml_kem::{DecapsulationKey, EncapsulationKey, KeyExport, MlKem768, Seed, B32};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::crypto::{ActiveKeyExchange, CompletedKeyExchange, SharedSecret, SupportedKxGroup};
use rustls::ffdhe_groups::FfdheGroup;
use rustls::{Error, NamedGroup, PeerMisbehaved, ProtocolVersion};
use zeroize::Zeroize;

/// The group, for `CryptoProvider::kx_groups`.
pub(super) static X25519MLKEM768: &dyn SupportedKxGroup = &X25519MlKem768;

/// The classical half: rustls's `ring` X25519, the same group the provider offers on its own.
fn classical() -> &'static dyn SupportedKxGroup {
    rustls::crypto::ring::kx_group::X25519
}

/// An ML-KEM-768 encapsulation key.
const ENCAPSULATION_KEY_LEN: usize = 1184;
/// An ML-KEM-768 ciphertext.
const CIPHERTEXT_LEN: usize = 1088;
/// An X25519 public key.
const X25519_LEN: usize = 32;

#[derive(Debug)]
struct X25519MlKem768;

impl SupportedKxGroup for X25519MlKem768 {
    /// The client's half: an ML-KEM key pair and an X25519 key pair, offered as one share.
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let mut seed = Seed::default();
        fill(&mut seed)?;
        let decapsulation = DecapsulationKey::<MlKem768>::from_seed(seed);
        seed.as_mut_slice().zeroize();
        let classical = classical().start()?;
        let share = concat(
            &decapsulation.encapsulation_key().to_bytes(),
            classical.pub_key(),
        );
        Ok(Box::new(Active {
            decapsulation,
            classical,
            share,
        }))
    }

    /// The server's half, which yidam never plays but the tests do: encapsulate to the client's
    /// key and answer its X25519 share.
    fn start_and_complete(&self, client_share: &[u8]) -> Result<CompletedKeyExchange, Error> {
        let (key, peer) = split(client_share, ENCAPSULATION_KEY_LEN)?;
        let key = Array::try_from(key).map_err(|_| invalid())?;
        let encapsulation = EncapsulationKey::<MlKem768>::new(&key).map_err(|_| invalid())?;
        let mut m = B32::default();
        fill(&mut m)?;
        let (ciphertext, post_quantum) = encapsulation.encapsulate_deterministic(&m);
        m.as_mut_slice().zeroize();
        let classical = classical().start_and_complete(peer)?;
        Ok(CompletedKeyExchange {
            group: self.name(),
            pub_key: concat(&ciphertext, &classical.pub_key),
            secret: combine(&post_quantum, classical.secret.secret_bytes()),
        })
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    /// RFC 10024 defines the group for TLS 1.3 alone; a TLS 1.2 connection negotiates a
    /// classical group as it did before.
    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

struct Active {
    decapsulation: DecapsulationKey<MlKem768>,
    classical: Box<dyn ActiveKeyExchange>,
    share: Vec<u8>,
}

impl ActiveKeyExchange for Active {
    /// The server chose the hybrid: decapsulate its ciphertext and answer its X25519 share.
    fn complete(self: Box<Self>, server_share: &[u8]) -> Result<SharedSecret, Error> {
        let (ciphertext, peer) = split(server_share, CIPHERTEXT_LEN)?;
        let ciphertext = Array::try_from(ciphertext).map_err(|_| invalid())?;
        let post_quantum = self.decapsulation.decapsulate(&ciphertext);
        let classical = self.classical.complete(peer)?;
        Ok(combine(&post_quantum, classical.secret_bytes()))
    }

    fn hybrid_component(&self) -> Option<(NamedGroup, &[u8])> {
        Some((self.classical.group(), self.classical.pub_key()))
    }

    /// The server chose plain X25519, from the share [`Self::hybrid_component`] offered.
    fn complete_hybrid_component(
        self: Box<Self>,
        server_share: &[u8],
    ) -> Result<SharedSecret, Error> {
        self.classical.complete(server_share)
    }

    fn pub_key(&self) -> &[u8] {
        &self.share
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}

/// `(ML-KEM element, X25519 element)` of a share whose ML-KEM element is `first` bytes long.
fn split(share: &[u8], first: usize) -> Result<(&[u8], &[u8]), Error> {
    if share.len() != first + X25519_LEN {
        return Err(invalid());
    }
    Ok(share.split_at(first))
}

/// RFC 10024 §4.1 and §4.2: the ML-KEM element, then the X25519 one.
fn concat(post_quantum: &[u8], classical: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(post_quantum.len() + classical.len());
    out.extend_from_slice(post_quantum);
    out.extend_from_slice(classical);
    out
}

/// RFC 10024 §4.3: the ML-KEM secret, then the X25519 one. [`SharedSecret`] wipes it on drop.
fn combine(post_quantum: &[u8], classical: &[u8]) -> SharedSecret {
    SharedSecret::from(concat(post_quantum, classical))
}

fn fill(buf: &mut [u8]) -> Result<(), Error> {
    SystemRandom::new()
        .fill(buf)
        .map_err(|_| Error::FailedToGetRandomBytes)
}

fn invalid() -> Error {
    PeerMisbehaved::InvalidKeyShare.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::agreement;

    fn group() -> &'static dyn SupportedKxGroup {
        X25519MLKEM768
    }

    #[test]
    fn the_group_is_rfc_10024s_codepoint_and_tls_1_3_only() {
        assert_eq!(group().name(), NamedGroup::X25519MLKEM768);
        assert_eq!(u16::from(group().name()), 0x11ec);
        assert!(group().usable_for_version(ProtocolVersion::TLSv1_3));
        assert!(!group().usable_for_version(ProtocolVersion::TLSv1_2));
        assert!(group().ffdhe_group().is_none());
    }

    /// RFC 10024 §4.1: the encapsulation key, then the X25519 key, 1216 bytes. The X25519 key
    /// is the one offered again on its own, so the two offers share one key pair.
    #[test]
    fn the_client_share_is_the_encapsulation_key_then_the_x25519_key() {
        let active = group().start().unwrap();
        let share = active.pub_key();
        assert_eq!(share.len(), 1216);
        let (key, x25519) = share.split_at(ENCAPSULATION_KEY_LEN);
        EncapsulationKey::<MlKem768>::new(&Array::try_from(key).unwrap())
            .expect("the first 1184 bytes are an ML-KEM-768 encapsulation key");
        let (component, component_share) = active.hybrid_component().unwrap();
        assert_eq!(component, NamedGroup::X25519);
        assert_eq!(component_share, x25519);
    }

    /// The combiner, against a server built from the two primitives directly and not from
    /// this module: RFC 10024 §4.2's server share and §4.3's secret, byte for byte.
    #[test]
    fn the_secret_is_the_ml_kem_secret_then_the_x25519_secret() {
        let client = group().start().unwrap();
        let (key, client_x25519) = client.pub_key().split_at(ENCAPSULATION_KEY_LEN);

        let encapsulation =
            EncapsulationKey::<MlKem768>::new(&Array::try_from(key).unwrap()).unwrap();
        let (ciphertext, ml_kem_secret) =
            encapsulation.encapsulate_deterministic(&[7u8; 32].into());

        let rng = SystemRandom::new();
        let server_key =
            agreement::EphemeralPrivateKey::generate(&agreement::X25519, &rng).unwrap();
        let server_x25519 = server_key.compute_public_key().unwrap();
        let x25519_secret = agreement::agree_ephemeral(
            server_key,
            &agreement::UnparsedPublicKey::new(&agreement::X25519, client_x25519),
            |s| s.to_vec(),
        )
        .unwrap();

        let server_share = [ciphertext.as_slice(), server_x25519.as_ref()].concat();
        assert_eq!(server_share.len(), 1120);
        let secret = client.complete(&server_share).unwrap();
        assert_eq!(
            secret.secret_bytes(),
            [ml_kem_secret.as_slice(), &x25519_secret].concat()
        );
    }

    #[test]
    fn the_server_half_agrees_with_the_client_half() {
        let client = group().start().unwrap();
        let server = group().start_and_complete(client.pub_key()).unwrap();
        assert_eq!(server.group, NamedGroup::X25519MLKEM768);
        assert_eq!(server.pub_key.len(), 1120);
        let secret = client.complete(&server.pub_key).unwrap();
        assert_eq!(secret.secret_bytes().len(), 64);
        assert_eq!(secret.secret_bytes(), server.secret.secret_bytes());
    }

    /// A server that picked plain X25519 answers the component share, and the client finishes
    /// with the X25519 key pair it already made.
    #[test]
    fn a_classical_answer_completes_with_the_reused_x25519_key() {
        let client = group().start().unwrap();
        let (_, component_share) = client.hybrid_component().unwrap();
        let server = classical().start_and_complete(component_share).unwrap();
        let secret = client.complete_hybrid_component(&server.pub_key).unwrap();
        assert_eq!(secret.secret_bytes(), server.secret.secret_bytes());
    }

    #[test]
    fn a_server_share_of_the_wrong_length_is_refused() {
        for len in [0, 32, 1088, 1119, 1121, 1216] {
            let client = group().start().unwrap();
            let err = client.complete(&vec![1u8; len]).err().expect("refused");
            assert_eq!(err, invalid(), "{len} bytes");
        }
    }

    #[test]
    fn a_client_share_of_the_wrong_length_is_refused() {
        for len in [0, 32, 1184, 1215, 1217] {
            let err = group()
                .start_and_complete(&vec![1u8; len])
                .err()
                .expect("refused");
            assert_eq!(err, invalid(), "{len} bytes");
        }
    }

    /// FIPS 203 §7.2's modulus check: every 12-bit coefficient of `0xff` bytes is 4095, which
    /// is not below q = 3329.
    #[test]
    fn an_encapsulation_key_out_of_range_is_refused() {
        let client = group().start().unwrap();
        let mut share = client.pub_key().to_vec();
        share[..ENCAPSULATION_KEY_LEN].fill(0xff);
        let err = group().start_and_complete(&share).err().expect("refused");
        assert_eq!(err, invalid());
    }

    /// RFC 7748 §6.1's check: a low-order X25519 point yields an all-zero secret, which `ring`
    /// refuses and this module passes on.
    #[test]
    fn an_all_zero_x25519_share_is_refused() {
        let client = group().start().unwrap();
        let server = group().start_and_complete(client.pub_key()).unwrap();
        let mut share = server.pub_key.clone();
        share[CIPHERTEXT_LEN..].fill(0);
        assert!(client.complete(&share).is_err());
    }

    /// Implicit rejection: a tampered ciphertext is not an error here, it is a different
    /// secret, so the handshake fails where the keys are first used.
    #[test]
    fn a_tampered_ciphertext_yields_a_different_secret() {
        let client = group().start().unwrap();
        let server = group().start_and_complete(client.pub_key()).unwrap();
        let mut share = server.pub_key.clone();
        share[0] ^= 1;
        let secret = client.complete(&share).unwrap();
        assert_ne!(
            secret.secret_bytes()[..32],
            server.secret.secret_bytes()[..32]
        );
        assert_eq!(
            secret.secret_bytes()[32..],
            server.secret.secret_bytes()[32..]
        );
    }

    #[test]
    fn each_start_makes_fresh_keys() {
        let a = group().start().unwrap();
        let b = group().start().unwrap();
        assert_ne!(
            a.pub_key()[..ENCAPSULATION_KEY_LEN],
            b.pub_key()[..ENCAPSULATION_KEY_LEN]
        );
        assert_ne!(
            a.pub_key()[ENCAPSULATION_KEY_LEN..],
            b.pub_key()[ENCAPSULATION_KEY_LEN..]
        );
    }
}
