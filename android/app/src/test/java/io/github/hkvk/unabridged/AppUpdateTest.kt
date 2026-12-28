package io.github.hkvk.unabridged

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AppUpdateTest {
    @Test
    fun `only strictly newer versions count`() {
        assertTrue(isNewerVersion("0.1.1", "0.1.0"))
        assertTrue(isNewerVersion("v0.10.0", "0.9.9"))
        assertTrue(isNewerVersion("1.0.0", "0.9.9"))
        assertFalse(isNewerVersion("0.1.0", "0.1.0"))
        assertFalse(isNewerVersion("0.0.9", "0.1.0"))
        assertFalse(isNewerVersion("garbage", "0.1.0"))
    }

    @Test
    fun `parses matching android release asset and sha256 digest`() {
        val sha = "a".repeat(64)
        val json = """
            {
              "tag_name": "v0.6.0",
              "body": "Faster read along.",
              "assets": [
                {
                  "name": "Unabridged-0.6.0-windows-x64-setup.exe",
                  "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/v0.6.0/Unabridged-0.6.0-windows-x64-setup.exe"
                },
                {
                  "name": "Unabridged-0.6.0-android-arm64.apk",
                  "browser_download_url": "https://github.com/hk-vk/unabridged/releases/download/v0.6.0/Unabridged-0.6.0-android-arm64.apk",
                  "digest": "sha256:$sha"
                }
              ]
            }
        """.trimIndent()
        val info = parseRelease(json, currentVersion = "0.5.2", allowLocalHttp = false)
        assertNotNull(info)
        assertEquals("0.6.0", info!!.version)
        assertEquals(androidAssetName("0.6.0"), info.assetName)
        assertEquals(sha, info.sha256)
        assertEquals("Faster read along.", info.notes)
    }

    @Test
    fun `ignores releases without an android apk or older than current`() {
        val noApk = """{"tag_name":"v0.6.0","assets":[{"name":"Unabridged-0.6.0.zip","browser_download_url":"https://example.com/a.zip"}]}"""
        assertNull(parseRelease(noApk, "0.5.0", allowLocalHttp = false))

        val same = """{"tag_name":"v0.5.0","assets":[{"name":"Unabridged-0.5.0-android-arm64.apk","browser_download_url":"https://example.com/a.apk"}]}"""
        assertNull(parseRelease(same, "0.5.0", allowLocalHttp = false))
    }

    @Test
    fun `rejects cleartext http except localhost when local rehearsal is allowed`() {
        assertTrue(isAllowedUpdateUrl("https://api.github.com/repos/hk-vk/unabridged/releases/latest", allowLocalHttp = false))
        assertFalse(isAllowedUpdateUrl("http://127.0.0.1:8787/latest.json", allowLocalHttp = false))
        assertTrue(isAllowedUpdateUrl("http://127.0.0.1:8787/latest.json", allowLocalHttp = true))
        assertFalse(isAllowedUpdateUrl("http://example.com/app.apk", allowLocalHttp = true))
    }
}
