package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.opengl.EGL14.*
import android.opengl.EGLSurface
import android.opengl.EGLExt
import android.opengl.GLES20.*
import android.opengl.GLUtils
import android.view.Surface
import java.io.Closeable
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** EGL remains confined to one encoder thread. Only the supplied page
 * bitmap becomes a texture. No activity or screen capture is involved. */
internal class MovieSurface(private val size: Dimensions) : Closeable {
    private val display = eglGetDisplay(EGL_DEFAULT_DISPLAY)
    private var context = EGL_NO_CONTEXT
    private var window: EGLSurface = EGL_NO_SURFACE
    private var initialized = false
    private var scale = 0
    private var textureWidth = 0
    private var textureHeight = 0
    private val vertices = ByteBuffer.allocateDirect(64).order(ByteOrder.nativeOrder()).asFloatBuffer().apply {
        // Android bitmaps start at the top left. Clip space starts at the bottom left.
        put(floatArrayOf(-1f, -1f, 0f, 1f, 1f, -1f, 1f, 1f, -1f, 1f, 0f, 0f, 1f, 1f, 1f, 0f))
        position(0)
    }

    fun bind(input: Surface) {
        check(display != EGL_NO_DISPLAY && eglInitialize(display, null, 0, null, 0))
        initialized = true
        val attributes = intArrayOf(
            EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
            EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT,
            EGLExt.EGL_RECORDABLE_ANDROID, 1, EGL_NONE,
        )
        val configs = arrayOfNulls<android.opengl.EGLConfig>(1)
        val count = IntArray(1)
        check(eglChooseConfig(display, attributes, 0, configs, 0, 1, count, 0) && count[0] > 0)
        context = eglCreateContext(display, configs[0], EGL_NO_CONTEXT,
            intArrayOf(EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE), 0)
        check(context != EGL_NO_CONTEXT)
        window = eglCreateWindowSurface(display, configs[0], input, intArrayOf(EGL_NONE), 0)
        check(window != EGL_NO_SURFACE && eglMakeCurrent(display, window, window, context))
        val program = glCreateProgram()
        fun attach(type: Int, source: String) {
            val shader = glCreateShader(type)
            glShaderSource(shader, source)
            glCompileShader(shader)
            glGetShaderiv(shader, GL_COMPILE_STATUS, count, 0)
            check(count[0] == GL_TRUE)
            glAttachShader(program, shader)
            glDeleteShader(shader)
        }
        attach(GL_VERTEX_SHADER, """
            attribute vec4 vertex;
            uniform vec2 scale;
            varying vec2 point;
            void main() {
                gl_Position = vec4(vertex.xy * scale, 0.0, 1.0);
                point = vertex.zw;
            }
        """.trimIndent())
        attach(GL_FRAGMENT_SHADER, """
            precision mediump float;
            uniform sampler2D page;
            varying vec2 point;
            void main() {
                gl_FragColor = texture2D(page, point);
            }
        """.trimIndent())
        glLinkProgram(program)
        glGetProgramiv(program, GL_LINK_STATUS, count, 0)
        check(count[0] == GL_TRUE)
        glUseProgram(program)
        scale = glGetUniformLocation(program, "scale")
        val vertex = glGetAttribLocation(program, "vertex")
        check(scale >= 0 && vertex >= 0)
        glEnableVertexAttribArray(vertex)
        glVertexAttribPointer(vertex, 4, GL_FLOAT, false, 0, vertices)
        glUniform1i(glGetUniformLocation(program, "page"), 0)
        glGenTextures(1, count, 0)
        glActiveTexture(GL_TEXTURE0)
        glBindTexture(GL_TEXTURE_2D, count[0])
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE)
        glViewport(0, 0, size.width, size.height)
        glClearColor(.06f, .06f, .06f, 1f)
        check(glGetError() == GL_NO_ERROR)
    }

    fun frame(image: Bitmap, timeUs: Long) {
        glClear(GL_COLOR_BUFFER_BIT)
        if (image.width != textureWidth || image.height != textureHeight) {
            textureWidth = image.width
            textureHeight = image.height
            GLUtils.texImage2D(GL_TEXTURE_2D, 0, image, 0)
            val ratio = textureWidth.toFloat() / textureHeight / size.ratio
            glUniform2f(scale, minOf(1f, ratio), minOf(1f, 1f / ratio))
        } else GLUtils.texSubImage2D(GL_TEXTURE_2D, 0, 0, 0, image)
        glDrawArrays(GL_TRIANGLE_STRIP, 0, 4)
        check(glGetError() == GL_NO_ERROR)
        check(EGLExt.eglPresentationTimeANDROID(display, window, timeUs * 1000))
        check(eglSwapBuffers(display, window))
    }

    override fun close() {
        if (!initialized) return
        initialized = false
        eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT)
        if (window != EGL_NO_SURFACE) eglDestroySurface(display, window)
        if (context != EGL_NO_CONTEXT) eglDestroyContext(display, context)
        eglReleaseThread()
        eglTerminate(display)
    }
}
