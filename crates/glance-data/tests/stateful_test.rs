//! Bug hunt 2026-11-21, fase 3: sequenze casuali di salvataggi ed eliminazioni di sessioni PVT,
//! SART, 2-back e "Ho sonno" confrontate con un modello in memoria (I-55…I-58).
//! Generatore SplitMix64 con seed fisso, come `stateful.rs`.
//!
//! `cargo test -p glance-data --test stateful_test` (breve) o `-- --ignored` (300 sequenze).

use glance_core::{PublicKey, SecretKey, Vault};
use glance_data::cognitivi::{self as c, NbackSession, NbackTrial, Probe, SartSession, SartTrial, SonnoEvent};
use glance_data::pvt::{self, Session, Trial};
use glance_data::Metric;
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())]
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.next() % 100 < pct
    }
}

fn vault() -> (tempfile::TempDir, Vault, PublicKey, SecretKey) {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("glance")).unwrap();
    let v = Vault::new(d.path().join("glance"));
    let mut kdf = glance_core::crypto::KdfParams::new_default().unwrap();
    kdf.m_kib = 64;
    kdf.t = 1;
    kdf.p = 1;
    let pk = v.create_with("pw", kdf).unwrap();
    let sk = v.unlock("pw").unwrap();
    (d, v, pk, sk)
}

const DEVICES: [&str; 2] = ["tel-a", "tel-b"];
const IDS: [&str; 5] = ["s1", "s2", "s3", "s4", "s5"];
const OFFS: [i32; 5] = [0, 60, 120, -720, 840];
const CONTEXTS: [&str; 5] = ["before_lunch", "after_lunch", "after_gym", "just_woke", "evening"];

fn head(r: &mut Rng) -> (i64, i32, u8, u8, Vec<String>) {
    // Attorno al 2026-11-20, con ore che attraversano la mezzanotte locale.
    let start = 1_795_100_000 + r.below(5 * 86_400) as i64;
    let ctx = CONTEXTS.iter().filter(|_| r.chance(20)).map(|s| s.to_string()).collect();
    (start, r.pick(&OFFS), 1 + r.below(9) as u8, r.below(11) as u8, ctx)
}

fn pvt_session(r: &mut Rng, id: &str) -> Session {
    let (start, off, kss, fog, context) = head(r);
    let n = 1 + r.below(40);
    let mut t_ms = 0.0;
    let trials = (0..n)
        .map(|i| {
            t_ms += 1000.0 + r.below(3000) as f64;
            let (kind, rt_ms) = match r.below(10) {
                0 => ("timeout", Some(pvt::TIMEOUT_MS)),
                1 => ("false", None),
                2 => ("false", Some(r.pick(&[0.0, 50.0, 99.999]))),
                _ => ("valid", Some(r.pick(&[100.0, 100.5, 250.0, 354.999, 355.0, 499.9, 500.0, 29_999.9]))),
            };
            Trial { n: i as u32 + 1, kind: kind.into(), rt_ms, isi_ms: r.pick(&[0.0, 1500.0, 10_000.0]), t_ms }
        })
        .collect();
    let duration_s = r.pick(&[pvt::STANDARD_S, pvt::BATTERY_S, 30.0, 600.0]);
    Session { format: 1, id: id.into(), battery: String::new(), start, utc_offset_min: off, duration_s, kss, fog, context, summary: Default::default(), trials }
}

fn sart_session(r: &mut Rng, id: &str) -> SartSession {
    let (start, off, kss, fog, context) = head(r);
    let n = if r.chance(60) { c::SART_TRIALS } else { 2 + r.below(20) };
    let trials: Vec<SartTrial> = (0..n)
        .map(|i| {
            let tap = r.chance(70);
            let rt_ms = tap.then(|| r.pick(&[0.0, 0.5, 120.0, 400.0, 2.0 * c::SART_SOA_MS - 0.1]));
            SartTrial { n: i as u32 + 1, digit: 1 + r.below(9) as u8, size: r.below(5) as u8, tap, rt_ms, t_ms: i as f64 * c::SART_SOA_MS }
        })
        .collect();
    let mut probes = vec![];
    let mut after = 0;
    while r.chance(50) {
        after += 1 + r.below(30) as u32;
        if after as usize > n {
            break;
        }
        probes.push(Probe { after, answer: r.pick(&c::PROBE_ANSWERS).into(), t_ms: after as f64 * c::SART_SOA_MS });
    }
    SartSession { format: 1, id: id.into(), battery: String::new(), start, utc_offset_min: off, duration_s: r.pick(&[60.0, 124.2, 900.0]), kss, fog, context, summary: Default::default(), trials, probes }
}

fn nback_session(r: &mut Rng, id: &str) -> NbackSession {
    let (start, off, kss, fog, context) = head(r);
    let n = if r.chance(60) { c::NBACK_TRIALS } else { 1 + r.below(10) };
    let letters: Vec<String> = (0..n).map(|_| r.pick(&["B", "F", "K"]).to_string()).collect();
    let trials = (0..n)
        .map(|i| {
            let tap = r.chance(40);
            let rt_ms = tap.then(|| r.pick(&[0.0, 300.0, 2.0 * c::NBACK_SOA_MS - 0.1]));
            NbackTrial { n: i as u32 + 1, letter: letters[i].clone(), target: i >= 2 && letters[i] == letters[i - 2], tap, rt_ms, t_ms: i as f64 * c::NBACK_SOA_MS }
        })
        .collect();
    NbackSession { format: 1, id: id.into(), battery: String::new(), start, utc_offset_min: off, duration_s: r.pick(&[54.0, 120.0]), kss, fog, context, summary: Default::default(), trials }
}

