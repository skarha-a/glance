//! Ponte tra l'app Android (Kotlin, `it.glance.app.Nucleo`) e i crate di Glance.
//! Tutto passa come stringhe; le funzioni che possono fallire restituiscono "" se va
//! bene, altrimenti il messaggio d'errore. La logica sta nelle `pub fn` (provate sul PC),
//! le funzioni JNI in fondo le avvolgono soltanto.

pub mod esercizi;

use anyhow::{Result, anyhow};
use glance_core::{SecretKey, Vault};
use std::path::Path;
use std::sync::Mutex;

/// Chiave privata del vault aperto (una sola per processo).
static CHIAVE: Mutex<Option<SecretKey>> = Mutex::new(None);

/// Lucchetto della chiave; se un thread è andato in panico tenendolo, il valore resta comunque valido.
fn chiave_aperta() -> std::sync::MutexGuard<'static, Option<SecretKey>> {
    CHIAVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn esito(r: Result<()>) -> String {
    match r {
        Ok(()) => String::new(),
        Err(e) => format!("{e:#}"),
    }
}

fn imposta(sk: SecretKey) {
    *chiave_aperta() = Some(sk);
}

pub fn ha_vault(root: &str) -> bool {
    Vault::new(root).exists()
}

/// Impronta della chiave pubblica: identifica il vault (per la chiave salvata nel Keystore).
pub fn id_vault(root: &str) -> String {
    Vault::new(root).public_key().map(|k| k.fingerprint()).unwrap_or_default()
}

pub fn apri(root: &str, password: &str) -> String {
    esito(Vault::new(root).unlock(password).map(imposta))
}

/// Apre con la chiave privata in esadecimale (salvata cifrata nel Keystore del telefono).
pub fn apri_con_chiave(root: &str, hex_key: &str) -> String {
    esito((|| {
        let v = hex::decode(hex_key.trim()).map_err(|_| anyhow!("chiave non valida"))?;
        let b: [u8; 32] = v.try_into().map_err(|_| anyhow!("chiave di lunghezza errata"))?;
        let sk = SecretKey::from_bytes(b);
        if sk.public() != Vault::new(root).public_key()? {
            return Err(anyhow!("la chiave salvata non è di questo vault"));
        }
        imposta(sk);
        Ok(())
    })())
}

pub fn chiave() -> String {
    chiave_aperta().as_ref().map(|k| hex::encode(k.as_bytes())).unwrap_or_default()
}

pub fn aperto() -> bool {
    chiave_aperta().is_some()
}

pub fn blocca() {
    *chiave_aperta() = None;
}

/// Tutte le metriche in JSON (`glance_data::Dataset`). `base` = cartella condivisa di
/// Syncthing; `oggi` = data locale del telefono (AAAA-MM-GG).
pub fn metriche(base: &str, oggi: &str) -> String {
    let today = oggi.parse().unwrap_or_else(|_| glance_data::today());
    // Copia della chiave: il lucchetto non resta preso durante la lettura (bloccherebbe le altre chiamate).
    let sk = chiave_aperta().clone();
    let mut ds = glance_data::load_all(Path::new(base), sk.as_ref(), today);
    trim_for_app(&mut ds, today);
    serde_json::to_string(&ds).unwrap_or_else(|e| format!("{{\"metrics\":[],\"errors\":[\"{e}\"]}}"))
}

/// L'app mostra al massimo un anno (più le settimane intere ai bordi): i giorni più vecchi
/// restano fuori dal JSON, che così si legge (e si mette in cache) molto più in fretta. Le metriche personali restano intere (si correggono a mano).
pub const APP_DAYS: u64 = 400;

fn trim_for_app(ds: &mut glance_data::Dataset, today: glance_data::Date) {
    let from = today - chrono::Days::new(APP_DAYS);
    for m in ds.metrics.iter_mut().filter(|m| !m.id.starts_with("custom.")) {
        m.days = m.days.split_off(&from);
    }
}

