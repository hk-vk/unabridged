//! What the Android app calls, as `PackTranscriber`. A row of text for each
//! word, "w, start ms, end ms, text" split by tabs, like the app's other
//! speech engine writes.

use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use jni::JNIEnv;
use jni::objects::{JClass, JFloatArray, JObjectArray, JString};
use jni::sys::{jbyteArray, jint, jlong};

struct Engine {
    reader: crate::Reader,
    stopped: AtomicBool,
}

/// How much audio goes in between two looks at whether to stop: two seconds.
const STEP: usize = 2 * crate::RATE as usize;

const STOPPED: &str = "Stopped";

/// Runs `work`, turning an error or a panic into a Java exception.
fn guarded<T>(
    env: &mut JNIEnv,
    otherwise: T,
    work: impl FnOnce(&mut JNIEnv) -> Result<T, String>,
) -> T {
    let message = match catch_unwind(AssertUnwindSafe(|| work(env))) {
        Ok(Ok(value)) => return value,
        Ok(Err(message)) => message,
        Err(_) => "The speech engine failed".into(),
    };
    if !env.exception_check().unwrap_or(true) {
        let class = if message == STOPPED {
            "java/util/concurrent/CancellationException"
        } else {
            "java/io/IOException"
        };
        let _ = env.throw_new(class, message);
    }
    otherwise
}

/// # Safety
/// `handle` is 0 or came from `load` and hasn't been given to `free`.
unsafe fn engine<'a>(handle: jlong) -> Option<&'a Engine> {
    // SAFETY: as above, it points to a live `Engine`.
    unsafe { (handle as *const Engine).as_ref() }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_hkvk_unabridged_readalong_engine_PackTranscriber_load(
    mut env: JNIEnv,
    _: JClass,
    file: JString,
    threads: jint,
) -> jlong {
    guarded(&mut env, 0, |env| {
        let file: String = env.get_string(&file).map_err(|e| e.to_string())?.into();
        let reader = crate::Reader::open(Path::new(&file), threads.max(1) as usize)?;
        let stopped = AtomicBool::new(false);
        Ok(Box::into_raw(Box::new(Engine { reader, stopped })) as jlong)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_hkvk_unabridged_readalong_engine_PackTranscriber_run(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    samples: JFloatArray,
    count: jint,
    language: JString,
    vocabulary: JObjectArray,
) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        // SAFETY: the app closes an engine only after its last run.
        let engine = unsafe { engine(handle) }.ok_or("Closed")?;
        let language: String = env.get_string(&language).map_err(|e| e.to_string())?.into();
        let length = env.get_array_length(&samples).map_err(|e| e.to_string())?;
        let mut audio = vec![0f32; count.clamp(0, length) as usize];
        env.get_float_array_region(&samples, 0, &mut audio)
            .map_err(|e| e.to_string())?;
        let mut terms = Vec::new();
        if !vocabulary.is_null() {
            let n = env
                .get_array_length(&vocabulary)
                .map_err(|e| e.to_string())?
                .clamp(0, 128);
            for i in 0..n {
                let elem = env
                    .get_object_array_element(&vocabulary, i)
                    .map_err(|e| e.to_string())?;
                let elem = env.auto_local(elem);
                if elem.is_null() {
                    continue;
                }
                let jstr: &JString = elem.as_obj().into();
                let s = env.get_string(jstr).map_err(|e| e.to_string())?;
                let term: String = s.into();
                if !term.trim().is_empty() {
                    terms.push(term);
                }
            }
        }
        let rows = rows(engine, &audio, &language, &terms)?;
        let bytes = env.byte_array_from_slice(rows.as_bytes());
        bytes
            .map(|array| array.into_raw())
            .map_err(|e| e.to_string())
    })
}

fn rows(engine: &Engine, audio: &[f32], language: &str, terms: &[String]) -> Result<String, String> {
    // Pass each term as a separate source entry so TinyASR does not form fake
    // cross-comma bigrams between unrelated names.
    let sources: Vec<(&str, f32)> = terms
        .iter()
        .map(|term| (term.as_str(), 2.0))
        .collect();
    let mut reading = engine.reader.read_with_context(language, &sources, &[])?;
    let mut rows = String::with_capacity(4096);
    let mut steps = audio.chunks(STEP);
    loop {
        let more = steps.next();
        match more {
            Some(step) => reading.push(step),
            None => reading.finish(),
        }
        while !engine.stopped.load(Ordering::Relaxed) {
            let Some(words) = reading.words() else { break };
            for word in words {
                let ms = |seconds: f64| (seconds * 1000.) as i64;
                let text = word.text.replace(['\t', '\n'], " ");
                let _ = writeln!(rows, "w\t{}\t{}\t{text}", ms(word.start), ms(word.end));
            }
        }
        if engine.stopped.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        if more.is_none() {
            return Ok(rows);
        }
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_hkvk_unabridged_readalong_engine_PackTranscriber_setStopped(
    _: JNIEnv,
    _: JClass,
    handle: jlong,
    stopped: jni::sys::jboolean,
) {
    // SAFETY: the app stops an engine only while it holds it.
    if let Some(engine) = unsafe { engine(handle) } {
        engine.stopped.store(stopped != 0, Ordering::Relaxed);
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_hkvk_unabridged_readalong_engine_PackTranscriber_free(
    _: JNIEnv,
    _: JClass,
    handle: jlong,
) {
    if handle != 0 {
        // SAFETY: it came from `load`, and the app forgets it before this.
        drop(unsafe { Box::from_raw(handle as *mut Engine) });
    }
}
