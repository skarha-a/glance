//! Cartella sincronizzata con Syncthing.
//!
//! ```text
//! <root>/glance-vault.json                         chiave pubblica + chiave privata cifrata con la password
//! <root>/data/<dispositivo>/<sorgente>/<nome>.glc  un file sigillato (vedi crypto.rs)
//! ```
//!
//! Ogni dispositivo scrive solo nella propria cartella `data/<dispositivo>/`, quindi
//! Syncthing non può generare conflitti.

use crate::crypto::{KdfParams, PublicKey, SecretKey};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Cartella condivisa predefinita: `~/share`, con il vault in `~/share/glance`.
pub fn default_share() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("share")
}

pub const VAULT_FILE: &str = "glance-vault.json";
pub const DATA_DIR: &str = "data";
pub const EXT: &str = "glc";

#[derive(Serialize, Deserialize)]
struct VaultFile {
    format: u32,
    public_key: String,
    kdf: KdfParams,
    secret_key: SealedKey,
}

#[derive(Serialize, Deserialize)]
struct SealedKey {
    nonce: String,
    ct: String,
}

fn secret_aad(pk: &PublicKey) -> Vec<u8> {
    format!("glance-vault:{}", pk.to_hex()).into_bytes()
}

pub struct Vault {
    pub root: PathBuf,
}

impl Vault {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn vault_path(&self) -> PathBuf {
        self.root.join(VAULT_FILE)
    }

    pub fn exists(&self) -> bool {
        self.vault_path().exists()
    }

    /// Crea il vault con una nuova coppia di chiavi. Rifiuta se esiste già.
    pub fn create(&self, password: &str) -> Result<PublicKey> {
        self.create_with(password, KdfParams::new_default()?)
    }

    pub fn create_with(&self, password: &str, kdf: KdfParams) -> Result<PublicKey> {
        if self.exists() {
            bail!(crate::tf!("esiste già un vault in {}", "a vault already exists in {}", self.root.display()));
        }
        let sk = SecretKey::generate()?;
        let pk = sk.public();
        let (nonce, ct) = kdf.derive(password)?.seal(sk.as_bytes(), &secret_aad(&pk))?;
        let vf = VaultFile { format: 1, public_key: pk.to_hex(), kdf, secret_key: SealedKey { nonce, ct } };
        write_atomic(&self.vault_path(), serde_json::to_string_pretty(&vf)?.as_bytes())?;
        Ok(pk)
    }

    fn read(&self) -> Result<VaultFile> {
        let p = self.vault_path();
        let s = fs::read_to_string(&p).with_context(|| crate::tf!("lettura di {}", "reading {}", p.display()))?;
        let vf: VaultFile = serde_json::from_str(&s).context("file del vault non valido")?;
        if vf.format != 1 {
            bail!("versione del vault non supportata: {}", vf.format);
        }
        Ok(vf)
    }

    pub fn public_key(&self) -> Result<PublicKey> {
        PublicKey::from_hex(&self.read()?.public_key)
    }

    pub fn unlock(&self, password: &str) -> Result<SecretKey> {
        let vf = self.read()?;
        let pk = PublicKey::from_hex(&vf.public_key)?;
        let raw = vf.kdf.derive(password)?.open(&vf.secret_key.nonce, &vf.secret_key.ct, &secret_aad(&pk))?;
        let b: [u8; 32] = raw.try_into().map_err(|_| anyhow!("chiave privata di lunghezza errata"))?;
        let sk = SecretKey::from_bytes(b);
        if sk.public() != pk {
            bail!("la chiave privata non corrisponde alla chiave pubblica del vault");
        }
        Ok(sk)
    }

    /// Nuova password: riscrive solo il file del vault (stessa coppia di chiavi, quindi il
    /// tracker del PC e i file già scritti restano validi).
    pub fn change_password(&self, sk: &SecretKey, new_password: &str) -> Result<()> {
        self.change_password_with(sk, new_password, KdfParams::new_default()?)
    }

    pub fn change_password_with(&self, sk: &SecretKey, new_password: &str, kdf: KdfParams) -> Result<()> {
        let pk = self.public_key()?;
        if sk.public() != pk {
            bail!("la chiave non è di questo vault");
        }
        let (nonce, ct) = kdf.derive(new_password)?.seal(sk.as_bytes(), &secret_aad(&pk))?;
        let vf = VaultFile { format: 1, public_key: pk.to_hex(), kdf, secret_key: SealedKey { nonce, ct } };
        write_atomic(&self.vault_path(), serde_json::to_string_pretty(&vf)?.as_bytes())
    }

    /// Percorso relativo (con `/`) di un file di dati: è anche l'AAD della cifratura.
    pub fn rel_path(device: &str, source: &str, name: &str) -> Result<String> {
        for (what, v) in [("dispositivo", device), ("sorgente", source), ("nome", name)] {
            if !valid_name(v) {
                bail!("{what} non valido: {v:?}");
            }
        }
        Ok(format!("{DATA_DIR}/{device}/{source}/{name}.{EXT}"))
    }

