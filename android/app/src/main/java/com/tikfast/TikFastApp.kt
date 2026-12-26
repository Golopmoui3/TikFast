package com.tikfast

import android.app.Application
import android.content.Context
import com.tikfast.data.CookieStore
import com.tikfast.data.EngineRepository
import com.tikfast.data.MediaStoreSaver
import com.tikfast.player.PlayerPool

class AppContainer(context: Context) {
    private val appContext = context.applicationContext

    val cookieStore: CookieStore by lazy { CookieStore(appContext) }
    val mediaStoreSaver: MediaStoreSaver by lazy { MediaStoreSaver(appContext) }

    val engineRepository: EngineRepository by lazy {
        val dataDir = appContext.filesDir.resolve("tikfast_data").apply { mkdirs() }
        val cacheDir = appContext.cacheDir.resolve("tikfast_media_cache").apply { mkdirs() }
        EngineRepository(
            dataDir = dataDir.absolutePath,
            cacheDir = cacheDir.absolutePath,
            cookieStore = cookieStore,
            mediaStoreSaver = mediaStoreSaver
        )
    }

    val playerPool: PlayerPool by lazy { PlayerPool(appContext) }
}

class TikFastApp : Application() {
    val container: AppContainer by lazy { AppContainer(this) }

    override fun onCreate() {
        super.onCreate()
        // Intentionally empty to keep cold start ~0.5s; all components init lazily.
    }
}
