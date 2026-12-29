package io.github.hkvk.unabridged

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings as AndroidSettings
import androidx.core.content.FileProvider
import androidx.core.content.edit
import androidx.core.content.pm.PackageInfoCompat
import androidx.core.net.toUri
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

private const val CHECK_EVERY_MS = 24 * 60 * 60_000L
private const val CONNECT_TIMEOUT_MS = 20_000
private const val READ_TIMEOUT_MS = 60_000
private const val MAX_APK_BYTES = 250L * 1024 * 1024
private const val MAX_FEED_BYTES = 2 * 1024 * 1024
private const val MAX_FEED_PAGES = 5
private const val MAX_REDIRECTS = 5
private const val UPDATES_DIR = "updates"
private const val LOCAL_APK_NAME = "update.apk"
private const val LOCAL_PART_NAME = "update.apk.part"

private val ALLOWED_GITHUB_HOSTS = setOf(
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
)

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
    data class Downloading(val info: UpdateInfo, val progress: Float?, val verifying: Boolean = false) : UpdateState
    data class Ready(val info: UpdateInfo, val file: File) : UpdateState
    data class Failed(val message: String, val info: UpdateInfo? = null) : UpdateState
}

/**
 * Checks GitHub Releases for a newer Android APK (`android-v*`), downloads and verifies it, and hands it to Android's
 * installer. In release builds, only HTTPS GitHub release URLs are accepted, and every APK's signing certificate and
 * versionCode are verified against the installed app before install.
 */
class AppUpdate(private val context: Context, private val scope: CoroutineScope) {
    private val prefs = context.getSharedPreferences("updates", Context.MODE_PRIVATE)
    private val folder = File(context.cacheDir, UPDATES_DIR)
    private val work = Mutex()
    private val initialized = CompletableDeferred<Unit>()
    private val _state = MutableStateFlow<UpdateState>(UpdateState.Idle)
    val state: StateFlow<UpdateState> = _state.asStateFlow()

    private val _dismissedVersion = MutableStateFlow(prefs.getString("dismissedVersion", null))
    val dismissedVersion: StateFlow<String?> = _dismissedVersion.asStateFlow()

    val hasUpdate: Boolean
        get() = hasUpdateBadge(_state.value, _dismissedVersion.value)

    init {
        scope.launch(Dispatchers.IO) {
            try {
                work.withLock {
                    val restored = restorePendingUpdate()
                    if (restored != null) {
                        _state.value = restored
                        return@withLock
                    }
                    folder.deleteRecursively()
                    clearPendingPrefs()
                    val lastCheck = prefs.getLong("checkedAt", 0L)
                    val isLocalFeed = BuildConfig.ALLOW_LOCAL_UPDATE_FEED && BuildConfig.UPDATE_FEED.startsWith("http://")
                    if (isLocalFeed || System.currentTimeMillis() - lastCheck >= CHECK_EVERY_MS) {
                        runCheckLocked(quiet = true)
                    }
                }
            } finally {
                initialized.complete(Unit)
            }
        }
    }

