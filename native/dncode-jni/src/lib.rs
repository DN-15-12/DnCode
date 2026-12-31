//! JNI surface of DnCode: three functions that exchange JSON strings.
//! Java class: dev.dncode.ide.core.NativeCore

use dncode_core::Core;
use jni::objects::{JClass, JString};
use jni::sys::{jlong, jstring};
use jni::JNIEnv;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;
use std::time::Duration;

static CORE: OnceLock<Core> = OnceLock::new();

fn failure(code: &str, message: &str) -> String {
    let clean: String = message.chars().map(|c| if c == '"' || c == '\\' || c.is_control() { ' ' } else { c }).collect();
    format!("{{\"ok\":false,\"error\":{{\"code\":\"{code}\",\"message\":\"{clean}\"}}}}")
}

fn read(env: &mut JNIEnv, value: &JString) -> Option<String> {
    env.get_string(value).ok().map(String::from)
}

fn write(env: &mut JNIEnv, value: &str) -> jstring {
    match env.new_string(value) {
        Ok(s) => s.into_raw(),
        // A Java exception is already pending; returning null lets it surface.
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_dncode_ide_core_NativeCore_nativeInit<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    config: JString<'local>,
) -> jstring {
    let response = match read(&mut env, &config) {
        None => failure("jni", "invalid config string"),
        Some(config) => {
            if CORE.get().is_some() {
                "{\"ok\":true}".to_owned()
            } else {
                match catch_unwind(|| Core::new(&config)) {
                    Ok(Ok(core)) => {
                        let _ = CORE.set(core);
                        "{\"ok\":true}".to_owned()
                    }
                    Ok(Err(e)) => failure(e.code, &e.message),
                    Err(_) => failure("panic", "core initialisation panicked"),
                }
            }
        }
    };
    write(&mut env, &response)
}

#[no_mangle]
pub extern "system" fn Java_dev_dncode_ide_core_NativeCore_nativeCall<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    request: JString<'local>,
) -> jstring {
    let response = match (read(&mut env, &request), CORE.get()) {
        (Some(request), Some(core)) => catch_unwind(AssertUnwindSafe(|| core.call(&request)))
            .unwrap_or_else(|_| failure("panic", "native operation panicked")),
        (None, _) => failure("jni", "invalid request string"),
        (_, None) => failure("state", "core is not initialised"),
    };
    write(&mut env, &response)
}

/// Blocks for at most `timeout_ms`. Returns null when no event arrived.
#[no_mangle]
pub extern "system" fn Java_dev_dncode_ide_core_NativeCore_nativeNextEvent<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    timeout_ms: jlong,
) -> jstring {
    let timeout = Duration::from_millis(u64::try_from(timeout_ms).unwrap_or(0).min(5_000));
    let event = CORE
        .get()
        .and_then(|core| catch_unwind(AssertUnwindSafe(|| core.next_event(timeout))).ok().flatten());
    match event {
        Some(event) => write(&mut env, &event),
        None => std::ptr::null_mut(),
    }
}
