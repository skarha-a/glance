//! Cifratura.
//!
//! - **Dati**: cifratura a chiave pubblica (X25519 + HKDF-SHA256 + XChaCha20-Poly1305).
//!   Chi scrive (tracker del PC, raccolta in background sul telefono) conosce solo la
//!   chiave pubblica: non serve nessuna password per scrivere, e chi ha accesso al
//!   dispositivo che scrive non può leggere i dati già salvati.
//! - **Chiave privata**: nel file del vault, cifrata con una chiave derivata dalla
//!   password (Argon2id).
//!
//! Formato di un file sigillato:
//! `GLC1` | chiave pubblica effimera (32) | nonce (24) | XChaCha20-Poly1305(dati).
//! AAD = percorso relativo del file: un file non si può spacciare per un altro.

use anyhow::{Context, Result, anyhow, bail};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use x25519_dalek::{PublicKey as XPublic, StaticSecret};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const MAGIC: &[u8; 4] = b"GLC1";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const HEADER_LEN: usize = 4 + 32 + NONCE_LEN;
const HKDF_INFO: &[u8] = b"glance seal v1";

pub fn fill_random(buf: &mut [u8]) -> Result<()> {
    getrandom::fill(buf).map_err(|e| anyhow!("generatore casuale: {e}"))
}

/// Chiave pubblica del vault: basta per scrivere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicKey(pub [u8; 32]);

impl PublicKey {
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn from_hex(s: &str) -> Result<Self> {
        let v = hex::decode(s.trim()).context("chiave pubblica non valida")?;
        let a: [u8; 32] = v.try_into().map_err(|_| anyhow!("chiave pubblica di lunghezza errata"))?;
        Ok(Self(a))
    }

    /// Breve impronta leggibile, per confrontare a occhio PC e telefono.
    pub fn fingerprint(&self) -> String {
        use sha2::Digest;
        let h = Sha256::digest(self.0);
        hex::encode(&h[..6])
    }

    /// Cifra `plain` per il proprietario della chiave privata.
    pub fn seal(&self, plain: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        let mut eph_bytes = [0u8; 32];
        fill_random(&mut eph_bytes)?;
        let eph = StaticSecret::from(eph_bytes);
        eph_bytes.zeroize();
        let eph_pub = XPublic::from(&eph);
        let shared = eph.diffie_hellman(&XPublic::from(self.0));
        if !shared.was_contributory() {
            bail!("chiave pubblica non valida");
        }
        let key = derive_key(shared.as_bytes(), eph_pub.as_bytes(), &self.0)?;
        let mut nonce = [0u8; NONCE_LEN];
        fill_random(&mut nonce)?;
        let ct = XChaCha20Poly1305::new((&key).into())
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad })
            .map_err(|_| anyhow!("cifratura fallita"))?;
        let mut out = Vec::with_capacity(HEADER_LEN + ct.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(eph_pub.as_bytes());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }
}

/// Chiave privata del vault: serve solo per leggere.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretKey([u8; 32]);

impl SecretKey {
    pub fn generate() -> Result<Self> {
        let mut b = [0u8; 32];
        fill_random(&mut b)?;
        // Il "clamping" lo applica StaticSecret: salviamo i byte così come sono.
        Ok(Self(b))
    }

