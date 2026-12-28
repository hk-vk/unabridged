package io.github.hkvk.unabridged

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings as AndroidSettings
import androidx.core.content.FileProvider
import androidx.core.content.edit
import androidx.core.net.toUri
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

private const val CHECK_EVERY_MS = 24 * 60 * 60_000L
private const val CONNECT_TIMEOUT_MS = 20_000
private const val READ_TIMEOUT_MS = 60_000
private const val MAX_APK_BYTES = 250L * 1024 * 1024
private const val UPDATES_DIR = "updates"

/** A newer Android release found on GitHub Releases (or a local test feed in non-release builds). */
data class UpdateInfo(
    val version: String,
    val assetName: String,
    val downloadUrl: String,
    val sha256: String? = null,
    val notes: String? = null,
)

sealed interface UpdateState {
    data object Idle : UpdateState
    data object Checking : UpdateState
    data object UpToDate : UpdateState
    data class Available(val info: UpdateInfo) : UpdateState
    data class Downloading(val info: UpdateInfo, val progress: Float) : UpdateState
    data class Ready(val info: UpdateInfo, val file: File) : UpdateState
    data class Failed(val message: String) : UpdateState
}

/**
 * Checks GitHub Releases for a newer Android APK, downloads and verifies it, and hands it to Android's installer.
 * In release builds, only HTTPS feeds and downloads are accepted, and every APK's signing certificate must match
 * the installed app's own certificate.
 */
class AppUpdate(private val context: Context, private val scope: CoroutineScope) {
    private val prefs = context.getSharedPreferences("updates", Context.MODE_PRIVATE)
    private val folder = File(context.cacheDir, UPDATES_DIR)
    private val _state = MutableStateFlow<UpdateState>(UpdateState.Idle)
    val state: StateFlow<UpdateState> = _state.asStateFlow()

    private val _dismissedVersion = MutableStateFlow(prefs.getString("dismissedVersion", null))
    val dismissedVersion: StateFlow<String?> = _dismissedVersion.asStateFlow()

    @Volatile
    private var awaitingInstallPermission = false

    val hasUpdate: Boolean
        get() = hasUpdateBadge(_state.value, _dismissedVersion.value)

    init {
        scope.launch(Dispatchers.IO) {
            folder.deleteRecursively()
            val lastCheck = prefs.getLong("checkedAt", 0L)
            val isLocalFeed = BuildConfig.ALLOW_LOCAL_UPDATE_FEED && BuildConfig.UPDATE_FEED.startsWith("http://")
            if (isLocalFeed || System.currentTimeMillis() - lastCheck >= CHECK_EVERY_MS) {
                runCheck(quiet = true)
            }
        }
    }

    /** Manual check from Settings → About. */
    fun checkNow() {
        val current = _state.value
        if (current is UpdateState.Checking || current is UpdateState.Downloading) return
        scope.launch { runCheck(quiet = false) }
    }

    /** Dismisses the top-of-Settings banner and Home badge for the currently offered version. */
    fun dismiss() {
        val version = when (val current = _state.value) {
            is UpdateState.Available -> current.info.version
            is UpdateState.Ready -> current.info.version
            else -> return
        }
        prefs.edit { putString("dismissedVersion", version) }
        _dismissedVersion.value = version
    }

    /** Downloads and verifies the discovered update APK. */
    fun download() {
        val info = (_state.value as? UpdateState.Available)?.info ?: return
        if (_dismissedVersion.value == info.version) {
            prefs.edit { remove("dismissedVersion") }
            _dismissedVersion.value = null
        }
        _state.value = UpdateState.Downloading(info, 0f)
        scope.launch {
            _state.value = withContext(Dispatchers.IO) { downloadAndVerify(info) }
        }
    }

