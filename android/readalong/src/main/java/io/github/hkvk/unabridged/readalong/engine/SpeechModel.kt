package io.github.hkvk.unabridged.readalong.engine

/** A speech model to download, checked against its size and SHA-256. */
data class SpeechModel(
    val id: String,
    val url: String,
    val bytes: Long,
    val sha256: String,
    /** Two leave the most room for playback. Whisper needs four to stay ahead of the narration. */
    val threads: Int,
) {
    val megabytes: Long get() = (bytes + 999_999) / 1_000_000

    companion object {
        val English = SpeechModel(
            id = "parakeet-tdt_ctc-110m-q8_0",
            url = "https://huggingface.co/handy-computer/parakeet-tdt_ctc-110m-gguf/resolve/1c3f0d5378fdd358905cc410a93ed9e64f52d170/parakeet-tdt_ctc-110m-Q8_0.gguf",
            bytes = 135_373_280,
            sha256 = "7dd44c74a331d788a4e5f8b16913b3feb29ced22cf5613aad0e0f6cd30516296",
            threads = 2,
        )
        val OtherLanguages = SpeechModel(
            id = "whisper-small-q8_0",
            url = "https://huggingface.co/handy-computer/whisper-small-gguf/resolve/4afdc7942ecf1997f359deae48a63506b062eac4/whisper-small-Q8_0.gguf",
            bytes = 269_751_136,
            sha256 = "9b9c8811bbcc82a7766f0fb0925614bdacb0923b2cc630daeac17108b655b860",
            threads = 4,
        )
        val all = listOf(English, OtherLanguages)
    }
}