    /** Manual check from Settings → About. */
    fun checkNow() {
        val current = _state.value
        if (current is UpdateState.Checking || current is UpdateState.Downloading) return
        scope.launch {
            work.withLock {
                val now = _state.value
                if (now is UpdateState.Checking || now is UpdateState.Downloading) return@withLock
                runCheckLocked(quiet = false)
            }
        }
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

    /** Downloads and verifies the discovered update APK (also supports 1-tap retry from [UpdateState.Failed]). */
    fun download(retry: UpdateInfo? = null) {
        val info = retry
            ?: (_state.value as? UpdateState.Available)?.info
            ?: (_state.value as? UpdateState.Failed)?.info
            ?: return
        scope.launch {
            work.withLock {
                if (_state.value is UpdateState.Downloading) return@withLock
                if (_dismissedVersion.value == info.version) {
                    prefs.edit { remove("dismissedVersion") }
                    _dismissedVersion.value = null
                }
                _state.value = UpdateState.Downloading(info, progress = null)
                val result = withContext(Dispatchers.IO) { downloadAndVerify(info) }
                _state.value = result
                if (result is UpdateState.Ready) savePendingUpdate(info) else clearPendingPrefs()
            }
        }
    }

    /**
     * Hands the verified APK to Android's package installer. Returns false if the user first needs to enable
     * "Install unknown apps" for Unabridged in system settings (which this method opens).
     */
    fun install(from: Context): Boolean {
        val ready = _state.value as? UpdateState.Ready ?: return false
        if (!ready.file.exists()) {
            clearPendingPrefs()
            _state.value = UpdateState.Failed("The downloaded update was removed. Check again to download it.", ready.info)
            return false
        }
        if (!from.packageManager.canRequestPackageInstalls()) {
            prefs.edit { putBoolean("awaitingInstallPermission", true) }
            val allow = Intent(AndroidSettings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, "package:${from.packageName}".toUri())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                from.startActivity(allow)
            } catch (_: ActivityNotFoundException) {
                prefs.edit { putBoolean("awaitingInstallPermission", false) }
                _state.value = UpdateState.Failed("Allow installing updates from Unabridged in your phone’s settings.", ready.info)
            }
            return false
        }
        prefs.edit { putBoolean("awaitingInstallPermission", false) }
        val uri = FileProvider.getUriForFile(from, "${from.packageName}.pdfs", ready.file)
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return try {
            from.startActivity(intent)
            true
        } catch (_: ActivityNotFoundException) {
            _state.value = UpdateState.Failed("This phone has no app installer available.", ready.info)
            false
        }
    }

    /**
     * Continues launching the installer automatically once the user returns from granting "Install unknown apps",
     * waiting for initial pending-APK restoration after an Android 11+ process kill before checking or clearing state.
     */
    fun resumeInstallIfPermitted(from: Context) {
        if (!prefs.getBoolean("awaitingInstallPermission", false)) return
        scope.launch {
            initialized.await()
            if (!prefs.getBoolean("awaitingInstallPermission", false)) return@launch
            prefs.edit { putBoolean("awaitingInstallPermission", false) }
            if (_state.value !is UpdateState.Ready) return@launch
            if (!from.packageManager.canRequestPackageInstalls()) return@launch
            install(from)
        }
    }

    private fun savePendingUpdate(info: UpdateInfo) {
        prefs.edit {
            putString("pendingVersion", info.version)
            putString("pendingAsset", info.assetName)
            putString("pendingUrl", info.downloadUrl)
            putString("pendingNotes", info.notes)
        }
    }

    private fun clearPendingPrefs() {
        prefs.edit {
            remove("pendingVersion")
            remove("pendingAsset")
            remove("pendingUrl")
            remove("pendingNotes")
            putBoolean("awaitingInstallPermission", false)
        }
    }

    /**
     * Restores a verified APK that survived an Android 11+ process kill during "Install unknown apps" grant.
     * Re-verifies signature and versionCode before surfacing [UpdateState.Ready].
     */
    private fun restorePendingUpdate(): UpdateState.Ready? {
        val version = prefs.getString("pendingVersion", null) ?: return null
        if (!isNewerVersion(version, BuildConfig.VERSION_NAME)) return null
        val file = File(folder, LOCAL_APK_NAME)
        if (!file.isFile) return null
        if (!verifyDownloadedArchive(file)) return null
        val info = UpdateInfo(
            version = version,
            assetName = prefs.getString("pendingAsset", null)
                ?: androidAssetName(version, androidAssetArch(Build.SUPPORTED_ABIS) ?: "arm64"),
            downloadUrl = prefs.getString("pendingUrl", null).orEmpty(),
            notes = prefs.getString("pendingNotes", null),
        )
        return UpdateState.Ready(info, file)
    }