/// Chiave pubblica per scrivere: quella del vault aperto, altrimenti quella del file del vault.
fn chiave_pubblica(root: &str) -> Result<glance_core::PublicKey> {
    if let Some(sk) = chiave_aperta().as_ref() {
        return Ok(sk.public());
    }
    Vault::new(root).public_key()
}

/// Salva un evento (JSON di `glance_data::events::Event`) per il dispositivo `device`.
pub fn salva_evento(root: &str, device: &str, json: &str) -> String {
    esito((|| {
        let ev: glance_data::events::Event = serde_json::from_str(json)?;
        let v = Vault::new(root);
        glance_data::events::save(&v, &chiave_pubblica(root)?, device, &ev)?;
        Ok(())
    })())
}

/// Sblocchi di un giorno (JSON di `glance_data::unlocks::Day`): riscrive il file di quel giorno.
pub fn salva_sblocchi(root: &str, device: &str, json: &str) -> String {
    esito((|| {
        let d: glance_data::unlocks::Day = serde_json::from_str(json)?;
        glance_data::unlocks::save(&Vault::new(root), &chiave_pubblica(root)?, device, &d)
    })())
}

/// Grafici condivisi con il PC: JSON di `glance_data::charts::Doc`, "" se non ce ne sono (o vault bloccato).
pub fn grafici(root: &str) -> String {
    let Some(sk) = chiave_aperta().clone() else { return String::new() };
    glance_data::charts::load(&Vault::new(root), &sk).ok().flatten().and_then(|d| serde_json::to_string(&d).ok()).unwrap_or_default()
}

pub fn salva_grafici(root: &str, device: &str, json: &str) -> String {
    esito((|| glance_data::charts::save(&Vault::new(root), &chiave_pubblica(root)?, device, &serde_json::from_str(json)?))())
}

/// Main Quest: JSON di `glance_data::quest::Quest` (vuota se non c'è ancora), `{"error":…}` se non si legge, "" a vault bloccato.
pub fn quest(root: &str) -> String {
    let Some(sk) = chiave_aperta().clone() else { return String::new() };
    match glance_data::quest::load(&Vault::new(root), &sk) {
        Ok(q) => serde_json::to_string(&q.unwrap_or_else(glance_data::quest::Quest::new)).unwrap_or_default(),
        Err(e) => serde_json::json!({ "error": format!("{e:#}") }).to_string(),
    }
}

pub fn salva_quest(root: &str, device: &str, json: &str) -> String {
    esito((|| glance_data::quest::save(&Vault::new(root), &chiave_pubblica(root)?, device, &serde_json::from_str(json)?))())
}

/// Eventi in JSON (dal più recente). Vault bloccato → "[]".
pub fn eventi(root: &str) -> String {
    let g = chiave_aperta();
    let Some(sk) = g.as_ref() else { return "[]".into() };
    match glance_data::events::load(&Vault::new(root), sk) {
        Ok(v) => serde_json::to_string(&v).unwrap_or_else(|_| "[]".into()),
        Err(_) => "[]".into(),
    }
}

pub fn elimina_evento(root: &str, rel: &str) -> String {
    esito(glance_data::events::delete(&Vault::new(root), rel))
}

/// Crea o modifica una metrica personalizzata (JSON di `glance_data::custom::Def`).
pub fn salva_metrica(root: &str, device: &str, json: &str) -> String {
    esito((|| {
        let d: glance_data::custom::Def = serde_json::from_str(json)?;
        glance_data::custom::save_def(&Vault::new(root), &chiave_pubblica(root)?, device, &d)
    })())
}

pub fn elimina_metrica(root: &str, id: &str) -> String {
    esito(glance_data::custom::delete_def(&Vault::new(root), id))
}

