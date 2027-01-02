#include <jni.h>
#include <malloc.h>

#include <atomic>
#include <string>
#include <vector>

#include "transcribe.h"

struct Engine {
    transcribe_session *session;
    std::atomic<bool> stopped{false};
};

static void fail(JNIEnv *env, const char *message) {
    if (env->ExceptionCheck()) return;
    env->ThrowNew(env->FindClass("java/io/IOException"), message);
}

extern "C" JNIEXPORT jlong JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_ModelTranscriber_load(JNIEnv *env, jclass, jstring file, jint threads) {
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
    auto engine = new Engine{session};
    transcribe_set_abort_callback(
        session, [](void *user) { return static_cast<Engine *>(user)->stopped.load(); }, engine);
    return reinterpret_cast<jlong>(engine);
}

extern "C" JNIEXPORT void JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_ModelTranscriber_free(JNIEnv *, jclass, jlong handle) {
    if (!handle) return;
    auto engine = reinterpret_cast<Engine *>(handle);
    transcribe_close(engine->session);
    delete engine;
#ifdef M_PURGE
    // Return freed GGML compute buffers to Android immediately instead of sitting in allocator caches.
    mallopt(M_PURGE, 0);
#endif
}

extern "C" JNIEXPORT void JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_ModelTranscriber_clearStop(JNIEnv *, jclass, jlong handle) {
    if (!handle) return;
    reinterpret_cast<Engine *>(handle)->stopped.store(false);
}

// From any thread. The run ends as soon as the model next asks.
extern "C" JNIEXPORT void JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_ModelTranscriber_stop(JNIEnv *, jclass, jlong handle) {
    if (!handle) return;
    reinterpret_cast<Engine *>(handle)->stopped.store(true);
}

static void add_row(std::string &rows, char kind, int64_t start, int64_t end, const char *text) {
    rows += kind;
    rows += '\t' + std::to_string(start) + '\t' + std::to_string(end) + '\t';
    for (const char *c = text ? text : ""; *c; ++c) rows += *c == '\n' || *c == '\t' ? ' ' : *c;
    rows += '\n';
}

// One row for each line and word, as "kind, start ms, end ms, text" split by tabs. Bytes, because JNI strings aren't UTF-8.
extern "C" JNIEXPORT jbyteArray JNICALL
Java_io_github_hkvk_unabridged_readalong_engine_ModelTranscriber_run(JNIEnv *env, jclass, jlong handle, jfloatArray samples,
                                                                jint count, jstring language, jobjectArray vocabulary) {
    if (!handle) {
        fail(env, "Closed");
        return nullptr;
    }
    auto engine = reinterpret_cast<Engine *>(handle);
    if (engine->stopped.load()) {
        env->ThrowNew(env->FindClass("java/util/concurrent/CancellationException"), "Stopped");
        return nullptr;
    }
    auto session = engine->session;
    transcribe_run_params params;
    transcribe_run_params_init(&params);
    params.timestamps = TRANSCRIBE_TIMESTAMPS_AUTO;
    const char *spoken = env->GetStringUTFChars(language, nullptr);
    if (!spoken) return nullptr;
    params.language = spoken;

    std::vector<std::string> vocab_owned;
    std::vector<const char *> vocab_ptrs;
    if (vocabulary != nullptr) {
        const jsize n = env->GetArrayLength(vocabulary);
        if (env->ExceptionCheck()) {
            env->ReleaseStringUTFChars(language, spoken);
            return nullptr;
        }
        const jsize capped = n > 64 ? 64 : (n < 0 ? 0 : n);
        vocab_owned.reserve(static_cast<size_t>(capped));
        for (jsize i = 0; i < capped; ++i) {
            auto jstr = static_cast<jstring>(env->GetObjectArrayElement(vocabulary, i));
            if (env->ExceptionCheck()) {
                if (jstr) env->DeleteLocalRef(jstr);
                env->ReleaseStringUTFChars(language, spoken);
                return nullptr;
            }
            if (!jstr) continue;
            const char *chars = env->GetStringUTFChars(jstr, nullptr);
            if (!chars || env->ExceptionCheck()) {
                if (chars) env->ReleaseStringUTFChars(jstr, chars);
                env->DeleteLocalRef(jstr);
                env->ReleaseStringUTFChars(language, spoken);
                return nullptr;
            }
            std::string term(chars);
            env->ReleaseStringUTFChars(jstr, chars);
            env->DeleteLocalRef(jstr);
            // transcribe.cpp rejects special/control token syntax (`<|...|>` / `[...]`).
            if (!term.empty() && term.find_first_of("<>[]\r\n") == std::string::npos) {
                vocab_owned.push_back(std::move(term));
            }
        }
        vocab_ptrs.reserve(vocab_owned.size());
        for (const auto &term : vocab_owned) vocab_ptrs.push_back(term.c_str());
        if (!vocab_ptrs.empty()) {
            params.vocabulary = vocab_ptrs.data();
            params.n_vocabulary = static_cast<int32_t>(vocab_ptrs.size());
        }
    }

    const jint total = env->GetArrayLength(samples);
    const jint used = (count >= 0 && count < total) ? count : total;
    jfloat *pcm = env->GetFloatArrayElements(samples, nullptr);
    if (!pcm) {
        env->ReleaseStringUTFChars(language, spoken);
        if (!env->ExceptionCheck()) fail(env, "Out of memory");
        return nullptr;
    }
    const transcribe_status status = transcribe_run(session, pcm, used, &params);
    env->ReleaseFloatArrayElements(samples, pcm, JNI_ABORT);
    env->ReleaseStringUTFChars(language, spoken);
    if (status == TRANSCRIBE_ERR_ABORTED) {
        env->ThrowNew(env->FindClass("java/util/concurrent/CancellationException"), "Stopped");
        return nullptr;
    }
    if (status != TRANSCRIBE_OK) {
        fail(env, transcribe_status_string(status));
        return nullptr;
    }

    std::string rows;
    rows.reserve(4096);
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
