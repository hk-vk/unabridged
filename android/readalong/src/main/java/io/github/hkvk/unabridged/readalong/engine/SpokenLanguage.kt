package io.github.hkvk.unabridged.readalong.engine

/**
 * The languages read along writes well enough to follow. [code] is what the speech engines call one, and [others] are
 * more codes a book's record may have for it.
 */
enum class SpokenLanguage(val code: String, vararg val others: String) {
    English("en", "eng"),
    Afrikaans("af", "afr"),
    Albanian("sq", "sqi", "alb"),
    Amharic("am", "amh"),
    Arabic("ar", "ara"),
    Armenian("hy", "hye", "arm"),
    Assamese("as", "asm"),
    Azerbaijani("az", "aze"),
    Bashkir("ba", "bak"),
    Belarusian("be", "bel"),
    Bengali("bn", "ben", "bangla"),
    Bosnian("bs", "bos"),
    Bulgarian("bg", "bul"),
    Burmese("my", "mya", "bur"),
    Cantonese("yue"),
    Catalan("ca", "cat"),
    Chinese("zh", "zho", "chi", "cmn"),
    Croatian("hr", "hrv"),
    Czech("cs", "ces", "cze"),
    Danish("da", "dan"),
    Dutch("nl", "nld", "dut"),
    Estonian("et", "est"),
    Finnish("fi", "fin"),
    French("fr", "fra", "fre"),
    Georgian("ka", "kat", "geo"),
    German("de", "deu", "ger"),
    Greek("el", "ell", "gre"),
    Gujarati("gu", "guj"),
    Hebrew("he", "heb", "iw"),
    Hindi("hi", "hin"),
    Hungarian("hu", "hun"),
    Icelandic("is", "isl", "ice"),
    Indonesian("id", "ind"),
    Italian("it", "ita"),
    Japanese("ja", "jpn"),
    Kannada("kn", "kan"),
    Kazakh("kk", "kaz"),
    Khmer("km", "khm"),
    Korean("ko", "kor"),
    Kurdish("ku", "kur"),
    Kyrgyz("ky", "kir"),
    Lao("lo", "lao"),
    Latvian("lv", "lav"),
    Lithuanian("lt", "lit"),
    Macedonian("mk", "mkd", "mac"),
    Malay("ms", "msa", "may"),
    Malayalam("ml", "mal"),
    Marathi("mr", "mar"),
    Mongolian("mn", "mon"),
    Norwegian("no", "nor", "nb", "nob"),
    Odia("or", "ori", "oriya"),
    Persian("fa", "fas", "per", "farsi"),
    Polish("pl", "pol"),
    Portuguese("pt", "por"),
    Punjabi("pa", "pan"),
    Romanian("ro", "ron", "rum"),
    Russian("ru", "rus"),
    Serbian("sr", "srp"),
    Sinhala("si", "sin"),
    Slovak("sk", "slk", "slo"),
    Slovenian("sl", "slv"),
    Spanish("es", "spa"),
    Swedish("sv", "swe"),
    Tajik("tg", "tgk"),
    Tamil("ta", "tam"),
    Tatar("tt", "tat"),
    Telugu("te", "tel"),
    Thai("th", "tha"),
    Turkish("tr", "tur"),
    Turkmen("tk", "tuk"),
    Ukrainian("uk", "ukr"),
    Urdu("ur", "urd"),
    Uzbek("uz", "uzb"),
    Vietnamese("vi", "vie");

    /** What can read it, the first choice first. */
    val models: List<SpeechModel> by lazy {
        val packs = LanguagePacks.all.filter { this in it.languages }
        when (this) {
            // Parakeet has read English since the start, and is the fastest at it on a phone.
            English -> listOf(SpeechModel.English) + packs
            in whisper -> packs + SpeechModel.OtherLanguages
            else -> packs
        }
    }

    companion object {
        /** Whisper knows more, but gets them wrong, as on desktop. */
        internal val whisper = setOf(
            Catalan, Chinese, Dutch, French, German, Italian, Japanese, Korean, Polish, Portuguese, Russian, Spanish, Swedish,
            Turkish, Ukrainian,
        )

        /** How many Whisper reads. */
        val readByWhisper: Int get() = whisper.size

        /** The language called [name], such as "German", "mandarin_chinese" or "de-AT". Malayalam isn't Malay. */
        fun named(name: String): SpokenLanguage? {
            val wanted = name.trim().lowercase().replace('_', '-')
            if (wanted.isEmpty()) return null
            val primary = wanted.substringBefore('-')
            val words = wanted.split('-', ' ')
            return entries.find { primary == it.code || primary in it.others }
                ?: entries.find { it.name.lowercase() in words }
        }
    }
}
