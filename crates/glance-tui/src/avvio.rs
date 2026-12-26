//! `glance avvio`: vault aperto da solo a ogni accensione, come i dischi. La chiave privata va insieme
//! alle loro, in `/etc/cryptsetup-keys.d/` (solo root, sul disco di sistema cifrato); a ogni avvio il
//! servizio `glance-key` la copia in `/run/glance/key` (RAM), leggibile solo dall'utente.
//! Alla parte da root la chiave arriva da stdin: mai negli argomenti né in un file temporaneo.

use glance_core::t;
use crate::keys;
use anyhow::{Context, Result, bail};
use glance_core::Vault;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const INSTALL: &str = r#"
set -eu
umask 077
uid=$1
keys=/etc/cryptsetup-keys.d
[ -d "$keys" ] || install -d -m 0700 "$keys"
trap 'rm -f "$keys/glance.key.new"' EXIT
cat > "$keys/glance.key.new"
[ "$(stat -c %s "$keys/glance.key.new")" = 32 ] || { echo "chiave non valida" >&2; exit 1; }
mv -f "$keys/glance.key.new" "$keys/glance.key"
cat > /etc/systemd/system/glance-key.service <<UNIT
[Unit]
Description=Chiave del vault di Glance per l'utente $uid
ConditionPathExists=$keys/glance.key

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/bin/install -d -o $uid -m 0700 /run/glance
ExecStart=/usr/bin/install -o $uid -m 0400 $keys/glance.key /run/glance/key

[Install]
WantedBy=multi-user.target
UNIT
chmod 0644 /etc/systemd/system/glance-key.service
systemctl daemon-reload
systemctl enable glance-key.service
systemctl restart glance-key.service
"#;

const REMOVE: &str = r#"
set -eu
systemctl disable --now glance-key.service 2>/dev/null || true
rm -f /etc/cryptsetup-keys.d/glance.key /etc/systemd/system/glance-key.service /run/glance/key
systemctl daemon-reload
"#;

fn root(script: &str, uid: &str, input: &[u8]) -> Result<()> {
    // sudo chiede la sua password dal terminale, non da stdin.
    let mut p = Command::new("sudo").args(["sh", "-c", script, "glance-avvio", uid]).stdin(Stdio::piped()).spawn().context("sudo")?;
    let sent = p.stdin.take().context("stdin")?.write_all(input);
    if !p.wait()?.success() {
        bail!(t!("non riuscito", "failed"));
    }
    sent.context(t!("invio della chiave", "sending the key"))
}

pub fn run(base: &Path, remove: bool) -> Result<()> {
    if remove {
        root(REMOVE, "", &[])?;
        println!("{}", t!("Tolta: dal prossimo riavvio Glance richiede la password.", "Removed: from the next boot Glance asks for the password."));
        return Ok(());
    }
    let vault = Vault::new(base.join("glance"));
    let sk = match keys::recall(&vault.public_key()?) {
        Some(k) => k,
        None => vault.unlock(&rpassword::prompt_password(t!("Password del vault di Glance: ", "Glance vault password: "))?)?,
    };
    let uid = Command::new("id").arg("-u").output()?.stdout;
    let uid = String::from_utf8(uid)?.trim().to_string();
    if uid.is_empty() || uid == "0" {
        bail!(t!("eseguilo col tuo utente, senza sudo: lo chiede da solo", "run it as your own user, without sudo: it asks by itself"));
    }
    println!("{}", t!("Per scrivere in /etc/cryptsetup-keys.d serve la password di sudo.", "Writing to /etc/cryptsetup-keys.d needs the sudo password."));
    root(INSTALL, &uid, sk.as_bytes())?;
    println!("{}", t!("Fatto: da ora Glance si apre senza password, anche dopo un riavvio.", "Done: Glance now opens without a password, even after a reboot."));
    Ok(())
}
