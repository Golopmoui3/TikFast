package com.tikfast.data

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey

class CookieStore(context: Context) {
    private val prefs: SharedPreferences by lazy {
        val masterKey = MasterKey.Builder(context.applicationContext)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()

        EncryptedSharedPreferences.create(
            context.applicationContext,
            PREFS_NAME,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM
        )
    }

    fun getCookies(): String? = prefs.getString(KEY_COOKIES, null)

    fun saveCookies(cookies: String?) {
        prefs.edit().apply {
            if (cookies.isNullOrBlank()) {
                remove(KEY_COOKIES)
            } else {
                putString(KEY_COOKIES, cookies.trim())
            }
        }.apply()
    }

    fun clear() {
        prefs.edit().remove(KEY_COOKIES).apply()
    }

    companion object {
        private const val PREFS_NAME = "tikfast_secure_cookies"
        private const val KEY_COOKIES = "session_cookies"
    }
}
