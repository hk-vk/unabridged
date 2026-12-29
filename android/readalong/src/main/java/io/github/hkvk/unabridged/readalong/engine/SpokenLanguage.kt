package io.github.hkvk.unabridged.readalong.engine

/** The languages read along writes well enough to follow. Whisper knows more, but gets them wrong, as on desktop. */
enum class SpokenLanguage(val code: String) {
    English("en"),
    Catalan("ca"),
    Chinese("zh"),
    Dutch("nl"),
    French("fr"),
    German("de"),
    Italian("it"),
    Japanese("ja"),
    Korean("ko"),
    Polish("pl"),
    Portuguese("pt"),
    Russian("ru"),
    Spanish("es"),
    Swedish("sv"),
    Turkish("tr"),
    Ukrainian("uk");

    val model: SpeechModel get() = if (this == English) SpeechModel.English else SpeechModel.OtherLanguages
}