    private suspend fun runCheckLocked(quiet: Boolean) {
        if (quiet && _state.value != UpdateState.Idle) return
        if (!quiet) _state.value = UpdateState.Checking
        val result = withContext(Dispatchers.IO) { fetchRelease() }
        if (quiet && _state.value != UpdateState.Idle) return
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
        val allowLocal = BuildConfig.ALLOW_LOCAL_UPDATE_FEED
        var nextUrl: String? = BuildConfig.UPDATE_FEED
        var best: UpdateInfo? = null
        var pages = 0
        while (nextUrl != null && pages < MAX_FEED_PAGES) {
            val url = nextUrl
            if (!isAllowedUpdateUrl(url, allowLocal)) {
                return Result.failure(IOException("Invalid update address."))
            }
            pages++
            val pageResult = fetchPage(url, allowLocal)
            if (pageResult.isFailure) return Result.failure(pageResult.exceptionOrNull()!!)
            val (body, nextLink) = pageResult.getOrNull() ?: return Result.success(best)
            val candidate = parseRelease(body, BuildConfig.VERSION_NAME, allowLocal, Build.SUPPORTED_ABIS)
            if (candidate != null && (best == null || isNewerVersion(candidate.version, best.version))) {
                best = candidate
            }
            // GitHub returns releases newest-first; once we find an Android release on a page, stop paging.
            if (best != null || body.trimStart().startsWith('{')) break
            nextUrl = nextLink
        }
        return Result.success(best)
    }

    private fun fetchPage(feedUrl: String, allowLocal: Boolean): Result<Pair<String, String?>?> = try {
        val connection = openValidatedConnection(feedUrl, allowLocal, accept = "application/vnd.github+json")
        try {
            val code = connection.responseCode
            if (code == HttpURLConnection.HTTP_NOT_FOUND) return Result.success(null)
            if (code !in 200..299) return Result.failure(IOException("Couldn’t check for updates (HTTP $code)."))
            val body = readBoundedUtf8(connection, MAX_FEED_BYTES)
            val nextLink = parseNextLink(connection.getHeaderField("Link"))
            Result.success(body to nextLink)
        } finally {
            connection.disconnect()
        }
    } catch (_: IOException) {
        Result.failure(IOException("Couldn’t reach GitHub. Check your connection and try again."))
    }

