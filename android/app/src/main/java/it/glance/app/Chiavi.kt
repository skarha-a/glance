package it.glance.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import java.security.SecureRandom

/** Sblocco senza password: la chiave principale del vault è cifrata con una chiave del Keystore
 *  (StrongBox se c'è) utilizzabile solo a telefono sbloccato, quindi nessuna seconda richiesta
 *  dopo l'impronta. Il file cifrato sta nelle preferenze private dell'app, mai nel vault. */
object Chiavi {
    private const val ALIAS = "glance-vault"
    private const val PREF = "chiavi"

    private fun chiaveKeystore(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        fun genera(strongBox: Boolean): SecretKey {
            val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setUnlockedDeviceRequired(true)
                .setIsStrongBoxBacked(strongBox)
                .build()
            return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
        }
        return runCatching { genera(true) }.getOrElse { genera(false) }
    }

    fun salva(ctx: Context, idVault: String, chiaveHex: String) {
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, chiaveKeystore()) }
        val dati = c.iv + c.doFinal(chiaveHex.toByteArray())
        ctx.getSharedPreferences(PREF, Context.MODE_PRIVATE).edit()
            .putString(idVault, Base64.encodeToString(dati, Base64.NO_WRAP)).apply()
    }

    /** La chiave salvata per quel vault, o null (mai salvata, telefono bloccato, Keystore cambiato). */
    fun carica(ctx: Context, idVault: String): String? = runCatching {
        val s = ctx.getSharedPreferences(PREF, Context.MODE_PRIVATE).getString(idVault, null) ?: return null
        val dati = Base64.decode(s, Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, chiaveKeystore(), GCMParameterSpec(128, dati, 0, 12))
        String(c.doFinal(dati, 12, dati.size - 12))
    }.getOrNull()

    /* Copia dei dati per l'avvio veloce. StrongBox è lentissimo su dati grandi (secondi su 100 KB),
     * quindi i dati si cifrano in software con una chiave casuale; quella chiave (32 byte) è cifrata
     * con una chiave del Keystore nel TEE, sempre solo a telefono sbloccato, e una volta aperta resta
     * in memoria finché vive il processo. */
    private const val ALIAS_CACHE = "glance-cache"
    private const val PREF_CACHE = "chiave-cache"
    @Volatile private var chiaveCache: SecretKeySpec? = null

    private fun keystoreCache(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS_CACHE, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(ALIAS_CACHE, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUnlockedDeviceRequired(true)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    @Synchronized
    private fun chiaveDati(ctx: Context, crea: Boolean): SecretKeySpec? {
        chiaveCache?.let { return it }
        val prefs = ctx.getSharedPreferences(PREF, Context.MODE_PRIVATE)
        val salvata = prefs.getString(PREF_CACHE, null)
        val grezza = if (salvata != null) {
            val dati = Base64.decode(salvata, Base64.NO_WRAP)
            val c = Cipher.getInstance("AES/GCM/NoPadding")
            c.init(Cipher.DECRYPT_MODE, keystoreCache(), GCMParameterSpec(128, dati, 0, 12))
            c.doFinal(dati, 12, dati.size - 12)
        } else {
            if (!crea) return null
            val nuova = ByteArray(32).also { SecureRandom().nextBytes(it) }
            val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, keystoreCache()) }
            prefs.edit().putString(PREF_CACHE, Base64.encodeToString(c.iv + c.doFinal(nuova), Base64.NO_WRAP)).commit()
            nuova
        }
        return SecretKeySpec(grezza, "AES").also { chiaveCache = it }
    }

    /** Cifra dati locali (la copia dei dati per l'avvio veloce). */
    fun sigilla(ctx: Context, dati: ByteArray): ByteArray? = runCatching {
        val iv = ByteArray(12).also { SecureRandom().nextBytes(it) }
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.ENCRYPT_MODE, chiaveDati(ctx, crea = true)!!, GCMParameterSpec(128, iv))
        iv + c.doFinal(dati)
    }.getOrNull()

    fun apri(ctx: Context, dati: ByteArray): ByteArray? = runCatching {
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, chiaveDati(ctx, crea = false) ?: return null, GCMParameterSpec(128, dati, 0, 12))
        c.doFinal(dati, 12, dati.size - 12)
    }.getOrNull()

    fun dimentica(ctx: Context, idVault: String) {
        ctx.getSharedPreferences(PREF, Context.MODE_PRIVATE).edit().remove(idVault).apply()
    }
}
