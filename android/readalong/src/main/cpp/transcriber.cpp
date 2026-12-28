#include <jni.h>

#include <string>

#include "transcribe.h"

static void fail(JNIEnv *env, const char *message) {
    env->ThrowNew(env->FindClass("java/io/IOException"), message);
}

extern "C" JNIEXPORT jlong JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_Transcriber_load(JNIEnv *env, jclass, jstring file, jint threads) {
    // The engine's own log can name words it heard.
    static const bool quiet = [] {
        transcribe_log_set([](transcribe_log_level, const char *, void *) {}, nullptr);
        return true;
    }();
    (void) quiet;

    transcribe_model_load_params load;
    transcribe_model_load_params_init(&load);
    load.backend = TRANSCRIBE_BACKEND_CPU;
    transcribe_session_params options;
    transcribe_session_params_init(&options);
    options.n_threads = threads;

    const char *path = env->GetStringUTFChars(file, nullptr);
    if (!path) return 0;
    transcribe_session *session = nullptr;
    const transcribe_status status = transcribe_open(path, &load, &options, &session);
    env->ReleaseStringUTFChars(file, path);
    if (status != TRANSCRIBE_OK) {
        fail(env, transcribe_status_string(status));
        return 0;
    }
    return reinterpret_cast<jlong>(session);
}

extern "C" JNIEXPORT void JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_Transcriber_free(JNIEnv *, jclass, jlong handle) {
    transcribe_close(reinterpret_cast<transcribe_session *>(handle));
}

static void add_row(std::string &rows, char kind, int64_t start, int64_t end, const char *text) {
    rows += kind;
    rows += '\t' + std::to_string(start) + '\t' + std::to_string(end) + '\t';
    for (const char *c = text ? text : ""; *c; ++c) rows += *c == '\n' || *c == '\t' ? ' ' : *c;
    rows += '\n';
}

// One row for each line and word, as "kind, start ms, end ms, text" split by tabs. Bytes, because JNI strings aren't UTF-8.
extern "C" JNIEXPORT jbyteArray JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_Transcriber_run(JNIEnv *env, jclass, jlong handle, jfloatArray samples,
                                                                jstring language) {
    auto session = reinterpret_cast<transcribe_session *>(handle);
    transcribe_run_params params;
    transcribe_run_params_init(&params);
    params.timestamps = TRANSCRIBE_TIMESTAMPS_AUTO;
    const char *spoken = language ? env->GetStringUTFChars(language, nullptr) : nullptr;
    params.language = spoken;
    jfloat *pcm = env->GetFloatArrayElements(samples, nullptr);
    const transcribe_status status =
        pcm ? transcribe_run(session, pcm, env->GetArrayLength(samples), &params) : TRANSCRIBE_ERR_OOM;
    if (pcm) env->ReleaseFloatArrayElements(samples, pcm, JNI_ABORT);
    if (spoken) env->ReleaseStringUTFChars(language, spoken);
    if (status != TRANSCRIBE_OK) {
        fail(env, transcribe_status_string(status));
        return nullptr;
    }

    std::string rows;
    for (int i = 0; i < transcribe_n_segments(session); ++i) {
        transcribe_segment line;
        transcribe_segment_init(&line);
        if (transcribe_get_segment(session, i, &line) == TRANSCRIBE_OK) add_row(rows, 'l', line.t0_ms, line.t1_ms, line.text);
    }
    for (int i = 0; i < transcribe_n_words(session); ++i) {
        transcribe_word word;
        transcribe_word_init(&word);
        if (transcribe_get_word(session, i, &word) == TRANSCRIBE_OK) add_row(rows, 'w', word.t0_ms, word.t1_ms, word.text);
    }
    const auto size = static_cast<jsize>(rows.size());
    jbyteArray result = env->NewByteArray(size);
    if (result) env->SetByteArrayRegion(result, 0, size, reinterpret_cast<const jbyte *>(rows.data()));
    return result;
}