    private fun downloadAndVerify(info: UpdateInfo): UpdateState {
        val allowLocal = BuildConfig.ALLOW_LOCAL_UPDATE_FEED
        if (!isAllowedUpdateUrl(info.downloadUrl, allowLocal)) {
            return UpdateState.Failed("Refused an insecure update download address.", info)
        }
        folder.mkdirs()
        val part = File(folder, LOCAL_PART_NAME)
        val target = File(folder, LOCAL_APK_NAME)
        part.delete()
        target.delete()
        var succeeded = false
        return try {
            val connection = openValidatedConnection(info.downloadUrl, allowLocal)
            try {
                if (connection.responseCode !in 200..299) {
                    return UpdateState.Failed("Couldn’t download the update (HTTP ${connection.responseCode}).", info)
                }
                val total = connection.contentLengthLong
                if (total > MAX_APK_BYTES) return UpdateState.Failed("That update file is larger than expected.", info)
                val sha = MessageDigest.getInstance("SHA-256")
                var received = 0L
                var lastPct = -1
                val buffer = ByteArray(16 * 1024)
                connection.inputStream.use { input ->
                    part.outputStream().use { output ->
                        while (true) {
                            val n = input.read(buffer)
                            if (n < 0) break
                            received += n
                            if (received > MAX_APK_BYTES) {
                                return UpdateState.Failed("That update file is larger than expected.", info)
                            }
                            output.write(buffer, 0, n)
                            sha.update(buffer, 0, n)
                            if (total > 0) {
                                val pct = ((received * 100) / total).toInt().coerceIn(0, 100)
                                if (pct != lastPct) {
                                    lastPct = pct
                                    _state.value = UpdateState.Downloading(info, pct / 100f)
                                }
                            }
                        }
                    }
                }
                _state.value = UpdateState.Downloading(info, progress = if (total > 0) 1f else null, verifying = true)
                if (info.sha256 != null) {
                    val actual = sha.digest().joinToString("") { "%02x".format(it) }
                    if (!actual.equals(info.sha256, ignoreCase = true)) {
                        return UpdateState.Failed("The downloaded update didn’t match its checksum.", info)
                    }
                }
                if (!verifyDownloadedArchive(part)) {
                    return UpdateState.Failed("That update isn’t signed with the same key or isn’t a newer build.", info)
                }
                if (!part.renameTo(target)) {
                    part.copyTo(target, overwrite = true)
                    part.delete()
                }
                succeeded = true
                UpdateState.Ready(info, target)
            } finally {
                connection.disconnect()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: IOException) {
            UpdateState.Failed("Download stopped before finishing. Try again when your connection is steady.", info)
        } catch (_: Exception) {
            UpdateState.Failed("Couldn’t finish the update. Please try again.", info)
        } finally {
            if (!succeeded) {
                part.delete()
                target.delete()
            }
        }
    }

    /** Follows redirects manually up to [MAX_REDIRECTS], validating every hop against [isAllowedUpdateUrl]. */
    private fun openValidatedConnection(startUrl: String, allowLocal: Boolean, accept: String? = null): HttpURLConnection {
        var current = startUrl
        repeat(MAX_REDIRECTS + 1) { hop ->
            if (!isAllowedUpdateUrl(current, allowLocal)) {
                throw IOException("Disallowed update URL")
            }
            val conn = (URL(current).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = CONNECT_TIMEOUT_MS
                readTimeout = READ_TIMEOUT_MS
                instanceFollowRedirects = false
                setRequestProperty("User-Agent", "Unabridged/${BuildConfig.VERSION_NAME}")
                if (accept != null) setRequestProperty("Accept", accept)
            }
            val code = conn.responseCode
            if (code in 301..303 || code == 307 || code == 308) {
                val location = conn.getHeaderField("Location")
                conn.disconnect()
                if (location.isNullOrBlank() || hop == MAX_REDIRECTS) throw IOException("Too many redirects")
                current = URL(URL(current), location).toString()
            } else {
                return conn
            }
        }
        throw IOException("Too many redirects")
    }

    private fun readBoundedUtf8(connection: HttpURLConnection, maxBytes: Int): String {
        val out = ByteArrayOutputStream()
        val buf = ByteArray(8 * 1024)
        var total = 0
        connection.inputStream.use { input ->
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                total += n
                if (total > maxBytes) throw IOException("Update feed too large")
                out.write(buf, 0, n)
            }
        }
        return out.toString(Charsets.UTF_8.name())
    }