    /**
     * Hands the verified APK to Android's package installer. Returns false if the user first needs to enable
     * "Install unknown apps" for Unabridged in system settings (which this method opens).
     */
    fun install(from: Context): Boolean {
        val ready = _state.value as? UpdateState.Ready ?: return false
        if (!ready.file.exists()) {
            _state.value = UpdateState.Failed("The downloaded update was removed. Check again to download it.")
            return false
        }
        if (!from.packageManager.canRequestPackageInstalls()) {
            awaitingInstallPermission = true
            val allow = Intent(AndroidSettings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, "package:${from.packageName}".toUri())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                from.startActivity(allow)
            } catch (_: ActivityNotFoundException) {
                awaitingInstallPermission = false
                _state.value = UpdateState.Failed("Allow installing updates from Unabridged in your phone’s settings.")
            }
            return false
        }
        awaitingInstallPermission = false
        val uri = FileProvider.getUriForFile(from, "${from.packageName}.pdfs", ready.file)
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return try {
            from.startActivity(intent)
            true
        } catch (_: ActivityNotFoundException) {
            _state.value = UpdateState.Failed("This phone has no app installer available.")
            false
        }
    }

    /** Continues launching the installer automatically once the user returns from granting "Install unknown apps". */
    fun resumeInstallIfPermitted(from: Context): Boolean {
        if (!awaitingInstallPermission) return false
        if (_state.value !is UpdateState.Ready) {
            awaitingInstallPermission = false
            return false
        }
        if (!from.packageManager.canRequestPackageInstalls()) return false
        return install(from)
    }

    private suspend fun runCheck(quiet: Boolean) {
        if (!quiet) _state.value = UpdateState.Checking
        val result = withContext(Dispatchers.IO) { fetchRelease() }
        result.fold(
            onSuccess = { info ->
                prefs.edit { putLong("checkedAt", System.currentTimeMillis()) }
                _state.value = when {
                    info != null -> UpdateState.Available(info)
                    quiet -> UpdateState.Idle
                    else -> UpdateState.UpToDate
                }
            },
            onFailure = { error ->
                if (!quiet) _state.value = UpdateState.Failed(error.message ?: "Couldn’t check for updates right now.")
            },
        )
    }

    private fun fetchRelease(): Result<UpdateInfo?> {
        val feed = BuildConfig.UPDATE_FEED
        val allowLocal = BuildConfig.ALLOW_LOCAL_UPDATE_FEED
        if (!isAllowedUpdateUrl(feed, allowLocal)) {
            return Result.failure(IOException("Invalid update address."))
        }
        return try {
            val connection = URL(feed).openConnection() as HttpURLConnection
            try {
                connection.requestMethod = "GET"
                connection.connectTimeout = CONNECT_TIMEOUT_MS
                connection.readTimeout = READ_TIMEOUT_MS
                connection.setRequestProperty("User-Agent", "Unabridged/${BuildConfig.VERSION_NAME}")
                connection.setRequestProperty("Accept", "application/vnd.github+json")
                val code = connection.responseCode
                if (code == HttpURLConnection.HTTP_NOT_FOUND) return Result.success(null)
                if (code !in 200..299) return Result.failure(IOException("Couldn’t check for updates (HTTP $code)."))
                val body = connection.inputStream.bufferedReader().use { it.readText() }
                Result.success(parseRelease(body, BuildConfig.VERSION_NAME, allowLocal))
            } finally {
                connection.disconnect()
            }
        } catch (_: IOException) {
            Result.failure(IOException("Couldn’t reach GitHub. Check your connection and try again."))
        }
    }

    private fun downloadAndVerify(info: UpdateInfo): UpdateState {
        if (!isAllowedUpdateUrl(info.downloadUrl, BuildConfig.ALLOW_LOCAL_UPDATE_FEED)) {
            return UpdateState.Failed("Refused an insecure update download address.")
        }
        folder.mkdirs()
        val part = File(folder, "${info.assetName}.part")
        val target = File(folder, info.assetName)
        part.delete()
        target.delete()
        return try {
            val connection = URL(info.downloadUrl).openConnection() as HttpURLConnection
            try {
                connection.connectTimeout = CONNECT_TIMEOUT_MS
                connection.readTimeout = READ_TIMEOUT_MS
                connection.instanceFollowRedirects = true
                connection.setRequestProperty("User-Agent", "Unabridged/${BuildConfig.VERSION_NAME}")
                if (connection.responseCode !in 200..299) {
                    return UpdateState.Failed("Couldn’t download the update (HTTP ${connection.responseCode}).")
                }
                val total = connection.contentLengthLong
                if (total > MAX_APK_BYTES) return UpdateState.Failed("That update file is larger than expected.")
                val sha = MessageDigest.getInstance("SHA-256")
                var received = 0L
                val buffer = ByteArray(16 * 1024)
                connection.inputStream.use { input ->
                    part.outputStream().use { output ->
                        while (true) {
                            val n = input.read(buffer)
                            if (n < 0) break
                            received += n
                            if (received > MAX_APK_BYTES) {
                                return UpdateState.Failed("That update file is larger than expected.")
                            }
                            output.write(buffer, 0, n)
                            sha.update(buffer, 0, n)
                            if (total > 0) {
                                _state.value = UpdateState.Downloading(info, (received.toFloat() / total).coerceIn(0f, 1f))
                            }
                        }
                    }
                }
                if (info.sha256 != null) {
                    val actual = sha.digest().joinToString("") { "%02x".format(it) }
                    if (!actual.equals(info.sha256, ignoreCase = true)) {
                        part.delete()
                        return UpdateState.Failed("The downloaded update didn’t match its checksum.")
                    }
                }
                if (!matchesInstalledSignature(part)) {
                    part.delete()
                    return UpdateState.Failed("That update isn’t signed with the same key as this app.")
                }
                if (!part.renameTo(target)) {
                    part.copyTo(target, overwrite = true)
                    part.delete()
                }
                UpdateState.Ready(info, target)
            } finally {
                connection.disconnect()
            }
        } catch (_: IOException) {
            part.delete()
            UpdateState.Failed("Download stopped before finishing. Try again when your connection is steady.")
        }
    }

    /** Ensures the downloaded APK is signed by the exact same certificate as the installed app. */
    private fun matchesInstalledSignature(apk: File): Boolean {
        val installed = signingDigestsOfInstalled()
        val candidate = signingDigestsOfArchive(apk)
        return installed.isNotEmpty() && installed == candidate
    }

    private fun signingDigestsOfInstalled(): Set<String> = try {
        val pm = context.packageManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val flags = PackageManager.GET_SIGNING_CERTIFICATES
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getPackageInfo(context.packageName, PackageManager.PackageInfoFlags.of(flags.toLong()))
            } else {
                @Suppress("DEPRECATION")
                pm.getPackageInfo(context.packageName, flags)
            }
            info.signingInfo?.apkContentsSigners.orEmpty().mapTo(HashSet(), ::sha256Hex)
        } else {
            @Suppress("DEPRECATION")
            pm.getPackageInfo(context.packageName, PackageManager.GET_SIGNATURES)
                .signatures.orEmpty().mapTo(HashSet(), ::sha256Hex)
        }
    } catch (_: PackageManager.NameNotFoundException) {
        emptySet()
    }

    private fun signingDigestsOfArchive(apk: File): Set<String> {
        val pm = context.packageManager
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val flags = PackageManager.GET_SIGNING_CERTIFICATES
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getPackageArchiveInfo(apk.path, PackageManager.PackageInfoFlags.of(flags.toLong()))
            } else {
                @Suppress("DEPRECATION")
                pm.getPackageArchiveInfo(apk.path, flags)
            }
            if (info?.packageName != context.packageName) return emptySet()
            info.signingInfo?.apkContentsSigners.orEmpty().mapTo(HashSet(), ::sha256Hex)
        } else {
            @Suppress("DEPRECATION")
            val info = pm.getPackageArchiveInfo(apk.path, PackageManager.GET_SIGNATURES)
            if (info?.packageName != context.packageName) return emptySet()
            info.signatures.orEmpty().mapTo(HashSet(), ::sha256Hex)
        }
    }

    private fun sha256Hex(signature: android.content.pm.Signature): String =
        MessageDigest.getInstance("SHA-256").digest(signature.toByteArray()).joinToString("") { "%02x".format(it) }
}

