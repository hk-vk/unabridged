package io.github.hkvk.unabridged.playback

import android.content.Context
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.extractor.DefaultExtractorsFactory

/** Opens files the same way for reading tags and for playing. */
fun audioSources(context: Context, data: DataSource.Factory = DefaultDataSource.Factory(context)) =
    DefaultMediaSourceFactory(data, audioExtractors())

/** Plain MP3s often lack a seek table. Estimating from the bitrate gives them a length and lets them seek. */
fun audioExtractors() = DefaultExtractorsFactory().setConstantBitrateSeekingEnabled(true)
