package io.github.hkvk.unabridged.readalong.engine

import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage.*

/**
 * TinyASR's language packs: a small download each, which reads one language or a few that go together, and times every
 * word. The same list as desktop has, in `crates/speech/src/packs.rs`. Where several read a language, the best is first.
 */
internal object LanguagePacks {
    /** The commit of TinyASR's repository they come from. */
    private const val REVISION = "17d480f8b9fba8cce6e46d91e4c66a339df0e00a"

    val all: List<SpeechModel> = listOf(
        pack("en", 35_370_459, 39_890_767, "90099a89382206519d84202a902d818cac6779187932e2b1f4571c48ba314574", English),
        pack("en-ru-uk", 33_400_935, 38_257_705, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53", English, Russian, Ukrainian),
        pack("am", 36_730_123, 41_182_851, "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827", Amharic),
        pack("ar", 31_288_207, 47_732_701, "5fe1ead077de58c3ad899b9ca8f25bf64797872ca8f8a380d41a8ed927e8cbb4", Arabic),
        pack("be", 36_771_925, 41_182_431, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744", Belarusian),
        pack("bg-sr-hr-bs-sl-mk", 36_792_926, 41_178_617, "633afa5ce0d5f8395bf340c40d74135e8c688e9039d7a29b2f3793ceb1fe55a9", Bulgarian, Serbian, Croatian, Bosnian, Slovenian, Macedonian),
        pack("bn", 35_834_382, 40_115_488, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791", Bengali),
        pack("el", 35_845_004, 40_113_843, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361", Greek),
        pack("en-es-it-pt", 32_201_841, 36_923_569, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20", English, Spanish, Italian, Portuguese),
        pack("en-km", 30_127_841, 34_618_350, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590", English, Khmer),
        pack("fa", 35_815_700, 40_114_515, "aaec798b1752cac92070a21f76ade1eb5773d118990345006f92891978a81514", Persian),
        pack("fr-de", 32_274_593, 37_013_290, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226", French, German),
        pack("gu-bn-pa-si-or-as", 38_290_793, 42_788_832, "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d", Gujarati, Bengali, Punjabi, Sinhala, Odia, Assamese),
        pack("he", 37_799_563, 42_249_722, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365", Hebrew),
        pack("hi-mr-ur", 31_845_599, 42_916_681, "5f537351717b1770462a9d5b5c073e02a8f861b7610afcf517f7b7127cff3840", Hindi, Marathi, Urdu),
        pack("hu-fi-et", 37_774_766, 42_240_304, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353", Hungarian, Finnish, Estonian),
        pack("id-ms", 31_307_751, 37_020_915, "6182c427226c7ac59e92690fb86cde8414eba8ecb41af1d048bfb19d0e552756", Indonesian, Malay),
        pack("ja", 38_764_152, 43_302_166, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7", Japanese),
        pack("ka-hy", 36_813_389, 41_183_471, "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b", Georgian, Armenian),
        pack("kk-ky", 37_766_871, 42_249_763, "8cebf29c2f128fbbeed46a93681f47303dc80d0418a723671ba56fe2c2da1f06", Kazakh, Kyrgyz),
        pack("ko", 37_771_646, 42_241_406, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0", Korean),
        pack("ku", 36_787_172, 41_178_347, "9036cad19914bbdef6e57e75632c397bfea8a38fa2c247ac07098deb73e4b04a", Kurdish),
        pack("lt-lv", 36_807_639, 41_175_992, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991", Lithuanian, Latvian),
        pack("mn", 36_715_471, 41_184_009, "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295", Mongolian),
        pack("my", 35_838_550, 40_117_529, "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce", Burmese),
        pack("nl-sv-no-da-is-af", 38_278_216, 42_774_575, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234", Dutch, Swedish, Norwegian, Danish, Icelandic, Afrikaans),
        pack("pl-cs-sk", 31_813_790, 39_697_123, "571550b959e5214de3d8426db75cf108eda63bb532795200c32f0838fbb91849", Polish, Czech, Slovak),
        pack("ro-sq", 36_809_390, 41_175_750, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91", Romanian, Albanian),
        pack("ta-te-kn-ml", 38_749_394, 43_324_246, "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853", Tamil, Telugu, Kannada, Malayalam),
        pack("tg", 36_742_404, 41_182_427, "33eaf337b15c98673606e8865be06aa5847c329aed16fd623ac80cdf46592785", Tajik),
        pack("th-lo", 36_804_890, 41_183_271, "eb8454822468b5d6b84846cd51ad92b1714278d435cefb818f8b43de68916e5c", Thai, Lao),
        pack("tk", 36_778_359, 41_178_490, "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967", Turkmen),
        pack("tr-az", 31_313_514, 37_020_527, "84120b4649fa4d0d44888ef149d03cac9e4cdfd895d3dd17739f07cc63c85f67", Turkish, Azerbaijani),
        pack("tt-ba", 37_754_690, 42_248_672, "ef115fb5378a2dfed47504c39383fb64a57561fdc417044e1732a2959b7feb7c", Tatar, Bashkir),
        pack("uz", 34_192_850, 39_151_265, "525696fb30a35ca5adb5615faec55553f451b9c2aa5401b33fa15bec2ae833b6", Uzbek),
        pack("vi", 36_794_081, 41_179_177, "3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb", Vietnamese),
        pack("yue", 39_728_127, 44_359_429, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e", Cantonese),
        pack("zh", 37_248_441, 49_852_403, "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea", Chinese),
    )

    private fun pack(id: String, bytes: Long, unpacked: Long, sha256: String, vararg languages: SpokenLanguage) = SpeechModel(
        id = id,
        url = "https://raw.githubusercontent.com/dkaraush/tinyasr/$REVISION/models/$id.tzf.gz",
        bytes = bytes,
        sha256 = sha256,
        unpacked = unpacked,
        languages = languages.toList(),
    )
}
