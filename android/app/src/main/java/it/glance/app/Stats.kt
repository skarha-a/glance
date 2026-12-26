package it.glance.app

import java.time.DayOfWeek
import java.time.LocalDate
import java.util.Locale
import java.util.TreeMap
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Periodo mostrato. 30 e 90 giorni: linee con la media mobile di 7 giorni (la tendenza si vede,
 * il rumore di un giorno no). Oltre: medie settimanali.
 */
enum class Period(val days: Long, val label: String, val weekly: Boolean, val smooth: Boolean) {
    W(7, "7g", false, false), M(30, "30g", false, true), Q(90, "90g", false, true), H(182, "6m", true, false), Y(365, "1a", true, false);

    fun from(today: LocalDate): LocalDate = today.minusDays(days - 1)
}

/** Punti di [days] tra [from] e [to] compresi. */
fun TreeMap<LocalDate, Double>.window(from: LocalDate, to: LocalDate): List<Pair<LocalDate, Double>> =
    subMap(from, true, to, true).map { it.key to it.value }

/** Medie per settimana (da lunedì), messe all'inizio della settimana. */
fun List<Pair<LocalDate, Double>>.weekly(): List<Pair<LocalDate, Double>> =
    groupBy { it.first.with(DayOfWeek.MONDAY) }.map { (d, v) -> d to v.map { it.second }.average() }.sortedBy { it.first }

/** Media mobile centrata: per ogni giorno la media dei punti entro ±[radius] giorni. */
fun List<Pair<LocalDate, Double>>.rolling(radius: Long = 3): List<Pair<LocalDate, Double>> = map { (d, _) ->
    d to filter { abs(it.first.toEpochDay() - d.toEpochDay()) <= radius }.map { it.second }.average()
}

/** Scala ogni serie fra 0 e 1 (minimo → 0, massimo → 1) per confrontare unità diverse. Serie piatta → 0,5. */
fun List<Pair<LocalDate, Double>>.normalized(): List<Pair<LocalDate, Double>> {
    if (isEmpty()) return this
    val lo = minOf { it.second }
    val hi = maxOf { it.second }
    return if (hi - lo < 1e-9) map { it.first to 0.5 } else map { it.first to (it.second - lo) / (hi - lo) }
}

/** Punto più vicino a [day], se dista al massimo [maxDays] giorni. */
fun List<Pair<LocalDate, Double>>.nearest(day: LocalDate, maxDays: Long): Pair<LocalDate, Double>? =
    minByOrNull { abs(it.first.toEpochDay() - day.toEpochDay()) }
        ?.takeIf { abs(it.first.toEpochDay() - day.toEpochDay()) <= maxDays }

/** Valore leggibile con l'unità della metrica. */
fun Metric.format(v: Double): String = when (unit) {
    "ora" -> {
        val m = (v * 60).roundToInt().coerceAtLeast(0)
        "%d:%02d".format(m / 60 % 24, m % 60)
    }
    "h" -> {
        val m = (v * 60).roundToInt()
        if (m < 60) "$m min" else "%d h %02d".format(m / 60, m % 60)
    }
    "sì/no" -> "${(v * 100).roundToInt()}%"
    "/10" -> "%.1f/10".format(L.locale, v)
    "%" -> "%,.${decimals}f%%".format(L.locale, v)
    else -> "%,.${decimals}f".format(L.locale, v) + if (unit.isEmpty()) "" else " " + unitLabel(unit)
}

/** Unità nella lingua scelta (quelle del nucleo sono in italiano). */
fun unitLabel(u: String): String = if (!L.en) u else when (u) {
    "carte" -> "cards"
    "volte" -> "times"
    "passi" -> "steps"
    else -> u
}

/** Riassunto del periodo: media; per i sì/no i giorni "sì". */
fun Metric.summary(points: List<Pair<LocalDate, Double>>): String {
    if (points.isEmpty()) return "—"
    return if (unit == "sì/no") {
        val n = points.count { it.second >= 0.5 }
        "$n / ${points.size} " + tr("giorni", "days")
    } else format(points.map { it.second }.average())
}

/**
 * Andamento nel periodo: media della seconda metà contro la prima. 1 = sale, -1 = scende,
 * 0 = stabile (differenza sotto il 3% dell'escursione) o pochi dati.
 */
fun List<Pair<LocalDate, Double>>.trend(): Int {
    if (size < 4) return 0
    val half = size / 2
    val a = take(half).map { it.second }.average()
    val b = drop(size - half).map { it.second }.average()
    val span = (maxOf { it.second } - minOf { it.second }).takeIf { it > 1e-9 } ?: return 0
    val d = (b - a) / span
    return if (d > 0.03) 1 else if (d < -0.03) -1 else 0
}
