// The mobile engine owns every borrowed buffer until its next call. JNI
// returns only owned arrays. In particular, never use NewStringUTF here:
// terminal UTF-8 contains supplementary characters and embedded zeroes.
#include <jni.h>
#include <limits.h>
#include "MoonshipVT.h"

#define NATIVE(type, name) JNIEXPORT type JNICALL Java_com_bgnresearch_moonship_terminal_NativeTerminal_##name
#define ENV JNIEnv *env __attribute__((unused)), jobject self __attribute__((unused))
#define VIEW ENV, jlong handle
#define VIEWER(value) ((MSViewer *)(uintptr_t)(value))
#define V VIEWER(handle)

static jbyteArray bytes(JNIEnv *env, MSBytes result) {
    if (result.count > INT_MAX) {
        jclass error = (*env)->FindClass(env, "java/lang/OutOfMemoryError");
        if (error) (*env)->ThrowNew(env, error, "Terminal output exceeds array capacity");
        return NULL;
    }
    jbyteArray out = (*env)->NewByteArray(env, (jsize)result.count);
    if (out && result.count)
        (*env)->SetByteArrayRegion(env, out, 0, (jsize)result.count, (const jbyte *)result.data);
    return out;
}

// Feeding, searching, and pasting can be slow. Do not hold a critical
// section while the parser is running or call back into Kotlin with a pin.
static MSBytes read_bytes(JNIEnv *env, jbyteArray array) {
    jsize size = (*env)->GetArrayLength(env, array);
    const jbyte *data = size ? (*env)->GetByteArrayElements(env, array, NULL) : NULL;
    return (MSBytes){(const uint8_t *)data, (size_t)size};
}

static void release_bytes(JNIEnv *env, jbyteArray array, MSBytes input) {
    if (input.data) (*env)->ReleaseByteArrayElements(env, array, (jbyte *)input.data, JNI_ABORT);
}

NATIVE(jlong, create)(ENV, jint columns, jint rows, jint history) {
    MSViewer *v = ms_new(columns, rows);
    if (history == 1) ms_recent_history(v);
    if (history == 2) ms_keep_history(v);
    return (jlong)(uintptr_t)v;
}

NATIVE(void, free)(VIEW) { ms_free(V); }
NATIVE(void, number)(VIEW, jlong first) { ms_number(V, first); }
NATIVE(void, feed)(VIEW, jbyteArray data) {
    MSBytes input = read_bytes(env, data);
    if (input.count && !input.data) return;
    ms_feed(V, input);
    release_bytes(env, data, input);
}
NATIVE(void, resize)(VIEW, jint cols, jint rows) { ms_resize(V, cols, rows); }
NATIVE(jlong, first)(VIEW) { return (jlong)ms_first(V); }
NATIVE(jlong, start)(VIEW) { return (jlong)ms_start(V); }
NATIVE(jboolean, sync)(VIEW) { return ms_sync(V); }
NATIVE(jboolean, alt)(VIEW) { return ms_alt(V); }
NATIVE(jboolean, tracksMouse)(VIEW) { return ms_tracks_mouse(V); }

