package io.github.hkvk.unabridged.readalong.engine

import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LanguagePacksTest {
    private val pack = SpokenLanguage.Malayalam.models.single()

    private fun choice(model: SpeechModel, state: ModelState = ModelState.Missing()) = Choice(model, state)

    @Test
    fun `is the same list as desktop has`() {
        val rust = File("../../crates/speech/src/packs.rs").readText()
        val theirs = Regex("""id: "([^"]+)".*?bytes: ([\d_]+),\s+unpacked: ([\d_]+),\s+sha256: "(\w+)"""", RegexOption.DOT_MATCHES_ALL)
            .findAll(rust).map { it.groupValues.drop(1).map { value -> value.replace("_", "") } }.toList()
        val ours = LanguagePacks.all.map { listOf(it.id, "${it.bytes}", "${it.unpacked}", it.sha256) }
        assertEquals(theirs, ours)
        val commit = Regex("""REVISION: &str = "(\w+)"""").find(rust)!!.groupValues[1]
        assertTrue(LanguagePacks.all.all { "/$commit/" in it.url })
    }

    @Test
    fun `every language can be read`() {
        for (language in SpokenLanguage.entries) assertTrue(language.name, language.models.isNotEmpty())
        assertEquals(SpeechModel.English, SpokenLanguage.English.models.first())
        assertEquals(listOf(SpeechModel.OtherLanguages), SpokenLanguage.Catalan.models)
        assertTrue(SpokenLanguage.German.models.first().isPack)
        assertEquals("ta-te-kn-ml", pack.id)
    }

    @Test
    fun `a model that is here is used before one that isn't`() {
        val whisper = SpeechModel.OtherLanguages
        assertEquals(pack, choose(listOf(choice(pack), choice(whisper))).model)
        assertEquals(whisper, choose(listOf(choice(pack), choice(whisper, ModelState.Ready))).model)
        assertEquals(pack, choose(listOf(choice(pack, ModelState.Ready), choice(whisper, ModelState.Ready))).model)
        // Not even while the better one is on its way.
        assertEquals(whisper, choose(listOf(choice(pack, ModelState.Downloading(0.5f)), choice(whisper, ModelState.Ready))).model)
        // Nothing here: go on with what was started.
        assertEquals(whisper, choose(listOf(choice(pack), choice(whisper, ModelState.Missing(0.3f)))).model)
    }

    @Test
    fun `offers one of each kind, the recommended one first`() {
        fun offeredFor(language: SpokenLanguage, vararg started: SpeechModel) = offered(
            language.models.map { choice(it, if (it in started) ModelState.Missing(0.3f) else ModelState.Missing()) },
        ).map { it.model }

        val english = offeredFor(SpokenLanguage.English)
        assertEquals(listOf(SpeechModel.English, SpokenLanguage.Russian.models.first()), english)
        val german = offeredFor(SpokenLanguage.German)
        assertTrue(german.first().isPack)
        assertEquals(SpeechModel.OtherLanguages, german.last())
        assertEquals(2, german.size)
        assertEquals(listOf(pack), offeredFor(SpokenLanguage.Malayalam))
        // One that was started for another language can still be gone on with.
        val spanish = SpokenLanguage.Spanish.models.first()
        assertTrue(spanish in offeredFor(SpokenLanguage.English, spanish))
    }

    @Test
    fun `a small phone is recommended the pack`() {
        val folder = File(System.getProperty("java.io.tmpdir"), "no-speech-here")
        val scope = CoroutineScope(Dispatchers.Default)
        assertEquals(SpeechModel.English, SpeechModels(folder, scope).chosen(SpokenLanguage.English))
        assertTrue(SpeechModels(folder, scope, smallPhone = true).chosen(SpokenLanguage.English).isPack)
    }

    @Test
    fun `finds a language by any of its names`() {
        assertEquals(SpokenLanguage.Malayalam, SpokenLanguage.named("malayalam"))
        assertEquals(SpokenLanguage.Malay, SpokenLanguage.named("Malay"))
        assertEquals(SpokenLanguage.Chinese, SpokenLanguage.named("mandarin_chinese"))
        assertEquals(SpokenLanguage.German, SpokenLanguage.named("de-AT"))
        assertEquals(SpokenLanguage.Hindi, SpokenLanguage.named("hin"))
        assertEquals(SpokenLanguage.Portuguese, SpokenLanguage.named("Brazilian Portuguese"))
        assertEquals(SpokenLanguage.Persian, SpokenLanguage.named("Farsi"))
        assertNull(SpokenLanguage.named("Welsh"))
        assertNull(SpokenLanguage.named(" "))
    }

    @Test
    fun `no two languages share a code`() {
        val codes = SpokenLanguage.entries.flatMap { listOf(it.code) + it.others }
        assertEquals(codes.distinct(), codes)
    }
}