private val releaseJson = Json { ignoreUnknownKeys = true }
private const val ANDROID_TAG_PREFIX = "android-v"

@Serializable
private data class GitHubRelease(
    @SerialName("tag_name") val tagName: String,
    val draft: Boolean = false,
    val prerelease: Boolean = false,
    val body: String? = null,
    val assets: List<GitHubAsset> = emptyList(),
)

@Serializable
private data class GitHubAsset(
    val name: String,
    @SerialName("browser_download_url") val downloadUrl: String,
    val digest: String? = null,
)

/** Matches desktop's `Unabridged-<version>-<platform>` release asset naming. */
fun androidAssetName(version: String): String = "Unabridged-$version-android-arm64.apk"

/** Whether the red badge on the Home/Library Account icon should appear for [state]. */
fun hasUpdateBadge(state: UpdateState, dismissedVersion: String?): Boolean = when (state) {
    is UpdateState.Available -> state.info.version != dismissedVersion
    is UpdateState.Ready -> state.info.version != dismissedVersion
    else -> false
}

/** Whether the dismissible update banner at the top of Settings should be shown for [state]. */
fun isUpdatePromoted(state: UpdateState, dismissedVersion: String?): Boolean = when (state) {
    is UpdateState.Downloading -> true
    else -> hasUpdateBadge(state, dismissedVersion)
}

