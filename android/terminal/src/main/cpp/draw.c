// The way to draw/phone, a library beside the engine and apart from it: a
// panic in there ends one drawing, where the engine's would end the app.
#include <jni.h>
#include <limits.h>
#include <string.h>
#include "MoonshipVT.h"

// Bytes both ways, never a jstring: JNI's own UTF-8 writes the letters past
// the first plane as no JSON reader takes them.
JNIEXPORT jbyteArray JNICALL Java_com_bgnresearch_moonship_terminal_Draw_draw(
    JNIEnv *env, jobject self __attribute__((unused)), jbyteArray asked) {
    jsize size = (*env)->GetArrayLength(env, asked);
    jbyte *text = size ? (*env)->GetByteArrayElements(env, asked, NULL) : NULL;
    if (!text) return NULL;
    char *said = moonship_draw((const uint8_t *)text, (size_t)size);
    (*env)->ReleaseByteArrayElements(env, asked, text, JNI_ABORT);
    if (!said) return NULL;
    size_t count = strlen(said);
    jbyteArray out = count <= INT_MAX ? (*env)->NewByteArray(env, (jsize)count) : NULL;
    if (out) (*env)->SetByteArrayRegion(env, out, 0, (jsize)count, (const jbyte *)said);
    moonship_draw_free(said);
    return out;
}
