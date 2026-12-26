package it.glance.app

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale

/** Lingua dell'interfaccia (Impostazioni): italiano o inglese, cambia al volo. */
object L {
    var en by mutableStateOf(false)
        private set

    fun load(ctx: Context) {
        en = ctx.getSharedPreferences("glance", Context.MODE_PRIVATE).getString("lang", "it") == "en"
    }

    fun set(ctx: Context, english: Boolean) {
        en = english
        ctx.getSharedPreferences("glance", Context.MODE_PRIVATE).edit().putString("lang", if (english) "en" else "it").apply()
    }

    val locale: Locale get() = if (en) Locale.ENGLISH else Locale.ITALIAN
}

/** Testo nella lingua scelta. */
fun tr(it: String, en: String) = if (L.en) en else it

/** Nome di una metrica nella lingua scelta (i nomi del nucleo sono in italiano; le personali restano come scritte). */
fun Metric.label(): String = if (!L.en) name else when (id) {
    "mf.kcal" -> "Calories"
    "mf.expenditure" -> "Energy expenditure"
    "mf.protein" -> "Protein"
    "mf.carbs" -> "Carbs"
    "mf.fat" -> "Fat"
    "mf.caffeine" -> "Caffeine"
    "mf.weight" -> "Weight"
    "mf.gym" -> "Workout"
    "anki.reviews" -> "Anki reviews"
    "anki.minutes" -> "Study time"
    "anki.learned" -> "New cards"
    "pc.active" -> "PC use"
    "pc.good" -> "PC: positive time"
    "pc.bad" -> "PC: negative time"
    "pc.neutral" -> "PC: neutral time"
    "pc.first" -> "First PC activity"
    "pc.last" -> "Last PC activity"
    "events.count" -> "Events"
    "gb.steps" -> "Steps"
    "gb.intensity" -> "Intensity minutes"
    "gb.sleep" -> "Sleep"
    "gb.sleep_deep" -> "Deep sleep"
    "gb.sleep_score" -> "Sleep score"
    "gb.bedtime" -> "Fell asleep"
    "gb.wake" -> "Woke up"
    "gb.hr_rest" -> "Resting HR"
    "gb.hrv" -> "Overnight HRV"
    "gb.stress" -> "Average stress"
    "gb.energy" -> "Body Battery max"
    "gb.resp" -> "Respiration"
    "gb.spo2" -> "Overnight SpO2"
    "gb.spo2_min" -> "Lowest SpO2"
    "pvt.rt" -> "PVT: median RT"
    "pvt.lapses" -> "PVT: lapses"
    "pvt.rt_am" -> "PVT: morning RT"
    "pvt.rt_pm" -> "PVT: afternoon RT"
    "pvt.rt_bat" -> "PVT battery: median RT"
    "pvt.lapses_bat" -> "PVT battery: lapses"
    "sart.commission" -> "SART: errors on 3"
    "sart.omission" -> "SART: misses"
    "sart.rt" -> "SART: mean RT"
    "sart.rt_cv" -> "SART: RT variability"
    "sart.wander" -> "SART: mind elsewhere"
    "sart.blank" -> "SART: mind blank"
    "sart.sleepy" -> "SART: sleepy"
    "nback.dprime" -> "2-back: d'"
    "nback.hits" -> "2-back: targets hit"
    "nback.fa" -> "2-back: false alarms"
    "nback.rt" -> "2-back: RT"
    "att.minutes" -> "Attention training"
    "breath.minutes" -> "Slow breathing"
    "meditation.minutes" -> "Meditation"
    "breath.wave" -> "Breathing: heart wave"
    "breath.sync" -> "Breathing: heart in step"
    "breath.pace" -> "Breathing: pace"
    "phone.unlocks" -> "Phone unlocks"
    "sonno.n" -> "Sleepy: times"
    "sonno.first_pm" -> "Sleepy: first after noon"
    else -> if (id.startsWith("emo.")) "Emotion: " + id.removePrefix("emo.").replaceFirstChar { it.uppercase() } else nameEn.ifBlank { name }
}

/** Nome del gruppo nella lingua scelta. */
fun groupLabel(g: String): String = if (!L.en) g else when (g) {
    "Personali" -> "Personal"
    "Studio" -> "Study"
    "Alimentazione" -> "Nutrition"
    "Cibi" -> "Foods"
    "Corpo" -> "Body"
    "Allenamento" -> "Training"
    "Emozioni" -> "Emotions"
    "Sonno" -> "Sleep"
    "Salute" -> "Health"
    "Movimento" -> "Activity"
    "Telefono" -> "Phone"
    "Vigilanza" -> "Alertness"
    "Attenzione" -> "Attention"
    "Esercizi" -> "Exercises"
    "Memoria di lavoro" -> "Working memory"
    else -> g
}

/** Frase della Karolinska Sleepiness Scale per il valore scelto (PVT). Etichette della versione a 9 livelli
 *  (Åkerstedt & Gillberg 1990), riscontrate in PMC13291010 e PMC11366868 (estremi, 4, 5, 6) il 19/11/2026. */
fun kssHint(v: Int?): String = when (v) {
    null -> tr("1 = estremamente sveglio · 9 = molto assonnato, lotto contro il sonno", "1 = extremely alert · 9 = very sleepy, fighting sleep")
    1 -> tr("1 · estremamente sveglio", "1 · extremely alert")
    2 -> tr("2 · molto sveglio", "2 · very alert")
    3 -> tr("3 · sveglio", "3 · alert")
    4 -> tr("4 · piuttosto sveglio", "4 · rather alert")
    5 -> tr("5 · né sveglio né assonnato", "5 · neither alert nor sleepy")
    6 -> tr("6 · qualche segno di sonnolenza", "6 · some signs of sleepiness")
    7 -> tr("7 · assonnato, ma restare sveglio non costa fatica", "7 · sleepy, but no effort to keep awake")
    8 -> tr("8 · assonnato, restare sveglio costa un po' di fatica", "8 · sleepy, some effort to keep awake")
    else -> tr("9 · molto assonnato, lotto contro il sonno", "9 · very sleepy, fighting sleep")
}

/** Frase di riferimento della nebbia mentale 0–10 (PVT). */
fun fogHint(v: Int?): String = when (v) {
    null -> tr("0 = testa lucida · 10 = non riesco a pensare", "0 = clear head · 10 = can't think")
    0 -> tr("0 · testa lucida, pensiero rapido", "0 · clear head, quick thinking")
    1 -> tr("1 · lucido", "1 · clear")
    2 -> tr("2 · quasi lucido, minimi rallentamenti", "2 · almost clear, slight slowdowns")
    3 -> tr("3 · lieve nebbia, mi concentro con poco sforzo", "3 · light fog, focusing takes little effort")
    4 -> tr("4 · serve un po' di sforzo per concentrarmi", "4 · focusing takes some effort")
    5 -> tr("5 · nebbia moderata: studio ma lento", "5 · moderate fog: I can study, slowly")
    6 -> tr("6 · fatico a seguire un ragionamento", "6 · hard to follow a line of reasoning")
    7 -> tr("7 · rileggo più volte, perdo il filo", "7 · I reread, I lose the thread")
    8 -> tr("8 · riesco solo a fare cose semplici", "8 · only simple tasks")
    9 -> tr("9 · quasi impossibile concentrarsi", "9 · almost impossible to focus")
    else -> tr("10 · non riesco a pensare", "10 · I can't think")
}
