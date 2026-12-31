//! OpenGL 3.3. Upload the existing scene buffers unchanged. One draw per
//! grid, image run and batch of quads. Frames stay on the GPU until the
//! user explicitly asks for a PNG.
use super::*;
use std::cell::Cell;
use std::rc::Rc;

library!(c"libGL.so.1",
    glGetIntegerv(p: u32, value: *mut i32);
    glGetError() -> u32;
    glGenVertexArrays(n: i32, a: *mut u32);
    glBindVertexArray(a: u32);
    glGenTextures(n: i32, t: *mut u32);
    glDeleteTextures(n: i32, t: *const u32);
    glBindTexture(kind: u32, t: u32);
    glTexBuffer(target: u32, format: u32, buffer: u32);
    glTexParameteri(kind: u32, param: u32, value: i32);
    glTexImage2D(kind: u32, level: i32, internal: i32, w: i32, h: i32, border: i32, format: u32, ty: u32, data: *const u8);
    glTexSubImage2D(kind: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, data: *const u8);
    glGenerateMipmap(kind: u32);
    glGetTexImage(kind: u32, level: i32, format: u32, ty: u32, data: *mut u8);
    glActiveTexture(unit: u32);
    glPixelStorei(param: u32, value: i32);
    glGenFramebuffers(n: i32, f: *mut u32);
    glDeleteFramebuffers(n: i32, f: *const u32);
    glBindFramebuffer(target: u32, f: u32);
    glFramebufferTexture2D(target: u32, attachment: u32, kind: u32, t: u32, level: i32);
    glCheckFramebufferStatus(target: u32) -> u32;
    glBlitFramebuffer(sx: i32, sy: i32, sw: i32, sh: i32, x: i32, y: i32, w: i32, h: i32, mask: u32, filter: u32);
    glViewport(x: i32, y: i32, w: i32, h: i32);
    glScissor(x: i32, y: i32, w: i32, h: i32);
    glClearColor(r: f32, g: f32, b: f32, a: f32);
    glClear(bits: u32);
    glEnable(flag: u32);
    glDisable(flag: u32);
    glBlendFunc(src: u32, dst: u32);
    glGenBuffers(n: i32, b: *mut u32);
    glDeleteBuffers(n: i32, b: *const u32);
    glBindBuffer(kind: u32, b: u32);
    glBufferData(kind: u32, size: isize, data: *const u8, usage: u32);
    glCreateShader(kind: u32) -> u32;
    glShaderSource(shader: u32, n: i32, text: *const *const u8, len: *const i32);
    glCompileShader(shader: u32);
    glGetShaderiv(shader: u32, param: u32, value: *mut i32);
    glGetShaderInfoLog(shader: u32, max: i32, len: *mut i32, data: *mut c_char);
    glDeleteShader(shader: u32);
    glCreateProgram() -> u32;
    glAttachShader(program: u32, shader: u32);
    glLinkProgram(program: u32);
    glGetProgramiv(program: u32, param: u32, value: *mut i32);
    glGetProgramInfoLog(program: u32, max: i32, len: *mut i32, data: *mut c_char);
    glDeleteProgram(program: u32);
    glUseProgram(program: u32);
    glGetUniformLocation(program: u32, name: *const c_char) -> i32;
    glUniform1i(location: i32, value: i32);
    glUniform2f(location: i32, x: f32, y: f32);
    glUniform4f(location: i32, x: f32, y: f32, z: f32, w: f32);
    glDrawArraysInstanced(mode: u32, first: i32, count: i32, instances: i32);
    glFlush();
    glFinish();
);
library!(c"libgtk-4.so.1",
    gtk_init_check() -> i32;
    gdk_display_get_default() -> Ptr;
    gdk_display_create_gl_context(display: Ptr, error: Ptr) -> Ptr;
    gdk_gl_context_make_current(context: Ptr);
    gdk_gl_context_get_current() -> Ptr;
    gdk_gl_context_set_allowed_apis(context: Ptr, flags: u32);
    gdk_gl_context_set_required_version(context: Ptr, major: i32, minor: i32);
    gdk_gl_context_realize(context: Ptr, error: Ptr) -> i32;
    g_object_unref(context: Ptr);
);
library!(c"libEGL.so.1",
    eglGetPlatformDisplay(platform: u32, display: Ptr, attrs: Ptr) -> Ptr;
    eglInitialize(display: Ptr, major: Ptr, minor: Ptr) -> u32;
    eglBindAPI(api: u32) -> u32;
    eglCreateContext(display: Ptr, config: Ptr, shared: Ptr, attrs: *const i32) -> Ptr;
    eglMakeCurrent(display: Ptr, draw: Ptr, read: Ptr, context: Ptr) -> u32;
    eglDestroyContext(display: Ptr, context: Ptr) -> u32;
    eglTerminate(display: Ptr) -> u32;
);