    pub fn from_bytes(b: [u8; 32]) -> Self {
        Self(b)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn public(&self) -> PublicKey {
        PublicKey(*XPublic::from(&StaticSecret::from(self.0)).as_bytes())
    }

    pub fn open(&self, sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        if sealed.len() < HEADER_LEN + 16 || &sealed[..4] != MAGIC {
            bail!("file non riconosciuto");
        }
        let eph_pub: [u8; 32] = sealed[4..36].try_into().unwrap();
        let nonce = &sealed[36..HEADER_LEN];
        let me = self.public();
        let shared = StaticSecret::from(self.0).diffie_hellman(&XPublic::from(eph_pub));
        if !shared.was_contributory() {
            bail!("file non valido");
        }
        let key = derive_key(shared.as_bytes(), &eph_pub, &me.0)?;
        XChaCha20Poly1305::new((&key).into())
            .decrypt(XNonce::from_slice(nonce), Payload { msg: &sealed[HEADER_LEN..], aad })
            .map_err(|_| anyhow!(crate::t!("decifratura fallita (chiave sbagliata o file alterato)", "decryption failed (wrong key or altered file)")))
    }
}

fn derive_key(shared: &[u8], eph_pub: &[u8], recipient: &[u8]) -> Result<[u8; KEY_LEN]> {
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(eph_pub);
    salt[32..].copy_from_slice(recipient);
    let mut key = [0u8; KEY_LEN];
    Hkdf::<Sha256>::new(Some(&salt), shared)
        .expand(HKDF_INFO, &mut key)
        .map_err(|_| anyhow!("HKDF"))?;
    Ok(key)
}

/// Chiave simmetrica derivata dalla password.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct PasswordKey([u8; KEY_LEN]);

impl PasswordKey {
    pub fn seal(&self, plain: &[u8], aad: &[u8]) -> Result<(String, String)> {
        let mut nonce = [0u8; NONCE_LEN];
        fill_random(&mut nonce)?;
        let ct = XChaCha20Poly1305::new((&self.0).into())
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad })
            .map_err(|_| anyhow!("cifratura fallita"))?;
        Ok((hex::encode(nonce), hex::encode(ct)))
    }

    pub fn open(&self, nonce_hex: &str, ct_hex: &str, aad: &[u8]) -> Result<Vec<u8>> {
        let nonce = hex::decode(nonce_hex).context("nonce non valido")?;
        if nonce.len() != NONCE_LEN {
            bail!("nonce di lunghezza errata");
        }
        let ct = hex::decode(ct_hex).context("dati non validi")?;
        XChaCha20Poly1305::new((&self.0).into())
            .decrypt(XNonce::from_slice(&nonce), Payload { msg: &ct, aad })
            .map_err(|_| anyhow!(crate::t!("password errata", "wrong password")))
    }
}

/// Parametri Argon2id salvati nel file del vault.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct KdfParams {
    pub alg: String,
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
    pub salt: String,
}

impl KdfParams {
    /// 64 MiB, 3 passaggi: circa mezzo secondo su PC e telefono recenti.
    pub fn new_default() -> Result<Self> {
        let mut salt = [0u8; 16];
        fill_random(&mut salt)?;
        Ok(Self { alg: "argon2id".into(), m_kib: 64 * 1024, t: 3, p: 4, salt: hex::encode(salt) })
    }

    pub fn derive(&self, password: &str) -> Result<PasswordKey> {
        if self.alg != "argon2id" {
            bail!("algoritmo di derivazione sconosciuto: {}", self.alg);
        }
        let salt = hex::decode(&self.salt).context("sale non valido")?;
        let params = argon2::Params::new(self.m_kib, self.t, self.p, Some(KEY_LEN))
            .map_err(|e| anyhow!("parametri Argon2: {e}"))?;
        let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut out = [0u8; KEY_LEN];
        argon
            .hash_password_into(password.as_bytes(), &salt, &mut out)
            .map_err(|e| anyhow!("Argon2: {e}"))?;
        let key = PasswordKey(out);
        out.zeroize();
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_e_aad() {
        let sk = SecretKey::generate().unwrap();
        let pk = sk.public();
        let s = pk.seal(b"ciao", b"a/b.glc").unwrap();
        assert_eq!(sk.open(&s, b"a/b.glc").unwrap(), b"ciao");
        assert!(sk.open(&s, b"a/c.glc").is_err(), "AAD diversa");
        assert!(SecretKey::generate().unwrap().open(&s, b"a/b.glc").is_err(), "chiave diversa");
    }

    #[test]
    fn file_alterato_rifiutato() {
        let sk = SecretKey::generate().unwrap();
        let mut s = sk.public().seal(b"dati", b"x").unwrap();
        let n = s.len();
        s[n - 1] ^= 1;
        assert!(sk.open(&s, b"x").is_err());
        assert!(sk.open(b"GLC1corto", b"x").is_err());
    }

    #[test]
    fn due_sigilli_diversi() {
        let pk = SecretKey::generate().unwrap().public();
        assert_ne!(pk.seal(b"x", b"").unwrap(), pk.seal(b"x", b"").unwrap());
    }

    #[test]
    fn chiave_pubblica_nulla_rifiutata() {
        assert!(PublicKey([0; 32]).seal(b"x", b"").is_err());
    }

    #[test]
    fn hex_andata_ritorno() {
        let pk = SecretKey::generate().unwrap().public();
        assert_eq!(PublicKey::from_hex(&pk.to_hex()).unwrap(), pk);
        assert!(PublicKey::from_hex("abcd").is_err());
    }

    #[test]
    fn password() {
        let mut p = KdfParams::new_default().unwrap();
        p.m_kib = 1024;
        p.t = 1;
        let (n, c) = p.derive("pw").unwrap().seal(b"segreto", b"v").unwrap();
        assert_eq!(p.derive("pw").unwrap().open(&n, &c, b"v").unwrap(), b"segreto");
        assert!(p.derive("pW").unwrap().open(&n, &c, b"v").is_err());
    }
}