/** Pulls the human-readable "what's new" lines from GitHub release notes, stopping before Install/Commits footers. */
fun extractUpdateHighlights(raw: String?): List<String> {
    if (raw.isNullOrBlank()) return emptyList()
    val lines = mutableListOf<String>()
    for (line in raw.lineSequence()) {
        val trimmed = line.trim()
        if (trimmed.startsWith("## ") || trimmed.startsWith("SHA-256:")) break
        if (trimmed.isEmpty() || trimmed.startsWith("#")) continue
        val cleaned = trimmed.removePrefix("- ").removePrefix("* ").replace("**", "").trim()
        if (cleaned.isNotEmpty()) lines += cleaned
    }
    return lines
}

/** Extracts the Android semver from an `android-v<version>` tag, ignoring desktop `v<version>` tags. */
fun androidTagVersion(tagName: String): String? {
    val trimmed = tagName.trim()
    if (!trimmed.startsWith(ANDROID_TAG_PREFIX, ignoreCase = true)) return null
    val version = trimmed.substring(ANDROID_TAG_PREFIX.length)
    return version.takeIf { parseSemver(it) != null }
}

/** Whether [candidate] is a strictly newer major.minor.patch version than [current]. */
fun isNewerVersion(candidate: String, current: String): Boolean {
    val next = parseSemver(candidate) ?: return false
    val held = parseSemver(current) ?: return false
    for (i in 0..2) {
        if (next[i] != held[i]) return next[i] > held[i]
    }
    return false
}

private fun parseSemver(raw: String): IntArray? {
    val core = raw.trim().removePrefix("v").removePrefix("V").substringBefore('-').substringBefore('+')
    val parts = core.split('.')
    if (parts.size !in 2..3) return null
    val major = parts[0].toIntOrNull() ?: return null
    val minor = parts[1].toIntOrNull() ?: return null
    val patch = if (parts.size == 3) parts[2].toIntOrNull() ?: return null else 0
    if (major < 0 || minor < 0 || patch < 0) return null
    return intArrayOf(major, minor, patch)
}

/** Accepts HTTPS everywhere, and http://127.0.0.1 / localhost only when [allowLocalHttp] is enabled in non-release builds. */
fun isAllowedUpdateUrl(raw: String, allowLocalHttp: Boolean): Boolean = try {
    val url = URL(raw)
    when (url.protocol.lowercase()) {
        "https" -> url.host.isNotBlank()
        "http" -> allowLocalHttp && (url.host == "127.0.0.1" || url.host.equals("localhost", ignoreCase = true))
        else -> false
    }
} catch (_: Exception) {
    false
}

/**
 * Parses either a GitHub Releases list (`/releases?per_page=20`) or a single release JSON object and returns the
 * newest published `android-v*` release with a matching Android APK. Desktop `v*` releases are ignored.
 */
fun parseRelease(body: String, currentVersion: String, allowLocalHttp: Boolean): UpdateInfo? {
    val trimmed = body.trimStart()
    val releases = try {
        if (trimmed.startsWith('[')) {
            releaseJson.decodeFromString<List<GitHubRelease>>(trimmed)
        } else {
            listOf(releaseJson.decodeFromString<GitHubRelease>(trimmed))
        }
    } catch (_: SerializationException) {
        return null
    }
    var best: UpdateInfo? = null
    for (release in releases) {
        val candidate = release.toUpdateInfo(currentVersion, allowLocalHttp) ?: continue
        if (best == null || isNewerVersion(candidate.version, best.version)) {
            best = candidate
        }
    }
    return best
}

private fun GitHubRelease.toUpdateInfo(currentVersion: String, allowLocalHttp: Boolean): UpdateInfo? {
    if (draft || prerelease) return null
    val version = androidTagVersion(tagName) ?: return null
    if (!isNewerVersion(version, currentVersion)) return null
    val expected = androidAssetName(version)
    val asset = assets.firstOrNull { it.name == expected }
        ?: assets.firstOrNull { it.name.endsWith("-android-arm64.apk", ignoreCase = true) }
        ?: assets.singleOrNull { it.name.endsWith(".apk", ignoreCase = true) }
        ?: return null
    if (!isAllowedUpdateUrl(asset.downloadUrl, allowLocalHttp)) return null
    val sha256 = asset.digest?.trim()?.takeIf { it.startsWith("sha256:", ignoreCase = true) }
        ?.substringAfter(':')
        ?.takeIf { it.length == 64 && it.all { c -> c in '0'..'9' || c in 'a'..'f' || c in 'A'..'F' } }
    return UpdateInfo(
        version = version,
        assetName = asset.name,
        downloadUrl = asset.downloadUrl,
        sha256 = sha256,
        notes = body?.trim()?.takeIf { it.isNotEmpty() },
    )
}
