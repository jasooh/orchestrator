package app.planner.desktop

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** The app's Rust code, in `src-tauri/src/phone.rs`. */
object Native {
  init {
    System.loadLibrary("planner_lib")
  }

  private external fun key(key: ByteArray)
  /** Whether someone is looking, and whether alerts can be shown. */
  external fun seen(seen: Boolean, alerts: Boolean)
  private external fun look(folder: String, sync: Boolean, alerts: Boolean): String

  private var ready = false

  /** Gives Rust the key of the database. Anything that starts the app does this first. */
  @Synchronized
  fun start(context: Context) {
    if (ready) return
    key(Keystore.databaseKey(context))
    ready = true
  }

  /** Never two at once, which could show an alert twice. */
  @Synchronized
  fun look(context: Context, sync: Boolean): String {
    start(context)
    return look(folder(context).path, sync, Alerts.allowed(context))
  }
}

/** Where Tauri keeps the app's data. */
private fun folder(context: Context): File = context.dataDir

/** A key that never leaves Android's Keystore closes the one of the database. */
private object Keystore {
  private const val NAME = "database"
  private const val STORE = "AndroidKeyStore"
  private const val CIPHER = "AES/GCM/NoPadding"
  private const val IV = 12

  fun databaseKey(context: Context): ByteArray {
    val file = File(context.noBackupFilesDir, "key")
    if (file.exists()) {
      val bytes = file.readBytes()
      val cipher = Cipher.getInstance(CIPHER)
      cipher.init(Cipher.DECRYPT_MODE, wrapping(), GCMParameterSpec(128, bytes, 0, IV))
      return cipher.doFinal(bytes, IV, bytes.size - IV)
    }
    // Never a new key for old data, which it could not open.
    check(!File(folder(context), "planner.db").exists()) { "no key for the saved data" }
    val key = ByteArray(32).also { SecureRandom().nextBytes(it) }
    val cipher = Cipher.getInstance(CIPHER)
    cipher.init(Cipher.ENCRYPT_MODE, wrapping())
    val part = File(context.noBackupFilesDir, "key.part")
    part.outputStream().use {
      it.write(cipher.iv + cipher.doFinal(key))
      it.fd.sync()
    }
    check(part.renameTo(file)) { "the key was not saved" }
    return key
  }

  private fun wrapping(): SecretKey {
    val store = KeyStore.getInstance(STORE).apply { load(null) }
    (store.getKey(NAME, null) as SecretKey?)?.let { return it }
    val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
    val spec =
      KeyGenParameterSpec.Builder(NAME, purposes)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).run {
      init(spec)
      generateKey()
    }
  }
}