/// I-56: nessun valore giornaliero NaN o infinito (diventerebbe `null` nel JSON per l'app).
fn finite(ms: &[Metric], what: &str, seed: u64) {
    for m in ms {
        for (d, v) in &m.days {
            assert!(v.is_finite(), "seed {seed}: {what} {} il {d} = {v}", m.id);
        }
    }
}

fn sequenza(seed: u64, steps: usize) -> usize {
    let mut r = Rng(seed);
    let (_d, v, pk, sk) = vault();
    // Modello: (sorgente, dispositivo, id) → JSON della sessione salvata (senza summary).
    let mut model: BTreeMap<(&str, &str, &str), serde_json::Value> = BTreeMap::new();
    let mut saved = 0;
    for _ in 0..steps {
        let (dev, id) = (r.pick(&DEVICES), r.pick(&IDS));
        let strip = |mut j: serde_json::Value| {
            j.as_object_mut().unwrap().remove("summary");
            j
        };
        match r.below(6) {
            0 => {
                let s = pvt_session(&mut r, id);
                if pvt::save(&v, &pk, dev, &s).is_ok() {
                    model.insert((pvt::SOURCE, dev, id), strip(serde_json::to_value(&s).unwrap()));
                    saved += 1;
                } else {
                    // I-58: si rifiuta solo ciò che la validazione rifiuta.
                    assert!(s.validate().is_err(), "seed {seed}: salvataggio PVT fallito su sessione valida");
                }
            }
            1 => {
                let s = sart_session(&mut r, id);
                if c::save(&v, &pk, dev, &s).is_ok() {
                    model.insert((c::SART, dev, id), strip(serde_json::to_value(&s).unwrap()));
                    saved += 1;
                } else {
                    assert!(s.validate().is_err(), "seed {seed}: salvataggio SART fallito su sessione valida");
                }
            }
            2 => {
                let s = nback_session(&mut r, id);
                if c::save(&v, &pk, dev, &s).is_ok() {
                    model.insert((c::NBACK, dev, id), strip(serde_json::to_value(&s).unwrap()));
                    saved += 1;
                } else {
                    assert!(s.validate().is_err(), "seed {seed}: salvataggio 2-back fallito su sessione valida");
                }
            }
            3 => {
                let (start, off, kss, _, _) = head(&mut r);
                let e = SonnoEvent { format: 1, id: id.into(), start, utc_offset_min: off, kss };
                c::save(&v, &pk, dev, &e).unwrap();
                model.insert((c::SONNO, dev, id), serde_json::to_value(&e).unwrap());
                saved += 1;
            }
            _ => {
                let src = r.pick(&[pvt::SOURCE, c::SART, c::NBACK, c::SONNO]);
                let rel = Vault::rel_path(dev, src, id).unwrap();
                let res = if src == pvt::SOURCE { pvt::delete(&v, &rel) } else { c::delete(&v, &rel) };
                assert_eq!(res.is_ok(), model.remove(&(src, dev, id)).is_some(), "seed {seed}: elimina {rel}");
            }
        }
        // I-55: dopo ogni passo la lettura restituisce esattamente il modello.
        let mut got: BTreeMap<(String, String, String), serde_json::Value> = BTreeMap::new();
        let p = pvt::load(&v, &sk).unwrap();
        for s in &p {
            // I-57: esiti = ricalcolo dalle prove.
            assert_eq!(Some(s.session.summary.clone()), pvt::summarize(&s.session.trials), "seed {seed}");
            got.insert((pvt::SOURCE.into(), s.device.clone(), s.session.id.clone()), strip(serde_json::to_value(&s.session).unwrap()));
        }
        let sa = c::load::<SartSession>(&v, &sk).unwrap();
        for s in &sa {
            assert_eq!(Some(s.session.summary.clone()), c::sart_summary(&s.session.trials, &s.session.probes), "seed {seed}");
            got.insert((c::SART.into(), s.device.clone(), s.session.id.clone()), strip(serde_json::to_value(&s.session).unwrap()));
        }
        let nb = c::load::<NbackSession>(&v, &sk).unwrap();
        for s in &nb {
            assert_eq!(Some(s.session.summary.clone()), c::nback_summary(&s.session.trials), "seed {seed}");
            got.insert((c::NBACK.into(), s.device.clone(), s.session.id.clone()), strip(serde_json::to_value(&s.session).unwrap()));
        }
        let so = c::load::<SonnoEvent>(&v, &sk).unwrap();
        for s in &so {
            got.insert((c::SONNO.into(), s.device.clone(), s.session.id.clone()), serde_json::to_value(&s.session).unwrap());
        }
        let want: BTreeMap<(String, String, String), serde_json::Value> =
            model.iter().map(|((a, b, c), j)| ((a.to_string(), b.to_string(), c.to_string()), j.clone())).collect();
        assert_eq!(got, want, "seed {seed}");
        finite(&pvt::metrics(&p), "pvt", seed);
        finite(&c::sart_metrics(&sa), "sart", seed);
        finite(&c::nback_metrics(&nb), "nback", seed);
        finite(&c::sonno_metrics(&so), "sonno", seed);
    }
    saved
}

#[test]
fn sequenze_test_cognitivi_brevi() {
    let saved: usize = (20261121..20261131).map(|s| sequenza(s, 30)).sum();
    assert!(saved > 50, "troppo pochi salvataggi riusciti: {saved}");
}

#[test]
#[ignore = "lungo: 300 sequenze da 60 passi"]
fn sequenze_test_cognitivi_lunghe() {
    for s in 20261200..20261500 {
        sequenza(s, 60);
    }
}