NATIVE(jbyteArray, replies)(VIEW) {
    MSBytes out = ms_replies(V);
    return out.count ? bytes(env, out) : NULL;
}
NATIVE(jbyteArray, clipboard)(VIEW) {
    MSBytes out = ms_clipboard(V);
    return out.count ? bytes(env, out) : NULL;
}
NATIVE(jbyteArray, text)(VIEW) { return bytes(env, ms_screen_text(V)); }
NATIVE(jbyteArray, transcript)(VIEW) { return bytes(env, ms_transcript(V)); }
NATIVE(jbyteArray, copy)(VIEW, jint row, jint col, jint end_row, jint end_col) {
    return bytes(env, ms_copy(V, row, col, end_row, end_col));
}
NATIVE(jbyteArray, link)(VIEW, jint row, jint col, jlong older, jlong newer) {
    // ms_link takes one &mut and two optional shared references.
    return bytes(env, ms_link(V, row, col, older == handle ? NULL : VIEWER(older),
                              newer == handle ? NULL : VIEWER(newer)));
}
NATIVE(jbyteArray, key)(VIEW, jint code, jint mods, jbyteArray text, jint action) {
    MSBytes input = read_bytes(env, text);
    if (input.count && !input.data) return NULL;
    MSBytes out = ms_key(V, code, mods, action, input);
    release_bytes(env, text, input);
    return bytes(env, out);
}
NATIVE(jbyteArray, paste)(VIEW, jbyteArray text) {
    MSBytes input = read_bytes(env, text);
    if (input.count && !input.data) return NULL;
    MSBytes out = ms_paste(V, input);
    release_bytes(env, text, input);
    return bytes(env, out);
}
NATIVE(jbyteArray, mouse)(VIEW, jint event, jint col, jint row, jint x, jint y, jint mods) {
    return bytes(env, ms_mouse(V, event, col, row, x, y, mods));
}
NATIVE(jlong, prompt)(VIEW, jlong from, jboolean forward) {
    return (jlong)ms_prompt(V, from, forward);
}
NATIVE(void, restorePrompts)(VIEW, jlong previous) {
    if (previous && previous != handle) ms_restore_prompts(V, VIEWER(previous));
}
NATIVE(void, clearPrompts)(VIEW) { ms_clear_prompts(V); }
NATIVE(void, clearHistory)(VIEW) { ms_clear_history(V); }
NATIVE(jbyteArray, viewport)(VIEW, jlong top) { return bytes(env, ms_viewport(V, top)); }
NATIVE(jbyteArray, copyText)(VIEW, jlong row, jint col, jlong end_row, jint end_col, jint shape) {
    return bytes(env, ms_copy_text(V, row, col, end_row, end_col, shape));
}
NATIVE(void, motion)(VIEW, jlong row, jint col, jint tag, jint times, jbyteArray text, jlongArray result) {
    MSBytes input = read_bytes(env, text);
    if (input.count && !input.data) return;
    MSMoved m = ms_motion(V, row, col, tag, times, input);
    release_bytes(env, text, input);
    const jlong values[] = {(jlong)m.row, m.col, (jlong)m.start};
    (*env)->SetLongArrayRegion(env, result, 0, 3, values);
}
NATIVE(jlong, findStart)(VIEW, jbyteArray query, jlong row, jint col, jboolean backwards, jboolean copying) {
    MSBytes input = read_bytes(env, query);
    if (input.count && !input.data) return 0;
    MSFinder *finder = ms_find_start(V, input, row, col, backwards, copying);
    release_bytes(env, query, input);
    return (jlong)(uintptr_t)finder;
}
NATIVE(jboolean, findStep)(VIEW, jlong finder, jlongArray result) {
    MSMatch m = ms_find_step(V, (MSFinder *)(uintptr_t)finder);
    if (!m.done) return JNI_FALSE;
    const jlong values[] = {(jlong)m.firstRow, m.firstColumn, (jlong)m.lastRow, m.lastColumn,
                            m.index, m.total, m.found};
    (*env)->SetLongArrayRegion(env, result, 0, 7, values);
    return JNI_TRUE;
}
NATIVE(void, findFree)(ENV, jlong finder) { ms_find_free((MSFinder *)(uintptr_t)finder); }

// Engine runs are complete Rust str slices. One UTF-16 code unit per UTF-8
// byte is a safe upper bound, including graphemes with supplementary scalars.
static size_t utf16(jchar *dest, const uint8_t *p, size_t length) {
    jchar *d = dest;
    const uint8_t *end = p + length;
    while (p < end) {
        uint32_t c = *p++;
        if (c < 128) {
            *d++ = (jchar)c;
            continue;
        }
        int extra = c < 0xe0 ? 1 : c < 0xf0 ? 2 : 3;
        if (end - p < extra) break;
        c &= 0x3f >> extra;
        while (extra--) c = (c << 6) | (*p++ & 63);
        if (c >= 0x10000) {
            c -= 0x10000;
            *d++ = (jchar)(0xd800 | (c >> 10));
            c = 0xdc00 | (c & 1023);
        }
        *d++ = (jchar)c;
    }
    return (size_t)(d - dest);
}