/// Valore di una metrica personalizzata: `def` = JSON della definizione (per i controlli),
/// `json` = `{"metric","date","value","updated"}`.
pub fn salva_valore(root: &str, device: &str, def: &str, json: &str) -> String {
    esito((|| {
        let d: glance_data::custom::Def = serde_json::from_str(def)?;
        let v: glance_data::custom::Value = serde_json::from_str(json)?;
        glance_data::custom::save_value(&Vault::new(root), &chiave_pubblica(root)?, device, &d, &v)
    })())
}

/// Solo le metriche personalizzate (veloce: niente MacroFalco né Anki), per il widget.
/// JSON `{"custom":[definizioni],"metrics":[metriche]}`; vault bloccato → vuoto.
pub fn personali(root: &str) -> String {
    let g = chiave_aperta();
    let Some(sk) = g.as_ref() else { return r#"{"custom":[],"metrics":[]}"#.into() };
    match glance_data::custom::load(&Vault::new(root), sk) {
        Ok((defs, ms)) => serde_json::json!({ "custom": defs, "metrics": ms }).to_string(),
        Err(e) => serde_json::json!({ "custom": [], "metrics": [], "errors": [format!("{e:#}")] }).to_string(),
    }
}

pub fn elimina_valore(root: &str, metric: &str, date: &str) -> String {
    esito((|| {
        let d = date.parse().map_err(|_| anyhow!("data non valida"))?;
        glance_data::custom::delete_value(&Vault::new(root), metric, d)
    })())
}

/// Salva una sessione del PVT-B (JSON di `glance_data::pvt::Session`, `summary` facoltativo:
/// si ricalcola dalle prove). Scrive con la chiave pubblica: basta che il vault esista.
pub fn salva_pvt(root: &str, device: &str, json: &str) -> String {
    esito((|| {
        let s: glance_data::pvt::Session = serde_json::from_str(json)?;
        glance_data::pvt::save(&Vault::new(root), &chiave_pubblica(root)?, device, &s)?;
        Ok(())
    })())
}

/// Esiti di una sessione (JSON della sessione o solo `{"trials":[…]}`) per mostrarli subito:
/// JSON di `glance_data::pvt::Summary`, "" se non c'è nessuno stimolo valido o il JSON è sbagliato.
pub fn esiti_pvt(json: &str) -> String {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|mut v| serde_json::from_value::<Vec<glance_data::pvt::Trial>>(v.get_mut("trials")?.take()).ok())
        .and_then(|t| glance_data::pvt::summarize(&t))
        .and_then(|s| serde_json::to_string(&s).ok())
        .unwrap_or_default()
}

/// Sessioni del PVT (dalla più vecchia) senza le prove: `[{rel,device,id,start,utc_offset_min,
/// duration_s,kss,fog,context,summary}]`. Vault bloccato → "[]".
pub fn sessioni_pvt(root: &str) -> String {
    let sk = chiave_aperta().clone();
    let Some(sk) = sk else { return "[]".into() };
    match glance_data::pvt::load(&Vault::new(root), &sk) {
        Ok(v) => {
            let list: Vec<serde_json::Value> = v
                .iter()
                .filter_map(|s| serde_json::to_value(s).ok())
                .map(|mut j| {
                    if let Some(o) = j.as_object_mut() {
                        o.remove("trials");
                    }
                    j
                })
                .collect();
            serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
        }
        Err(_) => "[]".into(),
    }
}

/// Elimina una sessione del PVT (solo percorsi `data/<disp>/pvt/<id>.glc`).
pub fn elimina_pvt(root: &str, rel: &str) -> String {
    esito(glance_data::pvt::delete(&Vault::new(root), rel))
}

