package dev.dncode.ide.core;

/** JNI declarations. Implemented in native/dncode-jni/src/lib.rs. */
final class NativeCore {
    private NativeCore() {
    }

    static native String nativeInit(String config);

    static native String nativeCall(String request);

    static native String nativeNextEvent(long timeoutMs);
}