    pub fn write_sealed(&self, pk: &PublicKey, rel: &str, plain: &[u8]) -> Result<()> {
        let sealed = pk.seal(plain, rel.as_bytes())?;
        write_atomic(&self.root.join(rel), &sealed)
    }

    pub fn read_sealed(&self, sk: &SecretKey, rel: &str) -> Result<Vec<u8>> {
        let data = fs::read(self.root.join(rel)).with_context(|| crate::tf!("lettura di {rel}", "reading {rel}"))?;
        sk.open(&data, rel.as_bytes()).with_context(|| rel.to_string())
    }

    /// Tutti i file di dati (percorsi relativi, ordinati).
    pub fn list(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let data = self.root.join(DATA_DIR);
        if !data.exists() {
            return Ok(out);
        }
        for dev in read_dirs(&data)? {
            for src in read_dirs(&data.join(&dev))? {
                for e in fs::read_dir(data.join(&dev).join(&src))? {
                    let name = e?.file_name().to_string_lossy().into_owned();
                    if let Some(stem) = name.strip_suffix(&format!(".{EXT}")) && valid_name(stem) {
                        out.push(format!("{DATA_DIR}/{dev}/{src}/{name}"));
                    }
                }
            }
        }
        out.sort();
        Ok(out)
    }
}

fn read_dirs(p: &Path) -> Result<Vec<String>> {
    let mut v = Vec::new();
    for e in fs::read_dir(p)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type()?.is_dir() && valid_name(&name) {
            v.push(name);
        }
    }
    Ok(v)
}

/// Solo `[a-z0-9_-]` (e `.` non iniziale nei nomi file non serve): niente percorsi strani.
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Scrive in un file temporaneo e poi lo rinomina. Il nome `.syncthing.*.tmp`
/// viene ignorato da Syncthing, che quindi non sincronizza mai file a metà.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| anyhow!("percorso senza cartella"))?;
    fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("x");
    // Un temporaneo diverso per ogni scrittura: due salvataggi contemporanei dello stesso file
    // (doppio tocco, app + widget) non si troncano a vicenda. Resta `.syncthing.*.tmp`.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!(".syncthing.{name}.{}-{seq}.tmp", std::process::id()));
    {
        let mut f = fs::File::create(&tmp).with_context(|| format!("scrittura di {}", tmp.display()))?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path).with_context(|| format!("rinomina in {}", path.display()))?;
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast_kdf() -> KdfParams {
        let mut k = KdfParams::new_default().unwrap();
        k.m_kib = 1024;
        k.t = 1;
        k
    }

    #[test]
    fn crea_sblocca_scrivi_leggi() {
        let d = tempfile::tempdir().unwrap();
        let v = Vault::new(d.path());
        let pk = v.create_with("pw", fast_kdf()).unwrap();
        assert!(v.create_with("pw", fast_kdf()).is_err(), "non sovrascrive");
        assert_eq!(v.public_key().unwrap(), pk);
        assert!(v.unlock("sbagliata").is_err());
        let sk = v.unlock("pw").unwrap();
        v.change_password_with(&sk, "nuova", fast_kdf()).unwrap();
        assert!(v.unlock("pw").is_err());
        let sk = v.unlock("nuova").unwrap();
        assert_eq!(sk.public(), pk, "stessa coppia di chiavi");

        let rel = Vault::rel_path("pc-ab12", "pc-activity", "2026-11-13_r1").unwrap();
        v.write_sealed(&pk, &rel, b"{\"x\":1}").unwrap();
        assert_eq!(v.read_sealed(&sk, &rel).unwrap(), b"{\"x\":1}");
        assert_eq!(v.list().unwrap(), vec![rel.clone()]);

        // Un file copiato sotto un altro nome non si apre.
        let other = Vault::rel_path("pc-ab12", "pc-activity", "2026-11-14_r1").unwrap();
        fs::copy(d.path().join(&rel), d.path().join(&other)).unwrap();
        assert!(v.read_sealed(&sk, &other).is_err());
    }

    #[test]
    fn nomi_non_validi() {
        assert!(Vault::rel_path("../x", "a", "b").is_err());
        assert!(Vault::rel_path("a", "B", "b").is_err());
        assert!(Vault::rel_path("a", "b", "").is_err());
        assert!(Vault::rel_path("a", "b", "c.d").is_err());
    }

    #[test]
    fn temporanei_ignorati() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("data/dev/src");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".syncthing.x.glc.tmp"), b"").unwrap();
        fs::write(dir.join("x.sync-conflict-20261113-1.glc"), b"").unwrap();
        assert!(Vault::new(d.path()).list().unwrap().is_empty());
    }
}
