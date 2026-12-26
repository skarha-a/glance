//! Vault aperto fino allo spegnimento, come i dischi cifrati: dopo la password la chiave privata resta
//! nel portachiavi utente del kernel (solo RAM: mai su disco né nello swap, sparisce al riavvio). La
//! password non si conserva. La leggono solo i processi di questo utente.

use glance_core::t;
use anyhow::{Context, Result};
use glance_core::{PublicKey, SecretKey};
use linux_keyutils::{KeyError, KeyPermissionsBuilder, KeyRing, KeyRingIdentifier, Permission};
use zeroize::Zeroizing;

fn name(pk: &PublicKey) -> String {
    format!("glance:{}", pk.to_hex())
}

fn ring() -> Result<KeyRing, KeyError> {
    KeyRing::from_special_id(KeyRingIdentifier::User, false)
}

pub fn remember(sk: &SecretKey) -> Result<()> {
    let key = ring()?.add_key(&name(&sk.public()), sk.as_bytes()).context(t!("portachiavi del kernel", "kernel keyring"))?;
    // Senza il permesso per l'utente la leggerebbe solo la sessione che l'ha scritta, non un altro terminale.
    let perm = KeyPermissionsBuilder::builder()
        .posessor(Permission::ALL)
        .user(Permission::VIEW | Permission::READ | Permission::SEARCH | Permission::WRITE | Permission::SETATTR)
        .build();
    if let Err(e) = key.set_perms(perm) {
        let _ = key.invalidate();
        return Err(e).context(t!("permessi della chiave", "key permissions"));
    }
    Ok(())
}

/// Copia in RAM fatta all'accensione dal servizio `glance-key` (vedi `avvio.rs`).
const BOOT: &str = "/run/glance/key";

/// La chiave del vault `pk`, se è già stato aperto da quando il PC è acceso o se si apre da solo.
pub fn recall(pk: &PublicKey) -> Option<SecretKey> {
    from_ring(pk).or_else(|| from_file(BOOT.as_ref(), pk))
}

fn from_file(path: &std::path::Path, pk: &PublicKey) -> Option<SecretKey> {
    let raw = Zeroizing::new(std::fs::read(path).ok()?);
    let sk = SecretKey::from_bytes(raw.as_slice().try_into().ok()?);
    (sk.public() == *pk).then_some(sk)
}

fn from_ring(pk: &PublicKey) -> Option<SecretKey> {
    let key = ring().ok()?.search(&name(pk)).ok()?;
    let mut b = Zeroizing::new([0u8; 32]);
    let n = key.read(&mut *b).ok()?;
    let sk = SecretKey::from_bytes(*b);
    (n == 32 && sk.public() == *pk).then_some(sk)
}

/// Fino al prossimo riavvio, se il vault si apre da solo all'accensione.
pub fn forget(pk: &PublicKey) -> Result<()> {
    if from_file(BOOT.as_ref(), pk).is_some() {
        std::fs::remove_file(BOOT).context(BOOT)?;
    }
    match ring()?.search(&name(pk)) {
        Ok(k) => k.invalidate().context(t!("portachiavi del kernel", "kernel keyring")),
        Err(KeyError::KeyDoesNotExist | KeyError::KeyExpired | KeyError::KeyRevoked) => Ok(()),
        Err(e) => Err(e).context(t!("portachiavi del kernel", "kernel keyring")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chiave_dell_avvio() {
        let d = tempfile::tempdir().unwrap();
        let (p, sk) = (d.path().join("key"), SecretKey::generate().unwrap());
        assert!(from_file(&p, &sk.public()).is_none());
        std::fs::write(&p, sk.as_bytes()).unwrap();
        assert!(from_file(&p, &sk.public()).is_some());
        assert!(from_file(&p, &SecretKey::generate().unwrap().public()).is_none(), "chiave di un altro vault");
        std::fs::write(&p, [1; 31]).unwrap();
        assert!(from_file(&p, &sk.public()).is_none());
    }

    #[test]
    fn ricorda_e_dimentica() {
        let sk = SecretKey::generate().unwrap();
        let pk = sk.public();
        assert!(recall(&pk).is_none());
        if remember(&sk).is_err() {
            eprintln!("portachiavi del kernel non disponibile qui: prova saltata");
            return;
        }
        assert!(recall(&pk).unwrap().as_bytes() == sk.as_bytes());
        forget(&pk).unwrap();
        assert!(recall(&pk).is_none());
        forget(&pk).unwrap();
    }
}
