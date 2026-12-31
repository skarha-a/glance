package it.glance.app

/** Il nucleo in Rust (crates/glance-android): vault, cifratura, lettura delle sorgenti.
 *  Le funzioni che possono fallire restituiscono "" se va bene, altrimenti il messaggio d'errore. */
object Nucleo {
    init { System.loadLibrary("glance_android") }

    external fun haVault(root: String): Boolean
    external fun idVault(root: String): String
    external fun apri(root: String, password: String): String
    external fun apriConChiave(root: String, chiave: String): String
    external fun chiave(): String
    external fun aperto(): Boolean
    external fun blocca()
    /** JSON `{"metrics":[{id,name,unit,group,decimals,days:{"AAAA-MM-GG":valore}}],"errors":[…]}`. */
    external fun metriche(base: String, oggi: String): String
    /** Evento in JSON {id,date,time?,text,emotion?,created}; scrive con la chiave pubblica. */
    external fun salvaEvento(root: String, device: String, json: String): String
    /** Sblocchi di un giorno: JSON {format:1,date,count,updated}; scrive con la chiave pubblica. */
    external fun salvaSblocchi(root: String, device: String, json: String): String
    /** JSON [{rel,device,id,date,time?,text,emotion?,created}], dal più recente; vault bloccato → []. */
    external fun eventi(root: String): String
    external fun eliminaEvento(root: String, rel: String): String
    /** Grafici condivisi con il PC: JSON {format:1,updated,on,charts:[{id,name,metrics}]}, "" se non ce ne sono. */
    external fun grafici(root: String): String
    external fun salvaGrafici(root: String, device: String, json: String): String
    /** Main Quest: JSON {format:1,updated,name,unit,steps}, {"error":…} se non si legge, "" a vault bloccato. */
    external fun quest(root: String): String
    external fun salvaQuest(root: String, device: String, json: String): String
    /** Attention training (crates/glance-android/src/esercizi.rs): categorie [{id,it,en,kinds,low,high}]. */
    external fun attSuoni(root: String): String
    /** Impostazioni complete e dentro i limiti ("" = quelle di partenza). */
    external fun attImpostazioni(json: String): String
    /** Prepara la sessione ([solo] = ascolto di una categoria): ci mette un attimo. */
    external fun attAvvia(root: String, device: String, json: String, solo: String, lingua: String): String
    /** Prossimi campioni (stereo, 48 kHz): quanti ne ha scritti, 0 = finita. */
    external fun attLeggi(out: FloatArray): Int
    /** Respiro lento e meditazione ([quale] = "breath" | "meditation"), come le due sopra. */
    external fun calmaImpostazioni(quale: String, json: String): String
    external fun calmaAvvia(root: String, device: String, json: String, lingua: String): String
    /** Respiri della sessione, in secondi: [[inizio, inspirazione, espirazione]]. */
    external fun attRespiri(): String
    /** Secondi di sessione già scritti da [attLeggi]. */
    external fun attSecondi(): Double
    /** Un battito: secondo della sessione, ms dal precedente, [exact] = intervallo misurato (se no, dai battiti al minuto). */
    external fun cuoreBattito(at: Double, rr: Double, exact: Boolean)
    /** {waves:[[ritmo, onda]], best} della sessione, "" senza battiti. */
    external fun cuoreEsito(): String
    /** Indirizzo del bracciale Garmin dal database di Gadgetbridge ([base] = cartella sincronizzata), "" se non c'è. */
    external fun cuoreIndirizzo(base: String): String
    external fun attStato(): String
    external fun attPausa(on: Boolean)
    /** Ferma e scrive il diario della sessione nel vault. */
    external fun attFerma(): String
    /** Solo le metriche personalizzate {custom,metrics}: veloce, per il widget. */
    external fun personali(root: String): String
    external fun eliminaValore(root: String, metric: String, date: String): String
    /** Nuova password (vault aperto); stessa coppia di chiavi. */
    external fun cambiaPassword(root: String, nuova: String): String
    /** Categoria di un'app del PC: good | neutral | bad. */
    external fun categoriaPc(root: String, device: String, app: String, cat: String): String
    /** Metrica personalizzata: JSON {id,name,kind,unit,decimals,better,created}. */
    external fun salvaMetrica(root: String, device: String, json: String): String
    external fun eliminaMetrica(root: String, id: String): String
    /** Valore: [def] = JSON della definizione, [json] = {metric,date,value,updated}. */
    external fun salvaValore(root: String, device: String, def: String, json: String): String
    /** Sessione del PVT-B (JSON `pvt::Session`, vedi docs/PIANO.md): scrive con la chiave pubblica. */
    external fun salvaPvt(root: String, device: String, json: String): String
    /** Esiti di `{"trials":[…]}` in JSON (`pvt::Summary`); "" se nessuno stimolo valido. */
    external fun esitiPvt(json: String): String
    /** Sessioni del PVT senza le prove, dalla più vecchia; vault bloccato → []. */
    external fun sessioniPvt(root: String): String
    /** Elimina una sessione del PVT (solo percorsi data/<disp>/pvt/<id>.glc). */
    external fun eliminaPvt(root: String, rel: String): String
    /** SART, 2-back, "Ho sonno" (kind = sart | nback | sonno): salva con la chiave pubblica. */
    external fun salvaTest(root: String, device: String, kind: String, json: String): String
    /** Esiti di una sessione SART o 2-back (JSON del summary), "" se non calcolabili. */
    external fun esitiTest(kind: String, json: String): String
    /** Sessioni di un test senza prove, dalla più vecchia; vault bloccato → []. */
    external fun sessioniTest(root: String, kind: String): String
    /** Elimina una sessione SART / 2-back / "Ho sonno". */
    external fun eliminaTest(root: String, rel: String): String
}
