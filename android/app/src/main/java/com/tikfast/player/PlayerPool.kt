package com.tikfast.player

import android.content.Context
import android.view.SurfaceView
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer

/**
 * Pool of 3 reusable Media3 ExoPlayer instances bound to SurfaceView for instant zero-lag swipes
 * and minimal RAM usage (<100 MB budget).
 */
class PlayerPool(context: Context) {
    private val appContext = context.applicationContext
    private val poolSize = 3
    private val players: Array<ExoPlayer?> = arrayOfNulls(poolSize)
    private val boundUrls: Array<String?> = arrayOfNulls(poolSize)

    private fun getOrCreate(slot: Int): ExoPlayer {
        val index = Math.floorMod(slot, poolSize)
        return players[index] ?: buildPlayer().also { players[index] = it }
    }

    private fun buildPlayer(): ExoPlayer {
        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(
                /* minBufferMs = */ 1_500,
                /* maxBufferMs = */ 8_000,
                /* bufferForPlaybackMs = */ 250,
                /* bufferForPlaybackAfterRebufferMs = */ 500
            )
            .build()
        return ExoPlayer.Builder(appContext)
            .setLoadControl(loadControl)
            .build()
    }

    fun acquireForPage(
        pageIndex: Int,
        playbackUrl: String,
        speed: Float,
        loopVideo: Boolean
    ): ExoPlayer {
        val slot = Math.floorMod(pageIndex, poolSize)
        val player = getOrCreate(slot)
        if (boundUrls[slot] != playbackUrl) {
            boundUrls[slot] = playbackUrl
            player.setMediaItem(MediaItem.fromUri(playbackUrl))
            player.prepare()
        }
        player.repeatMode = if (loopVideo) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF
        player.playbackParameters = PlaybackParameters(speed)
        return player
    }

    fun attachSurface(player: ExoPlayer, surfaceView: SurfaceView?) {
        player.setVideoSurfaceView(surfaceView)
    }

    fun pauseExcept(activePageIndex: Int) {
        val activeSlot = Math.floorMod(activePageIndex, poolSize)
        players.forEachIndexed { idx, player ->
            if (player != null && idx != activeSlot) {
                player.playWhenReady = false
            }
        }
    }

    fun releaseAll() {
        players.forEachIndexed { idx, player ->
            player?.release()
            players[idx] = null
            boundUrls[idx] = null
        }
    }
}