/// SART, 2-back, "Ho sonno" (`kind` = sart | nback | sonno): salva il JSON della sessione o dell'evento.
pub fn salva_test(root: &str, device: &str, kind: &str, json: &str) -> String {
    use glance_data::cognitivi::{self as c, NbackSession, SartSession, SonnoEvent};
    esito((|| {
        let (v, pk) = (Vault::new(root), chiave_pubblica(root)?);
        match kind {
            c::SART => c::save(&v, &pk, device, &serde_json::from_str::<SartSession>(json)?),
            c::NBACK => c::save(&v, &pk, device, &serde_json::from_str::<NbackSession>(json)?),
            c::SONNO => c::save(&v, &pk, device, &serde_json::from_str::<SonnoEvent>(json)?),
            _ => Err(anyhow!("test sconosciuto: {kind}")),
        }?;
        Ok(())
    })())
}

/// Esiti di una sessione SART o 2-back appena fatta (JSON del summary), "" se non calcolabili.
pub fn esiti_test(kind: &str, json: &str) -> String {
    use glance_data::cognitivi::{self as c, NbackSession, SartSession};
    let r = match kind {
        c::SART => serde_json::from_str::<SartSession>(json).ok().and_then(|s| c::sart_summary(&s.trials, &s.probes)).and_then(|x| serde_json::to_string(&x).ok()),
        c::NBACK => serde_json::from_str::<NbackSession>(json).ok().and_then(|s| c::nback_summary(&s.trials)).and_then(|x| serde_json::to_string(&x).ok()),
        _ => None,
    };
    r.unwrap_or_default()
}