// Layout is mirrored by TerminalFrame. Copy spans into reusable primitive
// arrays in one round trip and retry only when the caller has to grow them.
NATIVE(jboolean, frame)(VIEW, jlongArray header, jintArray runs, jcharArray chars, jlongArray images) {
    MSFrame f = ms_frame(V);
    const jlong meta[] = {(jlong)f.first, f.columns, f.rows, f.column, f.row, f.cursor, f.reverse,
                          f.mouse, f.alternate, f.synchronizedOutput, f.bracketedPaste,
                          (jlong)f.runCount, (jlong)f.text.count, (jlong)f.imageCount};
    (*env)->SetLongArrayRegion(env, header, 0, 14, meta);
    if ((*env)->ExceptionCheck(env) ||
        f.runCount > (size_t)(*env)->GetArrayLength(env, runs) / 9 ||
        f.text.count > (size_t)(*env)->GetArrayLength(env, chars) ||
        f.imageCount > (size_t)(*env)->GetArrayLength(env, images) / 22) return JNI_FALSE;

    if (f.runCount) {
        // JNI permits nested critical arrays. Only transcode and copy while
        // pinned. No calls to the VM or to the viewer inside the loop.
        jint *r = (*env)->GetPrimitiveArrayCritical(env, runs, NULL);
        if (!r) return JNI_FALSE;
        jchar *s = (*env)->GetPrimitiveArrayCritical(env, chars, NULL);
        if (!s) {
            (*env)->ReleasePrimitiveArrayCritical(env, runs, r, JNI_ABORT);
            return JNI_FALSE;
        }
        size_t offset = 0;
        for (size_t i = 0; i < f.runCount; ++i) {
            const MSRun *run = f.runs + i;
            size_t count = utf16(s + offset, f.text.data + run->offset, run->length);
            jint *line = r + i * 9;
            line[0] = (jint)offset;
            line[1] = (jint)count;
            line[2] = run->row;
            line[3] = run->col;
            line[4] = run->columns;
            line[5] = (jint)run->fg;
            line[6] = (jint)run->bg;
            line[7] = (jint)run->underlineColor;
            line[8] = run->attrs | (run->underline << 8);
            offset += count;
        }
        (*env)->ReleasePrimitiveArrayCritical(env, chars, s, 0);
        (*env)->ReleasePrimitiveArrayCritical(env, runs, r, 0);
    }
    if (f.imageCount) {
        jlong *p = (*env)->GetPrimitiveArrayCritical(env, images, NULL);
        if (!p) return JNI_FALSE;
        for (size_t i = 0; i < f.imageCount; ++i) {
            const MSImage *img = f.images + i;
            jlong *v = p + i * 22;
            v[0] = (jlong)img->serial;
            v[1] = img->width; v[2] = img->height; v[3] = img->format;
            v[4] = img->row; v[5] = img->col; v[6] = img->z;
            v[7] = img->columns; v[8] = img->rows;
            v[9] = img->x; v[10] = img->y; v[11] = img->w; v[12] = img->h;
            v[13] = img->offsetX; v[14] = img->offsetY;
            v[15] = img->fitX; v[16] = img->fitY;
            v[17] = img->boxX; v[18] = img->boxY; v[19] = img->atX; v[20] = img->atY;
            v[21] = (jlong)img->bytes.count;
        }
        (*env)->ReleasePrimitiveArrayCritical(env, images, p, 0);
    }
    return JNI_TRUE;
}

// Copy pixel data only on a cache miss, never retain MSImage pointers. Reduce
// raw images here so that a 64 MiB source never needs a second full Java copy.
NATIVE(jbyteArray, image)(VIEW, jlong serial, jint sample) {
    if (sample < 1 || sample > 16384 || (sample & (sample - 1)) != 0) return NULL;
    MSFrame frame = ms_frame(V);
    for (size_t i = 0; i < frame.imageCount; ++i) {
        const MSImage *image = frame.images + i;
        if (image->serial != (uint64_t)serial) continue;
        if (sample == 1 || image->format == 2) return bytes(env, image->bytes);
        size_t w = image->width, h = image->height, stride = image->format == 0 ? 3 : 4;
        if (!w || !h || w > 10000 || h > 10000 || image->format > 1 ||
            image->bytes.count != w * h * stride) return NULL;
        size_t step = (size_t)sample;
        size_t length = ((w + step - 1) / step) * ((h + step - 1) / step) * stride;
        if (length > INT_MAX) return NULL;
        jbyteArray array = (*env)->NewByteArray(env, (jsize)length);
        if (!array) return NULL;
        jbyte *pixels = (*env)->GetByteArrayElements(env, array, NULL);
        if (!pixels) return NULL;
        size_t to = 0;
        for (size_t y = 0; y < h; y += step) {
            for (size_t x = 0; x < w; x += step) {
                const uint8_t *src = image->bytes.data + (y * w + x) * stride;
                for (size_t j = 0; j < stride; ++j) pixels[to++] = (jbyte)src[j];
            }
        }
        (*env)->ReleaseByteArrayElements(env, array, pixels, 0);
        return array;
    }
    return NULL;
}

NATIVE(jboolean, sprite)(ENV, jint code, jint width, jint height, jint stroke, jbyteArray output) {
    jsize size = (*env)->GetArrayLength(env, output);
    jbyte *buffer = (*env)->GetByteArrayElements(env, output, NULL);
    if (!buffer) return JNI_FALSE;
    jboolean drawn = ms_sprite(code, width, height, stroke, (uint8_t *)buffer, (size_t)size);
    (*env)->ReleaseByteArrayElements(env, output, buffer, drawn ? 0 : JNI_ABORT);
    return drawn;
}