const TEX: u32 = 0x0de1;
const BUFFER: u32 = 0x8c2a;
const FBO: u32 = 0x8d40;
const COLOR: u32 = 0x8ce0;
const BGRA: u32 = 0x80e1;
const BYTE: u32 = 0x1401;
const UNIT: u32 = 0x84c0;
const SCISSOR: u32 = 0x0c11;
const BLEND: u32 = 0x0be2;

#[derive(Debug)]
struct Context {
    display: Ptr,
    gl: Ptr,
    vao: u32,
    framebuffer: u32,
}
impl Context {
    fn bind(&self) {
        // SAFETY: GL objects are Rc-bound to the UI thread and context.
        unsafe {
            if self.display.is_null() {
                if gdk_gl_context_get_current() != self.gl {
                    gdk_gl_context_make_current(self.gl);
                }
            } else {
                eglMakeCurrent(self.display, ptr::null_mut(), ptr::null_mut(), self.gl);
            }
        }
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            if self.display.is_null() {
                g_object_unref(self.gl);
            } else {
                eglMakeCurrent(self.display, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
                eglDestroyContext(self.display, self.gl);
                eglTerminate(self.display);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Device(Rc<Context>);
#[derive(Debug, Clone, Copy)]
pub enum PixelFormat {
    R8,
    Bgra8,
    Rgba8,
}
#[derive(Debug)]
pub struct Texture {
    device: Device,
    id: u32,
    format: u32,
    pub width: usize,
    pub height: usize,
    /// It is a device's screen, which is drawn smaller than it is: how round
    /// its corners are, from the top left clockwise, in its own pixels.
    screen: Option<Cell<[f32; 4]>>,
}
#[derive(Debug)]
pub enum Target<'a> {
    Borrowed(&'a Texture),
    Texture(&'a Texture),
}
#[derive(Debug)]
pub struct Library;
#[derive(Debug)]
pub struct Pipeline {
    device: Device,
    program: u32,
    blend: bool,
    uniforms: [i32; 7],
}
#[derive(Debug)]
pub struct Encoder {
    uniforms: [i32; 7],
}
#[derive(Debug)]
pub struct Buffer {
    device: Option<Device>,
    id: u32,
    texture: u32,
    len: usize,
    copy: Vec<u8>,
}
#[derive(Debug)]
pub struct Frame(Device);

pub fn bytes_of(words: &[u32]) -> &[u8] {
    // SAFETY: u32 has no padding. The slice borrows words.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), size_of_val(words)) }
}

impl Device {
    pub fn new() -> Result<Self, String> {
        if handle(c"libGL.so.1") == 0 {
            return Err("OpenGL 3.3 is required".into());
        }
        let null = ptr::null_mut();
        // SAFETY: use GTK's share group when initialized. A standalone
        // render command uses Mesa's display-independent EGL platform.
        unsafe {
            // When a display is available, render and the App must use the
            // same driver. Different implementations round blended edges
            // differently even for identical glyph masks.
            let gdk = if handle(c"libgtk-4.so.1") != 0 && gtk_init_check() != 0 {
                gdk_display_get_default()
            } else {
                null
            };
            let (display, gl) = if gdk.is_null() {
                if handle(c"libEGL.so.1") == 0 {
                    return Err("EGL unavailable".into());
                }
                let display = eglGetPlatformDisplay(0x31dd, null, null);
                if display.is_null() || eglInitialize(display, null, null) == 0 || eglBindAPI(0x30a2) == 0 {
                    return Err("cannot start EGL for offscreen drawing".into());
                }
                let gl = eglCreateContext(display, null, null, [0x3098, 3, 0x30fb, 3, 0x3038].as_ptr());
                if gl.is_null() || eglMakeCurrent(display, null, null, gl) == 0 {
                    eglTerminate(display);
                    return Err("cannot create an OpenGL 3.3 context".into());
                }
                (display, gl)
            } else {
                let gl = gdk_display_create_gl_context(gdk, null);
                if gl.is_null() {
                    return Err("cannot create a GDK OpenGL context".into());
                }
                gdk_gl_context_set_allowed_apis(gl, 1);
                gdk_gl_context_set_required_version(gl, 3, 3);
                if gdk_gl_context_realize(gl, null) == 0 {
                    g_object_unref(gl);
                    return Err("OpenGL 3.3 unavailable".into());
                }
                gdk_gl_context_make_current(gl);
                (null, gl)
            };
            let (mut vao, mut framebuffer) = (0, 0);
            glGenVertexArrays(1, &mut vao);
            glGenFramebuffers(1, &mut framebuffer);
            glPixelStorei(0xcf5, 1);
            glDisable(0xbd0);
            Ok(Self(Rc::new(Context {
                display,
                gl,
                vao,
                framebuffer,
            })))
        }
    }

    pub fn library(&self, _: &str) -> Result<Library, String> {
        Ok(Library)
    }

    pub fn pipeline(
        &self,
        _: &Library,
        vertex: &str,
        _: &str,
        _: PixelFormat,
        blend: bool,
    ) -> Result<Pipeline, String> {
        let kind = match vertex {
            "whole" => "GRID",
            "place" => "INK",
            "picture" => "IMAGE",
            _ => return Err("unknown shader".into()),
        };
        self.0.bind();
        // SAFETY: shader byte lengths exclude the terminator. Logs are
        // bounded and stored in zeroed arrays.
        unsafe {
            let program = glCreateProgram();
            for (ty, stage) in [(0x8b31, "VERTEX"), (0x8b30, "FRAGMENT")] {
                let code = format!(
                    "#version 330 core\n#define {stage}\n#define {kind}\n{}",
                    include_str!("scene.glsl")
                );
                let shader = glCreateShader(ty);
                glShaderSource(shader, 1, &code.as_ptr(), &(code.len() as i32));
                glCompileShader(shader);
                let mut ok = 0;
                glGetShaderiv(shader, 0x8b81, &mut ok);
                if ok == 0 {
                    let mut log = [0; 1024];
                    glGetShaderInfoLog(shader, 1023, ptr::null_mut(), log.as_mut_ptr());
                    glDeleteShader(shader);
                    glDeleteProgram(program);
                    return Err(text(log.as_ptr()));
                }
                glAttachShader(program, shader);
                glDeleteShader(shader);
            }
            glLinkProgram(program);
            let mut ok = 0;
            glGetProgramiv(program, 0x8b82, &mut ok);
            if ok == 0 {
                let mut log = [0; 1024];
                glGetProgramInfoLog(program, 1023, ptr::null_mut(), log.as_mut_ptr());
                glDeleteProgram(program);
                return Err(text(log.as_ptr()));
            }
            glUseProgram(program);
            for (i, n) in [c"mono", c"colorAtlas", c"words"].into_iter().enumerate() {
                glUniform1i(glGetUniformLocation(program, n.as_ptr()), i as i32);
            }
            let uniforms = [c"start", c"viewport", c"origin", c"cell", c"columns", c"device", c"rounds"]
                .map(|n| glGetUniformLocation(program, n.as_ptr()));
            Ok(Pipeline {
                device: self.clone(),
                program,
                blend,
                uniforms,
            })
        }
    }

    pub fn texture(&self, format: PixelFormat, width: usize, height: usize, _: bool) -> Result<Texture, String> {
        self.0.bind();
        let (internal, rgba) = match format {
            PixelFormat::R8 => (0x8229, 0x1903),
            PixelFormat::Rgba8 => (0x8058, 0x1908),
            PixelFormat::Bgra8 => (0x8058, BGRA),
        };
        let mut id = 0;
        if width == 0 || height == 0 || width.max(height) > 32768 {
            return Err("invalid texture size".into());
        }
        unsafe {
            glGenTextures(1, &mut id);
            glBindTexture(TEX, id);
            glTexImage2D(
                TEX,
                0,
                internal,
                width as i32,
                height as i32,
                0,
                rgba,
                BYTE,
                ptr::null(),
            );
            for p in [0x2800, 0x2801] {
                glTexParameteri(TEX, p, 0x2601);
            }
            for p in [0x2802, 0x2803] {
                glTexParameteri(TEX, p, 0x812f);
            }
            if glGetError() != 0 {
                glDeleteTextures(1, &id);
                return Err(format!("cannot allocate {width} × {height} texture"));
            }
        }
        Ok(Texture {
            device: self.clone(),
            id,
            format: rgba,
            width,
            height,
            screen: None,
        })
    }

    /// A texture for a device's screen, which gets one picture after the other
    /// ([`Texture::renew`]) and is drawn as small as it stands.
    pub fn screen(&self, width: usize, height: usize) -> Result<Texture, String> {
        let mut texture = self.texture(PixelFormat::Rgba8, width, height, false)?;
        texture.screen = Some(Cell::default());
        // SAFETY: a live texture of this context, bound here.
        unsafe {
            glBindTexture(TEX, texture.id);
            // Smaller by halves, and between two of them where it is needed.
            glTexParameteri(TEX, 0x2801, 0x2703);
        }
        Ok(texture)
    }

    pub fn buffer(&self, len: usize) -> Result<Buffer, String> {
        self.0.bind();
        let (mut id, mut texture) = (0, 0);
        unsafe {
            glGenBuffers(1, &mut id);
            glGenTextures(1, &mut texture);
        }
        Ok(Buffer {
            device: Some(self.clone()),
            id,
            texture,
            len,
            copy: Vec::new(),
        })
    }

    pub fn frame(&self, target: Target<'_>, clear: [f64; 4], draw: impl FnOnce(&mut Encoder)) -> Result<Frame, String> {
        let (Target::Texture(t) | Target::Borrowed(t)) = target;
        self.0.bind();
        unsafe {
            glBindVertexArray(self.0.vao);
            glBindFramebuffer(FBO, self.0.framebuffer);
            glFramebufferTexture2D(FBO, COLOR, TEX, t.id, 0);
            if glCheckFramebufferStatus(FBO) != 0x8cd5 {
                return Err("incomplete display framebuffer".into());
            }
            glViewport(0, 0, t.width as i32, t.height as i32);
            glEnable(SCISSOR);
            glScissor(0, 0, t.width as i32, t.height as i32);
            glBlendFunc(1, 0x303);
            let [r, g, b, a] = clear.map(|v| v as f32);
            glClearColor(r, g, b, a);
            glClear(0x4000);
        }
        draw(&mut Encoder { uniforms: [-1; 7] });
        Ok(Frame(self.clone()))
    }
}

impl Texture {
    pub fn write(&self, x: usize, y: usize, w: usize, h: usize, pixels: &[u8]) {
        let bytes = if self.format == 0x1903 { 1 } else { 4 };
        assert!(
            x.saturating_add(w) <= self.width && y.saturating_add(h) <= self.height && pixels.len() >= w * h * bytes
        );
        self.device.0.bind();
        // SAFETY: bounds and bytes per pixel checked above.
        unsafe {
            glBindTexture(TEX, self.id);
            glTexSubImage2D(
                TEX,
                0,
                x as i32,
                y as i32,
                w as i32,
                h as i32,
                self.format,
                BYTE,
                pixels.as_ptr(),
            );
        }
    }
    /// Has a device's screen show the next picture.
    ///
    /// # Safety
    /// `pixels` leads to as many bytes as it has, four to a pixel and row after
    /// row, which another program may write to meanwhile.
    pub unsafe fn renew(&self, pixels: *const u8) {
        self.device.0.bind();
        // SAFETY: the driver copies what the caller vouches for before it
        // returns.
        unsafe {
            glBindTexture(TEX, self.id);
            glTexSubImage2D(TEX, 0, 0, 0, self.width as i32, self.height as i32, self.format, BYTE, pixels);
            glGenerateMipmap(TEX);
        }
    }
    pub fn rounds(&self, corners: [f32; 4]) {
        if let Some(screen) = &self.screen {
            screen.set(corners);
        }
    }
    pub fn read(&self) -> Vec<u8> {
        self.device.0.bind();
        let mut data = vec![0; self.width * self.height * 4];
        unsafe {
            glBindTexture(TEX, self.id);
            glGetTexImage(TEX, 0, BGRA, BYTE, data.as_mut_ptr());
        }
        data
    }
    pub(super) fn copy(&self) -> Buffer {
        Buffer {
            device: None,
            id: 0,
            texture: 0,
            len: self.width * self.height * 4,
            copy: self.read(),
        }
    }
    // Called from GtkGLArea::render with GTK's framebuffer bound.
    pub(super) fn present(&self) {
        unsafe {
            let mut viewport = [0i32; 4];
            glGetIntegerv(0x0ba2, viewport.as_mut_ptr());
            let mut source = 0;
            glGenFramebuffers(1, &mut source);
            glBindFramebuffer(0x8ca8, source);
            glFramebufferTexture2D(0x8ca8, COLOR, TEX, self.id, 0);
            glDisable(SCISSOR);
            glBlitFramebuffer(
                0,
                0,
                self.width as i32,
                self.height as i32,
                0,
                viewport[3],
                viewport[2],
                0,
                0x4000,
                0x2601,
            );
            glBindFramebuffer(0x8ca8, 0);
            glDeleteFramebuffers(1, &source);
        }
    }
}

impl Buffer {
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn read(&self) -> Vec<u8> {
        self.copy.clone()
    }
    pub fn write(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        assert!(bytes.len() <= self.len);
        self.device.as_ref().unwrap().0.bind();
        // SAFETY: the driver copies the exact byte count before returning.
        unsafe {
            glBindBuffer(BUFFER, self.id);
            glBufferData(BUFFER, bytes.len() as isize, bytes.as_ptr(), 0x88e0);
            glBindTexture(BUFFER, self.texture);
            glTexBuffer(BUFFER, 0x8236, self.id);
        }
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        self.device.0.bind();
        unsafe {
            glDeleteTextures(1, &self.id);
        }
    }
}
impl Drop for Pipeline {
    fn drop(&mut self) {
        self.device.0.bind();
        unsafe {
            glDeleteProgram(self.program);
        }
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        if let Some(device) = &self.device {
            device.0.bind();
            unsafe {
                glDeleteTextures(1, &self.texture);
                glDeleteBuffers(1, &self.id);
            }
        }
    }
}
impl Frame {
    pub fn commit(&self) {
        self.0.0.bind();
        unsafe {
            glFlush();
        }
    }
    // Only explicit captures require the CPU to wait. BufferData
    // orphans the previous store while the GPU is still using it.
    pub fn wait(&self) {
        self.0.0.bind();
        unsafe {
            glFinish();
        }
    }
}

fn word(bytes: &[u8], n: usize) -> u32 {
    u32::from_ne_bytes(bytes[4 * n..4 * n + 4].try_into().unwrap())
}
impl Encoder {
    pub fn pipeline(&mut self, p: &Pipeline) {
        self.uniforms = p.uniforms;
        unsafe {
            glUseProgram(p.program);
            if p.blend {
                glEnable(BLEND);
            } else {
                glDisable(BLEND);
            }
        }
    }
    pub fn vertex_bytes(&mut self, _: usize, data: &[u8]) {
        unsafe {
            glUniform2f(
                self.uniforms[1],
                f32::from_bits(word(data, 0)),
                f32::from_bits(word(data, 1)),
            );
        }
    }
    pub fn fragment_bytes(&mut self, _: usize, data: &[u8]) {
        unsafe {
            glUniform2f(
                self.uniforms[2],
                f32::from_bits(word(data, 0)),
                f32::from_bits(word(data, 1)),
            );
            glUniform2f(
                self.uniforms[3],
                f32::from_bits(word(data, 2)),
                f32::from_bits(word(data, 3)),
            );
            glUniform1i(self.uniforms[4], word(data, 4) as i32);
        }
    }
    pub fn vertex_buffer(&mut self, _: usize, b: &Buffer, offset: usize) {
        unsafe {
            glActiveTexture(UNIT + 2);
            glBindTexture(BUFFER, b.texture);
            glUniform1i(self.uniforms[0], (offset / 4) as i32);
        }
    }
    pub fn fragment_buffer(&mut self, i: usize, b: &Buffer, offset: usize) {
        self.vertex_buffer(i, b, offset);
    }
    pub fn fragment_texture(&mut self, i: usize, t: &Texture) {
        unsafe {
            glActiveTexture(UNIT + i as u32);
            glBindTexture(TEX, t.id);
            // Only the shader of pictures knows of these.
            if i == 0 {
                glUniform1i(self.uniforms[5], i32::from(t.screen.is_some()));
                if let Some([x, y, z, w]) = t.screen.as_ref().map(Cell::get) {
                    glUniform4f(self.uniforms[6], x, y, z, w);
                }
            }
        }
    }
    pub fn scissor(&mut self, x: usize, y: usize, w: usize, h: usize) {
        unsafe {
            glScissor(x as i32, y as i32, w as i32, h as i32);
        }
    }
    pub fn triangles(&mut self, n: usize, count: usize) {
        unsafe {
            glDrawArraysInstanced(4, 0, n as i32, count as i32);
        }
    }
    pub fn strips(&mut self, n: usize, count: usize) {
        unsafe {
            glDrawArraysInstanced(5, 0, n as i32, count as i32);
        }
    }
}