/// Sessioni (o eventi) di un test, dalla più vecchia, senza prove né domande; vault bloccato → "[]".
pub fn sessioni_test(root: &str, kind: &str) -> String {
    use glance_data::cognitivi::{self as c, NbackSession, SartSession, SonnoEvent};
    let sk = chiave_aperta().clone();
    let Some(sk) = sk else { return "[]".into() };
    let v = Vault::new(root);
    fn json<T: serde::Serialize>(r: anyhow::Result<Vec<T>>) -> Vec<serde_json::Value> {
        r.map(|l| l.iter().filter_map(|s| serde_json::to_value(s).ok()).collect()).unwrap_or_default()
    }
    let mut list = match kind {
        c::SART => json(c::load::<SartSession>(&v, &sk)),
        c::NBACK => json(c::load::<NbackSession>(&v, &sk)),
        c::SONNO => json(c::load::<SonnoEvent>(&v, &sk)),
        _ => vec![],
    };
    for j in &mut list {
        if let Some(o) = j.as_object_mut() {
            o.remove("trials");
            o.remove("probes");
        }
    }
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

/// Elimina una sessione SART / 2-back / "Ho sonno" (solo i loro percorsi).
pub fn elimina_test(root: &str, rel: &str) -> String {
    esito(glance_data::cognitivi::delete(&Vault::new(root), rel))
}

/// Nuova password del vault (serve il vault aperto).
pub fn cambia_password(root: &str, nuova: &str) -> String {
    esito((|| {
        if nuova.chars().count() < 8 {
            return Err(anyhow!("password troppo corta (minimo 8 caratteri)"));
        }
        let g = chiave_aperta();
        let sk = g.as_ref().ok_or_else(|| anyhow!("vault bloccato"))?;
        Vault::new(root).change_password(sk, nuova)
    })())
}

/// Categoria di un'app del PC: good | neutral | bad.
pub fn categoria_pc(root: &str, device: &str, app: &str, cat: &str) -> String {
    esito((|| {
        let g = chiave_aperta();
        let sk = g.as_ref().ok_or_else(|| anyhow!("vault bloccato"))?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as i64;
        glance_data::pc::set_category(&Vault::new(root), sk, &sk.public(), device, app, cat, now)
    })())
}

// ---- JNI: it.glance.app.Nucleo ----

mod jni_api {
    use jni::JNIEnv;
    use jni::objects::{JClass, JFloatArray, JString};
    use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jstring};

    fn s(env: &mut JNIEnv, j: &JString) -> String {
        env.get_string(j).map(|s| s.into()).unwrap_or_default()
    }

    fn out(env: &mut JNIEnv, s: String) -> jstring {
        env.new_string(s).map(|j| j.into_raw()).unwrap_or(std::ptr::null_mut())
    }

    fn b(v: bool) -> jboolean {
        if v { JNI_TRUE } else { JNI_FALSE }
    }

    macro_rules! stringa {
        ($nome:ident, $f:path $(, $a:ident)*) => {
            #[unsafe(no_mangle)]
            pub extern "system" fn $nome<'a>(mut env: JNIEnv<'a>, _c: JClass<'a> $(, $a: JString<'a>)*) -> jstring {
                $(let $a = s(&mut env, &$a);)*
                let r = $f($(&$a),*);
                out(&mut env, r)
            }
        };
    }

    stringa!(Java_it_glance_app_Nucleo_idVault, super::id_vault, root);
    stringa!(Java_it_glance_app_Nucleo_apri, super::apri, root, password);
    stringa!(Java_it_glance_app_Nucleo_apriConChiave, super::apri_con_chiave, root, chiave);
    stringa!(Java_it_glance_app_Nucleo_chiave, super::chiave);
    stringa!(Java_it_glance_app_Nucleo_metriche, super::metriche, base, oggi);
    stringa!(Java_it_glance_app_Nucleo_salvaEvento, super::salva_evento, root, device, json);
    stringa!(Java_it_glance_app_Nucleo_salvaSblocchi, super::salva_sblocchi, root, device, json);
    stringa!(Java_it_glance_app_Nucleo_eventi, super::eventi, root);
    stringa!(Java_it_glance_app_Nucleo_personali, super::personali, root);
    stringa!(Java_it_glance_app_Nucleo_eliminaValore, super::elimina_valore, root, metric, date);
    stringa!(Java_it_glance_app_Nucleo_cambiaPassword, super::cambia_password, root, nuova);
    stringa!(Java_it_glance_app_Nucleo_categoriaPc, super::categoria_pc, root, device, app, cat);
    stringa!(Java_it_glance_app_Nucleo_salvaMetrica, super::salva_metrica, root, device, json);
    stringa!(Java_it_glance_app_Nucleo_eliminaMetrica, super::elimina_metrica, root, id);
    stringa!(Java_it_glance_app_Nucleo_salvaValore, super::salva_valore, root, device, def, json);
    stringa!(Java_it_glance_app_Nucleo_eliminaEvento, super::elimina_evento, root, rel);
    stringa!(Java_it_glance_app_Nucleo_salvaPvt, super::salva_pvt, root, device, json);
    stringa!(Java_it_glance_app_Nucleo_esitiPvt, super::esiti_pvt, json);
    stringa!(Java_it_glance_app_Nucleo_sessioniPvt, super::sessioni_pvt, root);
    stringa!(Java_it_glance_app_Nucleo_eliminaPvt, super::elimina_pvt, root, rel);
    stringa!(Java_it_glance_app_Nucleo_salvaTest, super::salva_test, root, device, kind, json);
    stringa!(Java_it_glance_app_Nucleo_esitiTest, super::esiti_test, kind, json);
    stringa!(Java_it_glance_app_Nucleo_sessioniTest, super::sessioni_test, root, kind);
    stringa!(Java_it_glance_app_Nucleo_eliminaTest, super::elimina_test, root, rel);

    stringa!(Java_it_glance_app_Nucleo_grafici, super::grafici, root);
    stringa!(Java_it_glance_app_Nucleo_salvaGrafici, super::salva_grafici, root, device, json);
    stringa!(Java_it_glance_app_Nucleo_quest, super::quest, root);
    stringa!(Java_it_glance_app_Nucleo_salvaQuest, super::salva_quest, root, device, json);
    stringa!(Java_it_glance_app_Nucleo_attSuoni, crate::esercizi::suoni, root);
    stringa!(Java_it_glance_app_Nucleo_attImpostazioni, crate::esercizi::impostazioni, json);
    stringa!(Java_it_glance_app_Nucleo_attAvvia, crate::esercizi::avvia, root, device, json, solo, lingua);
    stringa!(Java_it_glance_app_Nucleo_calmaImpostazioni, crate::esercizi::calma_impostazioni, quale, json);
    stringa!(Java_it_glance_app_Nucleo_calmaAvvia, crate::esercizi::calma_avvia, root, device, json, lingua);
    stringa!(Java_it_glance_app_Nucleo_attRespiri, crate::esercizi::respiri);

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_attSecondi<'a>(_env: JNIEnv<'a>, _c: JClass<'a>) -> f64 {
        crate::esercizi::secondi()
    }
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_cuoreBattito<'a>(_env: JNIEnv<'a>, _c: JClass<'a>, at: f64, rr: f64, exact: jboolean) {
        crate::esercizi::battito(at, rr, exact != JNI_FALSE)
    }
    stringa!(Java_it_glance_app_Nucleo_cuoreEsito, crate::esercizi::cuore_esito);
    stringa!(Java_it_glance_app_Nucleo_cuoreIndirizzo, crate::esercizi::cuore_indirizzo, base);
    stringa!(Java_it_glance_app_Nucleo_attStato, crate::esercizi::stato);
    stringa!(Java_it_glance_app_Nucleo_attFerma, crate::esercizi::ferma);

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_attPausa<'a>(_env: JNIEnv<'a>, _c: JClass<'a>, on: jboolean) {
        crate::esercizi::pausa(on != JNI_FALSE)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_attVolume<'a>(_env: JNIEnv<'a>, _c: JClass<'a>, v: jint) {
        crate::esercizi::volume(v.max(0) as u32)
    }

    /// Campioni scritti in `out`; 0 = finito.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_attLeggi<'a>(env: JNIEnv<'a>, _c: JClass<'a>, out: JFloatArray<'a>) -> jint {
        let mut buf = vec![0.0; env.get_array_length(&out).unwrap_or(0).max(0) as usize];
        let n = crate::esercizi::leggi(&mut buf);
        if env.set_float_array_region(&out, 0, &buf[..n]).is_err() { 0 } else { n as jint }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_haVault<'a>(mut env: JNIEnv<'a>, _c: JClass<'a>, root: JString<'a>) -> jboolean {
        let root = s(&mut env, &root);
        b(super::ha_vault(&root))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_aperto<'a>(_env: JNIEnv<'a>, _c: JClass<'a>) -> jboolean {
        b(super::aperto())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_it_glance_app_Nucleo_blocca<'a>(_env: JNIEnv<'a>, _c: JClass<'a>) {
        super::blocca()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apri_chiave_metriche() {
        let d = tempfile_dir();
        let root = d.join("glance");
        std::fs::create_dir_all(&root).unwrap();
        let root_s = root.to_str().unwrap();
        Vault::new(&root).create("password1").unwrap();
        assert!(ha_vault(root_s));
        assert!(!id_vault(root_s).is_empty());
        assert!(!apri(root_s, "sbagliata").is_empty());
        assert_eq!(apri(root_s, "password1"), "");
        let k = chiave();
        assert_eq!(k.len(), 64);
        blocca();
        assert!(!aperto());
        assert_eq!(apri_con_chiave(root_s, &k), "");
        assert!(aperto());
        assert!(!apri_con_chiave(root_s, &"00".repeat(32)).is_empty());
        let j: serde_json::Value = serde_json::from_str(&metriche(d.to_str().unwrap(), "2026-11-13")).unwrap();
        assert!(j["metrics"].as_array().unwrap().iter().all(|m| m["days"].as_object().unwrap().is_empty()));
        let ev = r#"{"id":"e1","date":"2026-11-13","text":"prova","emotion":"happy/proud","created":1}"#;
        assert_eq!(salva_evento(root_s, "tel-x", ev), "");
        let list: serde_json::Value = serde_json::from_str(&eventi(root_s)).unwrap();
        assert_eq!(list[0]["text"], "prova");
        assert_eq!(list[0]["rel"], "data/tel-x/events/e1.glc");
        assert_eq!(elimina_evento(root_s, "data/tel-x/events/e1.glc"), "");
        assert_eq!(eventi(root_s), "[]");
        let def = r#"{"id":"c1","name":"Corsa","kind":"percent","better":"higher","created":1}"#;
        assert_eq!(salva_metrica(root_s, "tel-x", def), "");
        assert_eq!(salva_valore(root_s, "tel-x", def, r#"{"metric":"c1","date":"2026-11-13","value":40,"updated":1}"#), "");
        assert!(!salva_valore(root_s, "tel-x", def, r#"{"metric":"c1","date":"2026-11-13","value":140,"updated":2}"#).is_empty());
        std::fs::rename(&root, d.join("glance")).ok();
        let j: serde_json::Value = serde_json::from_str(&metriche(d.to_str().unwrap(), "2026-11-13")).unwrap();
        assert_eq!(j["custom"][0]["name"], "Corsa");
        assert_eq!(j["metrics"][0]["days"]["2026-11-13"], 40.0);
        assert_eq!(j["metrics"][0]["unit"], "%");
        let p: serde_json::Value = serde_json::from_str(&personali(d.join("glance").to_str().unwrap())).unwrap();
        assert_eq!(p["custom"][0]["id"], "c1");
        assert_eq!(p["metrics"][0]["days"]["2026-11-13"], 40.0);
        // PVT: esiti subito, salvataggio, rilettura senza le prove; poi si scrive anche a vault bloccato.
        let pvt = r#"{"format":1,"id":"p1","start":1795509000,"utc_offset_min":60,"duration_s":180,"kss":5,"fog":3,
            "context":["after_lunch"],"trials":[{"n":1,"kind":"valid","rt_ms":300.5,"isi_ms":1200,"t_ms":2200},
            {"n":2,"kind":"false","rt_ms":null,"isi_ms":2500,"t_ms":4000},{"n":3,"kind":"valid","rt_ms":400,"isi_ms":300,"t_ms":7000}]}"#;
        let es: serde_json::Value = serde_json::from_str(&esiti_pvt(pvt)).unwrap();
        assert_eq!(es["rt_median_ms"], 350.2); // come Python: 350.25 in binario è appena sotto
        assert_eq!(es["false_starts"], 1);
        assert_eq!(esiti_pvt(r#"{"trials":[]}"#), "");
        assert_eq!(salva_pvt(root_s, "tel-x", pvt), "");
        assert!(!salva_pvt(root_s, "tel-x", &pvt.replace(r#""kss":5"#, r#""kss":12"#)).is_empty());
        let ss: serde_json::Value = serde_json::from_str(&sessioni_pvt(root_s)).unwrap();
        assert_eq!(ss[0]["id"], "p1");
        assert_eq!(ss[0]["rel"], "data/tel-x/pvt/p1.glc");
        assert_eq!(ss[0]["summary"]["n_stimuli"], 2);
        assert!(ss[0].get("trials").is_none());
        // SART, 2-back, "Ho sonno": stesso giro con le funzioni generiche.
        let sart = r#"{"format":1,"id":"s1","start":1795509000,"utc_offset_min":60,"duration_s":5,"kss":5,"fog":3,"context":[],
            "trials":[{"n":1,"digit":1,"size":0,"tap":true,"rt_ms":320,"t_ms":0},{"n":2,"digit":3,"size":4,"tap":true,"rt_ms":280,"t_ms":1150}],
            "probes":[{"after":2,"answer":"blank","t_ms":2300}]}"#;
        let es: serde_json::Value = serde_json::from_str(&esiti_test("sart", sart)).unwrap();
        assert_eq!((es["commission_pct"].as_f64(), es["blank_pct"].as_f64()), (Some(100.0), Some(100.0)));
        assert_eq!(salva_test(root_s, "tel-x", "sart", sart), "");
        let nb = r#"{"format":1,"id":"n1","start":1795509000,"utc_offset_min":60,"duration_s":10,"kss":5,"fog":3,"trials":[
            {"n":1,"letter":"B","target":false,"tap":false,"rt_ms":null,"t_ms":0},{"n":2,"letter":"C","target":false,"tap":true,"rt_ms":500,"t_ms":2500},
            {"n":3,"letter":"B","target":true,"tap":true,"rt_ms":600,"t_ms":5000}]}"#;
        assert_eq!(serde_json::from_str::<serde_json::Value>(&esiti_test("nback", nb)).unwrap()["hits"], 1);
        assert_eq!(salva_test(root_s, "tel-x", "nback", nb), "");
        assert_eq!(salva_test(root_s, "tel-x", "sonno", r#"{"format":1,"id":"z1","start":1795509000,"utc_offset_min":60,"kss":7}"#), "");
        assert!(!salva_test(root_s, "tel-x", "boh", "{}").is_empty());
        let ss: serde_json::Value = serde_json::from_str(&sessioni_test(root_s, "sart")).unwrap();
        assert_eq!(ss[0]["rel"], "data/tel-x/sart/s1.glc");
        assert!(ss[0].get("trials").is_none() && ss[0].get("probes").is_none());
        let ss: serde_json::Value = serde_json::from_str(&sessioni_test(root_s, "sonno")).unwrap();
        assert_eq!(ss[0]["kss"], 7);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&sessioni_test(root_s, "nback")).unwrap()[0]["summary"]["n_targets"], 1);
        assert!(!elimina_test(root_s, "data/tel-x/pvt/p1.glc").is_empty());
        assert_eq!(elimina_test(root_s, "data/tel-x/sonno/z1.glc"), "");
        assert_eq!(sessioni_test(root_s, "sonno"), "[]");
        // Main Quest: vuota, scritta, riletta; un file rovinato è un errore, non una quest vuota.
        let q: serde_json::Value = serde_json::from_str(&quest(root_s)).unwrap();
        assert!(q["name"] == "" && q["steps"].as_array().unwrap().is_empty());
        let doc = r#"{"format":1,"updated":5,"name":"Giro","unit":"km","steps":[{"id":"t1","name":"Roma","weight":3,"done":true,"date":"2026-11-13"}]}"#;
        assert_eq!(salva_quest(root_s, "tel-x", doc), "");
        assert!(!salva_quest(root_s, "tel-x", r#"{"format":1,"updated":6,"name":"x","steps":[{"name":""}]}"#).is_empty());
        let q: serde_json::Value = serde_json::from_str(&quest(root_s)).unwrap();
        assert!(q["steps"][0]["name"] == "Roma" && q["updated"] == 5);
        std::fs::create_dir_all(root.join("data/pc-x/quest")).unwrap();
        std::fs::write(root.join("data/pc-x/quest/quest.glc"), b"rotto").unwrap();
        assert!(quest(root_s).contains("error"));
        blocca();
        assert_eq!(quest(root_s), "");
        assert_eq!(sessioni_pvt(root_s), "[]");
        assert_eq!(salva_pvt(root_s, "tel-x", &pvt.replace(r#""id":"p1""#, r#""id":"p2""#)), "");
        assert!(d.join("glance/data/tel-x/pvt/p2.glc").is_file());
        assert!(!elimina_pvt(root_s, "glance-vault.json").is_empty());
        assert_eq!(elimina_pvt(root_s, "data/tel-x/pvt/p2.glc"), "");
        assert!(!d.join("glance/data/tel-x/pvt/p2.glc").exists());
        std::fs::remove_dir_all(d).ok();
    }

    fn tempfile_dir() -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("glance-android-test-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}
