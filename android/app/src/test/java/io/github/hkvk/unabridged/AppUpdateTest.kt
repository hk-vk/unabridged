package io.github.hkvk.unabridged

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AppUpdateTest {
    @Test
    fun `only strictly newer versions count including prerelease precedence`() {
        assertTrue(isNewerVersion("0.1.1", "0.1.0"))
        assertTrue(isNewerVersion("v0.10.0", "0.9.9"))
        assertTrue(isNewerVersion("1.0.0", "0.9.9"))
        assertTrue(isNewerVersion("0.2.0", "0.2.0-rc.1"))
        assertFalse(isNewerVersion("0.2.0-rc.1", "0.2.0"))
        assertFalse(isNewerVersion("0.1.0", "0.1.0"))
        assertFalse(isNewerVersion("0.0.9", "0.1.0"))
        assertFalse(isNewerVersion("garbage", "0.1.0"))
    }

    @Test
    fun `android tags are kept separate from desktop tags`() {
        assertEquals("0.1.1", androidTagVersion("android-v0.1.1"))
        assertEquals("1.2.0", androidTagVersion("ANDROID-V1.2.0"))
        assertNull(androidTagVersion("android-vv0.1.1"))
        assertNull(androidTagVersion("v0.5.3"))
        assertNull(androidTagVersion("0.5.3"))
        assertNull(androidTagVersion("android-v"))
    }

    @Test
    fun `picks newest published android release from mixed desktop and android list`() {
        val sha = "a".repeat(64)
        val json = """
            [
              {
                "tag_name": "v0.6.0",
                "body": "Desktop release.",
                "assets": [
                  {
                    "name": "Unabridged-0.6.0-windows-x64-setup.exe",
                    "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/v0.6.0/Unabridged-0.6.0-windows-x64-setup.exe"
                  }
                ]
              },
              {
                "tag_name": "android-v0.2.0",
                "prerelease": true,
                "assets": [
                  {
                    "name": "Unabridged-0.2.0-android-arm64.apk",
                    "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/android-v0.2.0/Unabridged-0.2.0-android-arm64.apk"
                  }
                ]
              },
              {
                "tag_name": "android-v0.1.1",
                "body": "Faster read along.",
                "assets": [
                  {
                    "name": "Unabridged-0.1.1-android-arm64.apk",
                    "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/android-v0.1.1/Unabridged-0.1.1-android-arm64.apk",
                    "digest": "sha256:$sha"
                  }
                ]
              },
              {
                "tag_name": "android-v0.1.2",
                "body": "Even newer.",
                "assets": [
                  {
                    "name": "Unabridged-0.1.2-android-arm64.apk",
                    "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/android-v0.1.2/Unabridged-0.1.2-android-arm64.apk",
                    "digest": "sha256:$sha"
                  }
                ]
              }
            ]
        """.trimIndent()
        val info = parseRelease(json, currentVersion = "0.1.0", allowLocalHttp = false)
        assertNotNull(info)
        assertEquals("0.1.2", info!!.version)
        assertEquals(androidAssetName("0.1.2"), info.assetName)
        assertEquals(sha, info.sha256)
        assertEquals("Even newer.", info.notes)
    }

    @Test
    fun `ignores desktop releases, drafts, missing apks, and same or older versions`() {
        val desktopWithApk = """{"tag_name":"v0.6.0","assets":[{"name":"Unabridged-0.6.0-android-arm64.apk","browser_download_url":"https://github.com/a.apk"}]}"""
        assertNull(parseRelease(desktopWithApk, "0.1.0", allowLocalHttp = false))

        val draft = """{"tag_name":"android-v0.1.2","draft":true,"assets":[{"name":"Unabridged-0.1.2-android-arm64.apk","browser_download_url":"https://github.com/a.apk"}]}"""
        assertNull(parseRelease(draft, "0.1.0", allowLocalHttp = false))

        val noApk = """{"tag_name":"android-v0.1.2","assets":[{"name":"Unabridged-0.1.2.zip","browser_download_url":"https://github.com/a.zip"}]}"""
        assertNull(parseRelease(noApk, "0.1.0", allowLocalHttp = false))

        val same = """{"tag_name":"android-v0.1.0","assets":[{"name":"Unabridged-0.1.0-android-arm64.apk","browser_download_url":"https://github.com/a.apk"}]}"""
        assertNull(parseRelease(same, "0.1.0", allowLocalHttp = false))
    }

    @Test
    fun `dismissing a version hides its badge and top banner until a newer version arrives`() {
        val v1 = UpdateInfo("0.1.1", androidAssetName("0.1.1"), "https://github.com/a.apk")
        val available = UpdateState.Available(v1)
        assertTrue(hasUpdateBadge(available, dismissedVersion = null))
        assertTrue(isUpdatePromoted(available, dismissedVersion = null))

        assertFalse(hasUpdateBadge(available, dismissedVersion = "0.1.1"))
        assertFalse(isUpdatePromoted(available, dismissedVersion = "0.1.1"))

        val newer = UpdateState.Available(UpdateInfo("0.1.2", androidAssetName("0.1.2"), "https://github.com/b.apk"))
        assertTrue(hasUpdateBadge(newer, dismissedVersion = "0.1.1"))
        assertTrue(isUpdatePromoted(newer, dismissedVersion = "0.1.1"))

        val downloading = UpdateState.Downloading(v1, 0.4f)
        assertFalse(hasUpdateBadge(downloading, dismissedVersion = "0.1.1"))
        assertTrue(isUpdatePromoted(downloading, dismissedVersion = "0.1.1"))

        val failedWithInfo = UpdateState.Failed("Network lost", v1)
        assertTrue(isUpdatePromoted(failedWithInfo, dismissedVersion = "0.1.1"))
        assertFalse(isUpdatePromoted(UpdateState.Failed("Offline"), dismissedVersion = null))

        val ready = UpdateState.Ready(v1, File("a.apk"))
        assertTrue(hasUpdateBadge(ready, dismissedVersion = null))
        assertFalse(hasUpdateBadge(ready, dismissedVersion = "0.1.1"))
    }

    @Test
    fun `extractUpdateHighlights keeps user-facing notes and drops install and commit footers`() {
        val raw = """
            - **Faster Read Along.** Uses far less memory.
            - **Search filters.** Hides podcasts by default.

            ## Install on Android

            Download the APK below.

            SHA-256: `abc`
        """.trimIndent()
        assertEquals(
            listOf(
                "Faster Read Along. Uses far less memory.",
                "Search filters. Hides podcasts by default.",
            ),
            extractUpdateHighlights(raw),
        )
    }

    @Test
    fun `parseNextLink extracts rel next url from github Link header`() {
        val header = """<https://api.github.com/repos/hk-vk/unabridged/releases?per_page=100&page=2>; rel="next", <https://api.github.com/repos/hk-vk/unabridged/releases?per_page=100&page=4>; rel="last""""
        assertEquals("https://api.github.com/repos/hk-vk/unabridged/releases?per_page=100&page=2", parseNextLink(header))
        assertNull(parseNextLink("""<https://api.github.com/repos/hk-vk/unabridged/releases?page=1>; rel="prev""""))
        assertNull(parseNextLink(null))
    }

    @Test
    fun `restricts production urls to github release hosts and allows localhost only in local rehearsal`() {
        assertTrue(isAllowedUpdateUrl("https://api.github.com/repos/hk-vk/unabridged/releases?per_page=100", allowLocalHttp = false))
        assertTrue(isAllowedUpdateUrl("https://objects.githubusercontent.com/release/app.apk", allowLocalHttp = false))
        assertTrue(isAllowedUpdateUrl("https://release-assets.githubusercontent.com/github-production-release-asset/app.apk", allowLocalHttp = false))
        assertFalse(isAllowedUpdateUrl("https://github.com.evil.com/app.apk", allowLocalHttp = false))
        assertFalse(isAllowedUpdateUrl("https://evilgithub.com/app.apk", allowLocalHttp = false))
        assertFalse(isAllowedUpdateUrl("https://evil.example.com/app.apk", allowLocalHttp = false))
        assertFalse(isAllowedUpdateUrl("http://127.0.0.1:8787/latest.json", allowLocalHttp = false))
        assertTrue(isAllowedUpdateUrl("http://127.0.0.1:8787/latest.json", allowLocalHttp = true))
        assertFalse(isAllowedUpdateUrl("http://localhost.evil.com/app.apk", allowLocalHttp = true))
        assertFalse(isAllowedUpdateUrl("http://example.com/app.apk", allowLocalHttp = true))
    }

    @Test
    fun `rejects off-host apk urls in production and ignores malformed sha256 digests`() {
        val offHost = """{"tag_name":"android-v0.1.2","assets":[{"name":"Unabridged-0.1.2-android-arm64.apk","browser_download_url":"https://evil.example.com/a.apk"}]}"""
        assertNull(parseRelease(offHost, "0.1.0", allowLocalHttp = false))

        val badDigest = """{"tag_name":"android-v0.1.2","assets":[{"name":"Unabridged-0.1.2-android-arm64.apk","browser_download_url":"https://github.com/a.apk","digest":"sha256:not-hex"}]}"""
        val parsed = parseRelease(badDigest, "0.1.0", allowLocalHttp = false)
        assertNotNull(parsed)
        assertNull(parsed!!.sha256)
    }

    @Test
    fun `picks the matching arm64 or armv7 apk for the phone abi and never offers the wrong abi`() {
        val multiAbi = """
            {
              "tag_name": "android-v0.1.2",
              "assets": [
                {
                  "name": "Unabridged-0.1.2-android-arm64.apk",
                  "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/android-v0.1.2/Unabridged-0.1.2-android-arm64.apk"
                },
                {
                  "name": "Unabridged-0.1.2-android-armv7.apk",
                  "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/android-v0.1.2/Unabridged-0.1.2-android-armv7.apk"
                }
              ]
            }
        """.trimIndent()

        val phone64 = parseRelease(multiAbi, "0.1.0", allowLocalHttp = false, supportedAbis = arrayOf("arm64-v8a", "armeabi-v7a"))
        assertEquals("Unabridged-0.1.2-android-arm64.apk", phone64?.assetName)

        val phone32 = parseRelease(multiAbi, "0.1.0", allowLocalHttp = false, supportedAbis = arrayOf("armeabi-v7a", "armeabi"))
        assertEquals("Unabridged-0.1.2-android-armv7.apk", phone32?.assetName)

        val x86Only = parseRelease(multiAbi, "0.1.0", allowLocalHttp = false, supportedAbis = arrayOf("x86_64", "x86"))
        assertNull(x86Only)

        // A 32-bit phone must never be offered an arm64-only release.
        val arm64Only = """{"tag_name":"android-v0.1.2","assets":[{"name":"Unabridged-0.1.2-android-arm64.apk","browser_download_url":"https://github.com/a.apk"}]}"""
        assertNull(parseRelease(arm64Only, "0.1.0", allowLocalHttp = false, supportedAbis = arrayOf("armeabi-v7a")))

        // A generic local preview APK still works for local rehearsal feeds.
        val localGeneric = """{"tag_name":"android-v0.1.2","assets":[{"name":"app-preview.apk","browser_download_url":"http://127.0.0.1:8787/app-preview.apk"}]}"""
        assertEquals("app-preview.apk", parseRelease(localGeneric, "0.1.0", allowLocalHttp = true, supportedAbis = arrayOf("armeabi-v7a"))?.assetName)
    }
}