    /** Verifies package name, monotonic versionCode, and signing certificate lineage against the installed app. */
    private fun verifyDownloadedArchive(apk: File): Boolean {
        val installedInfo = installedPackageInfo() ?: return false
        val candidateInfo = archivePackageInfo(apk) ?: return false
        if (candidateInfo.packageName != context.packageName) return false
        if (PackageInfoCompat.getLongVersionCode(candidateInfo) <= PackageInfoCompat.getLongVersionCode(installedInfo)) {
            return false
        }
        val installed = signingDigestsOf(installedInfo, includeHistory = false)
        if (installed.isEmpty()) return false
        val candidateCurrent = signingDigestsOf(candidateInfo, includeHistory = false)
        if (installed == candidateCurrent) return true
        // Support APK Signature Scheme v3 single-signer key rotation lineage.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val signing = candidateInfo.signingInfo
            if (signing != null && !signing.hasMultipleSigners()) {
                val history = signing.signingCertificateHistory.orEmpty().mapTo(HashSet(), ::sha256Hex)
                if (history.containsAll(installed)) return true
            }
        }
        return false
    }

    @Suppress("DEPRECATION")
    private fun installedPackageInfo(): PackageInfo? = try {
        val pm = context.packageManager
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            PackageManager.GET_SIGNING_CERTIFICATES or PackageManager.GET_SIGNATURES
        } else {
            PackageManager.GET_SIGNATURES
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            pm.getPackageInfo(context.packageName, PackageManager.PackageInfoFlags.of(flags.toLong()))
        } else {
            pm.getPackageInfo(context.packageName, flags)
        }
    } catch (_: PackageManager.NameNotFoundException) {
        null
    }

    @Suppress("DEPRECATION")
    private fun archivePackageInfo(apk: File): PackageInfo? {
        val pm = context.packageManager
        // Include GET_SIGNATURES alongside GET_SIGNING_CERTIFICATES to work around AOSP #159537841/#243324820 on API 28-32.
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            PackageManager.GET_SIGNING_CERTIFICATES or PackageManager.GET_SIGNATURES
        } else {
            PackageManager.GET_SIGNATURES
        }
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            pm.getPackageArchiveInfo(apk.path, PackageManager.PackageInfoFlags.of(flags.toLong()))
        } else {
            pm.getPackageArchiveInfo(apk.path, flags)
        }
    }

    @Suppress("DEPRECATION")
    private fun signingDigestsOf(info: PackageInfo, includeHistory: Boolean): Set<String> {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val signing = info.signingInfo
            if (signing != null) {
                val signers = if (includeHistory) signing.signingCertificateHistory else signing.apkContentsSigners
                val digests = signers.orEmpty().mapTo(HashSet(), ::sha256Hex)
                if (digests.isNotEmpty()) return digests
            }
        }
        return info.signatures.orEmpty().mapTo(HashSet(), ::sha256Hex)
    }

    private fun sha256Hex(signature: android.content.pm.Signature): String =
        MessageDigest.getInstance("SHA-256").digest(signature.toByteArray()).joinToString("") { "%02x".format(it) }
}

