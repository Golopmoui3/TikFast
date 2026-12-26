package com.tikfast.data

import android.content.ContentValues
import android.content.Context
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

class MediaStoreSaver(private val context: Context) {

    fun saveVideo(sourceFile: File, displayName: String, mimeType: String = "video/mp4"): Uri? =
        saveMedia(
            sourceFile = sourceFile,
            displayName = displayName,
            mimeType = mimeType,
            collection = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            } else {
                MediaStore.Video.Media.EXTERNAL_CONTENT_URI
            },
            relativePath = "${Environment.DIRECTORY_MOVIES}/TikFast",
            legacyDirType = Environment.DIRECTORY_MOVIES
        )

    fun saveImage(sourceFile: File, displayName: String, mimeType: String = "image/jpeg"): Uri? =
        saveMedia(
            sourceFile = sourceFile,
            displayName = displayName,
            mimeType = mimeType,
            collection = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            } else {
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI
            },
            relativePath = "${Environment.DIRECTORY_MOVIES}/TikFast",
            legacyDirType = Environment.DIRECTORY_MOVIES
        )

    fun saveAudio(sourceFile: File, displayName: String, mimeType: String = "audio/mpeg"): Uri? =
        saveMedia(
            sourceFile = sourceFile,
            displayName = displayName,
            mimeType = mimeType,
            collection = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            } else {
                MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
            },
            relativePath = "${Environment.DIRECTORY_MUSIC}/TikFast",
            legacyDirType = Environment.DIRECTORY_MUSIC
        )

    private fun saveMedia(
        sourceFile: File,
        displayName: String,
        mimeType: String,
        collection: Uri,
        relativePath: String,
        legacyDirType: String
    ): Uri? {
        if (!sourceFile.exists() || sourceFile.length() == 0L) return null

        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val resolver = context.contentResolver
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, displayName)
                put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
                put(MediaStore.MediaColumns.RELATIVE_PATH, relativePath)
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }

            val uri = resolver.insert(collection, values) ?: return null
            try {
                resolver.openOutputStream(uri)?.use { out ->
                    FileInputStream(sourceFile).use { input -> input.copyTo(out) }
                } ?: throw IllegalStateException("Cannot open output stream for $uri")
                val doneValues = ContentValues().apply {
                    put(MediaStore.MediaColumns.IS_PENDING, 0)
                }
                resolver.update(uri, doneValues, null, null)
                uri
            } catch (_: Exception) {
                resolver.delete(uri, null, null)
                null
            }
        } else {
            @Suppress("DEPRECATION")
            val baseDir = Environment.getExternalStoragePublicDirectory(legacyDirType)
            val targetDir = File(baseDir, "TikFast").apply { mkdirs() }
            val destFile = File(targetDir, displayName)
            try {
                FileInputStream(sourceFile).use { input ->
                    FileOutputStream(destFile).use { output -> input.copyTo(output) }
                }
                MediaScannerConnection.scanFile(
                    context,
                    arrayOf(destFile.absolutePath),
                    arrayOf(mimeType),
                    null
                )
                Uri.fromFile(destFile)
            } catch (_: Exception) {
                null
            }
        }
    }
}
