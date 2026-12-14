//go:build android

#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "_cgo_export.h"

// The JVM owns the direct buffers for the entire call. A blocking operation
// must never pin an array in the managed heap or enter a JNI critical region.
static void *bytes(JNIEnv *env, jobject buffer, jint size) {
    if (!buffer || size < 0 || size > 262144) return NULL;
    if ((*env)->GetDirectBufferCapacity(env, buffer) < size) return NULL;
    return (*env)->GetDirectBufferAddress(env, buffer);
}

#define JNI(name) Java_com_bgnresearch_moonship_bridge_Native_##name

JNIEXPORT jlong JNICALL JNI(reserve)(JNIEnv *env, jobject object) {
    return (jlong) MSReserve();
}

JNIEXPORT void JNICALL JNI(release)(JNIEnv *env, jobject object, jlong id) {
    MSRelease((uint64_t)id);
}

JNIEXPORT jint JNICALL JNI(operate)(JNIEnv *env, jobject object, jlong id, jobject input,
                                     jint size, jobject output, jint capacity) {
    void *in = bytes(env, input, size), *out = bytes(env, output, capacity);
    if (!in || !out || size < 1) return -1;
    int count = MSOperate((uint64_t)id, in, size, out, capacity);
    memset(in, 0, (size_t)size);
    return count;
}

JNIEXPORT jint JNICALL JNI(read)(JNIEnv *env, jobject object, jlong id, jobject target, jint size) {
    void *data = bytes(env, target, size);
    return data ? MSRead((uint64_t)id, data, size) : -1;
}

JNIEXPORT jint JNICALL JNI(write)(JNIEnv *env, jobject object, jlong id, jobject source, jint size) {
    void *data = bytes(env, source, size);
    return data ? MSWrite((uint64_t)id, data, size) : -1;
}
