//! Mette insieme una sessione: sceglie i suoni, il piano, i posti e prepara il mixer.

use crate::att::{self, Category, Phase, Plan, Rng, Say, Settings, Step};
use crate::audio::{self, Mix, Shared};
use crate::registro::{Log, Sink};
use crate::spazio::{self, Place};
use anyhow::{Result, bail};
use glance_core::{lang, t};
use std::path::Path;
use std::sync::Arc;

pub struct Ready {
    pub mix: Mix,
    pub shared: Arc<Shared>,
    pub plan: Plan,
    pub cats: Vec<Category>,
    pub places: Vec<Place>,
    /// Lingua dei nomi, quella della voce.
    pub english: bool,
    /// Solo per una sessione vera.
    pub log: Option<Log>,
}

/// `only`: dieci secondi di quella categoria, da sola. Ci mette un attimo (decodifica i primi pezzi): mai nel
/// thread dello schermo.
pub fn build(root: &Path, all: &[Category], s: &Settings, only: Option<usize>, sink: Option<Sink>) -> Result<Ready> {
    let mut rng = Rng::random();
    let cats: Vec<Category> = match only {
        Some(i) => all.get(i).cloned().into_iter().collect(),
        None => s.choose(all, &mut rng).into_iter().map(|i| all[i].clone()).collect(),
    };
    if cats.len() < if only.is_some() { 1 } else { 2 } {
        bail!(t!("servono almeno due categorie di suoni", "at least two sound categories are needed"));
    }
    // Nell'ascolto di prova il suono è solo: niente rialzo.
    let s = Settings { boost: if only.is_some() { 0 } else { s.boost }, ..s.clone() };
    let english = s.english();
    let mut plan = match only {
        // Ascolto: il nome e 10 secondi di quel suono.
        Some(_) => Plan { steps: vec![Step { at: 0.3, phase: Phase::Selective, target: Some(0), say: Say::Name(0) }], seconds: 10.0, turns: vec![] },
        None => {
            // I nomi dei tipi si conoscono solo dopo: si conta su due secondi.
            let len = |x| match x {
                Say::Name(i) if !cats[i].kinds.is_empty() => 2.0,
                x => audio::seconds(&lang::with(english, || audio::phrase(root, &s.speaker, x, &cats))),
            };
            att::plan(&s, cats.len(), len, &mut rng)
        }
    };
    plan.draw_kinds(&cats, s.vary, &mut rng);
    let say = lang::with(english, || audio::phrases(root, &s.speaker, &plan, &cats));
    if plan.steps.iter().zip(&say).any(|(p, v)| p.target.is_some() && v.is_empty()) {
        bail!(t!("manca la voce guida: esegui packaging/suoni.py o installa espeak-ng", "the guide voice is missing: run packaging/suoni.py or install espeak-ng"));
    }
    let fixed: Vec<_> = cats.iter().map(|c| s.place(c)).collect();
    // L'altezza è quella del tipo che si sente; se cambia durante la sessione, quella solita della categoria.
    let kind = |i: usize| if s.vary { None } else { plan.kind(i, 0.0) };
    let heights: Vec<_> = cats.iter().enumerate().map(|(i, c)| crate::altezze::range(&c.id, kind(i).map_or("", |k| &c.kinds[k].name))).collect();
    let places = spazio::places(&fixed, &heights, s.listen, &mut rng);
    let (mix, shared) = audio::mix(&cats, &plan, say, &places, &s)?;
    let log = only.is_none().then(|| Log::new(&plan, &cats, &places, &s, english, shared.clone(), sink));
    Ok(Ready { mix, shared, plan, cats, places, english, log })
}