private val releaseJson = Json { ignoreUnknownKeys = true }
private const val ANDROID_TAG_PREFIX = "android-v"
private val NEXT_LINK = Regex("""<([^>]+)>;\s*rel="next"""")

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

/** Maps Android's preferred `Build.SUPPORTED_ABIS` order to our release asset arch name, or null if unsupported. */
fun androidAssetArch(supportedAbis: Array<String>): String? {
    for (abi in supportedAbis) {
        when (abi.lowercase()) {
            "arm64-v8a" -> return "arm64"
            "armeabi-v7a" -> return "armv7"
        }
    }
    return null
}

/** Matches desktop's `Unabridged-<version>-<platform>` release asset naming. */
fun androidAssetName(version: String, arch: String = "arm64"): String = "Unabridged-$version-android-$arch.apk"

/** Extracts the `rel="next"` URL from a GitHub `Link` response header, if present. */
fun parseNextLink(header: String?): String? = header?.let { NEXT_LINK.find(it)?.groupValues?.getOrNull(1) }

/** Whether the red badge on the Home/Library Account icon should appear for [state]. */
fun hasUpdateBadge(state: UpdateState, dismissedVersion: String?): Boolean = when (state) {
    is UpdateState.Available -> state.info.version != dismissedVersion
    is UpdateState.Ready -> state.info.version != dismissedVersion
    else -> false
}

/** Whether the dismissible update banner at the top of Settings should be shown for [state]. */
fun isUpdatePromoted(state: UpdateState, dismissedVersion: String?): Boolean = when (state) {
    is UpdateState.Downloading -> true
    is UpdateState.Failed -> state.info != null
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
    if (version.startsWith("v", ignoreCase = true)) return null
    return version.takeIf { parseSemver(it) != null }
}

/** Whether [candidate] is a strictly newer major.minor.patch (with prerelease precedence) than [current]. */
fun isNewerVersion(candidate: String, current: String): Boolean {
    val next = parseSemver(candidate) ?: return false
    val held = parseSemver(current) ?: return false
    for (i in 0..2) {
        if (next.core[i] != held.core[i]) return next.core[i] > held.core[i]
    }
    // Equal core: stable release (prerelease == null) beats any prerelease of the same version.
    return when {
        next.prerelease == null && held.prerelease != null -> true
        next.prerelease != null && held.prerelease == null -> false
        next.prerelease != null && held.prerelease != null -> next.prerelease > held.prerelease
        else -> false
    }
}

private data class Semver(val core: IntArray, val prerelease: String?)

private fun parseSemver(raw: String): Semver? {
    val stripped = raw.trim().removePrefix("v").removePrefix("V").substringBefore('+')
    val coreText = stripped.substringBefore('-')
    val prerelease = if ('-' in stripped) stripped.substringAfter('-').takeIf { it.isNotEmpty() } else null
    val parts = coreText.split('.')
    if (parts.size !in 2..3) return null
    val major = parts[0].toIntOrNull() ?: return null
    val minor = parts[1].toIntOrNull() ?: return null
    val patch = if (parts.size == 3) parts[2].toIntOrNull() ?: return null else 0
    if (major < 0 || minor < 0 || patch < 0) return null
    return Semver(intArrayOf(major, minor, patch), prerelease)
}

/**
 * Accepts HTTPS GitHub release hosts in production, and additionally `http://127.0.0.1` / `localhost` when
 * [allowLocalHttp] is enabled in non-release builds.
 */
fun isAllowedUpdateUrl(raw: String, allowLocalHttp: Boolean): Boolean = try {
    val url = URL(raw)
    val host = url.host.lowercase()
    when (url.protocol.lowercase()) {
        "https" -> host in ALLOWED_GITHUB_HOSTS || (allowLocalHttp && host.isNotBlank())
        "http" -> allowLocalHttp && (host == "127.0.0.1" || host == "localhost")
        else -> false
    }
} catch (_: Exception) {
    false
}

/**
 * Parses either a GitHub Releases list (`/releases?per_page=100`) or a single release JSON object and returns the
 * newest published `android-v*` release with a matching Android APK for [supportedAbis]. Desktop `v*` releases are ignored.
 */
fun parseRelease(
    body: String,
    currentVersion: String,
    allowLocalHttp: Boolean,
    supportedAbis: Array<String> = arrayOf("arm64-v8a"),
): UpdateInfo? {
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
        val candidate = release.toUpdateInfo(currentVersion, allowLocalHttp, supportedAbis) ?: continue
        if (best == null || isNewerVersion(candidate.version, best.version)) {
            best = candidate
        }
    }
    return best
}

private val ARCH_SPECIFIC_APK = Regex("""-(arm64|arm64-v8a|armv7|armeabi-v7a|arm32|x86|x86_64)\.apk$""", RegexOption.IGNORE_CASE)

private fun GitHubRelease.toUpdateInfo(
    currentVersion: String,
    allowLocalHttp: Boolean,
    supportedAbis: Array<String>,
): UpdateInfo? {
    if (draft || prerelease) return null
    val version = androidTagVersion(tagName) ?: return null
    if (!isNewerVersion(version, currentVersion)) return null
    val arch = androidAssetArch(supportedAbis) ?: return null
    val expected = androidAssetName(version, arch)
    val universal = "Unabridged-$version-android.apk"
    val asset = assets.firstOrNull { it.name == expected }
        ?: assets.firstOrNull { it.name.endsWith("-android-$arch.apk", ignoreCase = true) }
        ?: assets.firstOrNull { it.name.equals(universal, ignoreCase = true) }
        ?: assets.singleOrNull { it.name.endsWith(".apk", ignoreCase = true) && !ARCH_SPECIFIC_APK.containsMatchIn(it.name) }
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
