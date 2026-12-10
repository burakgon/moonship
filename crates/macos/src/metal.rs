//! Metal: the GPU, its textures and buffers, and render passes.

use std::ffi::c_void;

use crate::cf;
use crate::frameworks::os;
use crate::objc::{self, Encode, Id, Retained, methods};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLOrigin {
    pub x: usize,
    pub y: usize,
    pub z: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLSize {
    pub width: usize,
    pub height: usize,
    pub depth: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLRegion {
    pub origin: MTLOrigin,
    pub size: MTLSize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLClearColor {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLScissorRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

// SAFETY: the encodings `@encode` gives these structs.
unsafe impl Encode for MTLRegion {
    const ENCODING: &'static str = "{MTLRegion={MTLOrigin=QQQ}{MTLSize=QQQ}}";
}
// SAFETY: as above.
unsafe impl Encode for MTLOrigin {
    const ENCODING: &'static str = "{MTLOrigin=QQQ}";
}
// SAFETY: as above.
unsafe impl Encode for MTLSize {
    const ENCODING: &'static str = "{MTLSize=QQQ}";
}
// SAFETY: as above.
unsafe impl Encode for MTLClearColor {
    const ENCODING: &'static str = "{MTLClearColor=dddd}";
}
// SAFETY: as above.
unsafe impl Encode for MTLScissorRect {
    const ENCODING: &'static str = "{MTLScissorRect=QQQQ}";
}

/// How a texture's pixels are stored (`MTLPixelFormat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// One byte: coverage.
    R8 = 10,
    /// Four bytes: red, green, blue, alpha.
    Rgba8 = 70,
    /// Four bytes: blue, green, red, alpha.
    Bgra8 = 80,
}

const USAGE_SHADER_READ: usize = 0x1;
const USAGE_RENDER_TARGET: usize = 0x4;
const STORAGE_SHARED: usize = 0;
const LOAD_CLEAR: usize = 2;
const STORE_STORE: usize = 1;
const BLEND_ONE: usize = 1;
const BLEND_ONE_MINUS_SOURCE_ALPHA: usize = 5;
const TRIANGLE: usize = 3;
const TRIANGLE_STRIP: usize = 4;

methods! {
    fn new_command_queue() -> Id = Protocol c"MTLDevice" c"newCommandQueue";
    fn new_library(source: Id, options: Id, error: *mut Id) -> Id = Protocol c"MTLDevice" c"newLibraryWithSource:options:error:";
    fn new_pipeline(descriptor: Id, error: *mut Id) -> Id = Protocol c"MTLDevice" c"newRenderPipelineStateWithDescriptor:error:";
    fn new_texture(descriptor: Id) -> Id = Protocol c"MTLDevice" c"newTextureWithDescriptor:";
    fn new_buffer(length: usize, options: usize) -> Id = Protocol c"MTLDevice" c"newBufferWithLength:options:";
    fn new_function(name: Id) -> Id = Protocol c"MTLLibrary" c"newFunctionWithName:";
    fn set_vertex_function(function: Id) = Cluster c"MTLRenderPipelineDescriptor" c"setVertexFunction:";
    fn set_fragment_function(function: Id) = Cluster c"MTLRenderPipelineDescriptor" c"setFragmentFunction:";
    fn pipeline_color_attachments() -> Id = Cluster c"MTLRenderPipelineDescriptor" c"colorAttachments";
    fn pipeline_color_attachment(index: usize) -> Id = Instance c"MTLRenderPipelineColorAttachmentDescriptorArray" c"objectAtIndexedSubscript:";
    fn set_pixel_format(format: usize) = Cluster c"MTLRenderPipelineColorAttachmentDescriptor" c"setPixelFormat:";
    fn set_blending_enabled(enabled: bool) = Cluster c"MTLRenderPipelineColorAttachmentDescriptor" c"setBlendingEnabled:";
    fn set_source_rgb_blend_factor(factor: usize) = Cluster c"MTLRenderPipelineColorAttachmentDescriptor" c"setSourceRGBBlendFactor:";
    fn set_destination_rgb_blend_factor(factor: usize) = Cluster c"MTLRenderPipelineColorAttachmentDescriptor" c"setDestinationRGBBlendFactor:";
    fn set_source_alpha_blend_factor(factor: usize) = Cluster c"MTLRenderPipelineColorAttachmentDescriptor" c"setSourceAlphaBlendFactor:";
    fn set_destination_alpha_blend_factor(factor: usize) = Cluster c"MTLRenderPipelineColorAttachmentDescriptor" c"setDestinationAlphaBlendFactor:";
    fn texture_descriptor(format: usize, width: usize, height: usize, mipmapped: bool) -> Id = Class c"MTLTextureDescriptor" c"texture2DDescriptorWithPixelFormat:width:height:mipmapped:";
    fn set_usage(usage: usize) = Cluster c"MTLTextureDescriptor" c"setUsage:";
    fn set_storage_mode(mode: usize) = Cluster c"MTLTextureDescriptor" c"setStorageMode:";
    fn replace_region(region: MTLRegion, level: usize, bytes: *const c_void, bytes_per_row: usize) = Protocol c"MTLTexture" c"replaceRegion:mipmapLevel:withBytes:bytesPerRow:";
    fn get_bytes(bytes: *mut c_void, bytes_per_row: usize, region: MTLRegion, level: usize) = Protocol c"MTLTexture" c"getBytes:bytesPerRow:fromRegion:mipmapLevel:";
    fn texture_width() -> usize = Protocol c"MTLTexture" c"width";
    fn texture_height() -> usize = Protocol c"MTLTexture" c"height";
    fn contents() -> *mut c_void = Protocol c"MTLBuffer" c"contents";
    fn command_buffer() -> Id = Protocol c"MTLCommandQueue" c"commandBuffer";
    fn render_encoder(descriptor: Id) -> Id = Protocol c"MTLCommandBuffer" c"renderCommandEncoderWithDescriptor:";
    fn commit() = Protocol c"MTLCommandBuffer" c"commit";
    fn wait_until_completed() = Protocol c"MTLCommandBuffer" c"waitUntilCompleted";
    fn present_drawable(drawable: Id) = Protocol c"MTLCommandBuffer" c"presentDrawable:";
    fn blit_encoder() -> Id = Protocol c"MTLCommandBuffer" c"blitCommandEncoder";
    fn command_device() -> Id = Protocol c"MTLCommandBuffer" c"device";
    fn copy_texture_to_buffer(texture: Id, slice: usize, level: usize, origin: MTLOrigin, size: MTLSize, buffer: Id, offset: usize, bytes_per_row: usize, bytes_per_image: usize) = Protocol c"MTLBlitCommandEncoder" c"copyFromTexture:sourceSlice:sourceLevel:sourceOrigin:sourceSize:toBuffer:destinationOffset:destinationBytesPerRow:destinationBytesPerImage:";
    fn render_pass_descriptor() -> Id = Class c"MTLRenderPassDescriptor" c"renderPassDescriptor";
    fn pass_color_attachments() -> Id = Cluster c"MTLRenderPassDescriptor" c"colorAttachments";
    fn pass_color_attachment(index: usize) -> Id = Instance c"MTLRenderPassColorAttachmentDescriptorArray" c"objectAtIndexedSubscript:";
    fn set_texture(texture: Id) = Cluster c"MTLRenderPassColorAttachmentDescriptor" c"setTexture:";
    fn set_load_action(action: usize) = Cluster c"MTLRenderPassColorAttachmentDescriptor" c"setLoadAction:";
    fn set_store_action(action: usize) = Cluster c"MTLRenderPassColorAttachmentDescriptor" c"setStoreAction:";
    fn set_clear_color(color: MTLClearColor) = Cluster c"MTLRenderPassColorAttachmentDescriptor" c"setClearColor:";
    fn set_pipeline_state(state: Id) = Protocol c"MTLRenderCommandEncoder" c"setRenderPipelineState:";
    fn set_vertex_bytes(bytes: *const c_void, length: usize, index: usize) = Protocol c"MTLRenderCommandEncoder" c"setVertexBytes:length:atIndex:";
    fn set_vertex_buffer(buffer: Id, offset: usize, index: usize) = Protocol c"MTLRenderCommandEncoder" c"setVertexBuffer:offset:atIndex:";
    fn set_fragment_bytes(bytes: *const c_void, length: usize, index: usize) = Protocol c"MTLRenderCommandEncoder" c"setFragmentBytes:length:atIndex:";
    fn set_fragment_buffer(buffer: Id, offset: usize, index: usize) = Protocol c"MTLRenderCommandEncoder" c"setFragmentBuffer:offset:atIndex:";
    fn set_fragment_texture(texture: Id, index: usize) = Protocol c"MTLRenderCommandEncoder" c"setFragmentTexture:atIndex:";
    fn set_scissor_rect(rect: MTLScissorRect) = Protocol c"MTLRenderCommandEncoder" c"setScissorRect:";
    fn draw_primitives(kind: usize, start: usize, count: usize, instances: usize) = Protocol c"MTLRenderCommandEncoder" c"drawPrimitives:vertexStart:vertexCount:instanceCount:";
    fn end_encoding() = Protocol c"MTLCommandEncoder" c"endEncoding";
}

/// Words as the bytes they are made of, as the GPU reads them.
pub fn bytes_of(words: &[u32]) -> &[u8] {
    // SAFETY: a u32 has no padding, and any byte may be read.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), std::mem::size_of_val(words)) }
}

/// The GPU, and the queue its work is sent through.
#[derive(Debug, Clone)]
pub struct Device {
    device: Retained,
    queue: Retained,
}

/// Compiled shaders.
#[derive(Debug)]
pub struct Library(Retained);

/// A vertex and a fragment function, drawing into one pixel format.
#[derive(Debug)]
pub struct Pipeline(Retained);

/// An image the GPU reads or draws into, its memory shared with the CPU.
#[derive(Debug)]
pub struct Texture {
    texture: Retained,
    pub width: usize,
    pub height: usize,
    format: PixelFormat,
}

/// Memory shared by the CPU and the GPU.
#[derive(Debug)]
pub struct Buffer {
    buffer: Retained,
    len: usize,
}

/// A render pass being recorded.
#[derive(Debug)]
pub struct Encoder {
    encoder: Id,
}

/// The work of a frame, sent once committed.
#[derive(Debug)]
pub struct Frame {
    commands: Retained,
}

/// What a render pass draws into: a texture of this side's, or one of the
/// window's (a drawable's).
#[derive(Debug, Clone, Copy)]
pub enum Target<'a> {
    Texture(&'a Texture),
    /// An `id<MTLTexture>` that something else keeps alive.
    Borrowed(Id),
}

impl Device {
    /// The `id<MTLDevice>`, which a window's layer draws with.
    pub fn id(&self) -> Id {
        self.device.id()
    }

    pub fn new() -> Result<Device, String> {
        let os = os()?;
        // SAFETY: the function returns a retained device, or nil.
        let device = unsafe { Retained::take((os.metal.MTLCreateSystemDefaultDevice)()) }.ok_or("no GPU")?;
        // SAFETY: a device, which returns a retained queue.
        let queue = unsafe { Retained::take(new_command_queue(device.id())) }.ok_or("no command queue")?;
        Ok(Device { device, queue })
    }

    /// Compiles Metal Shading Language source.
    pub fn library(&self, source: &str) -> Result<Library, String> {
        let source = cf::string(source)?;
        let mut error: Id = std::ptr::null_mut();
        // SAFETY: a device, a string, no options, and where to put an error.
        let library = objc::autoreleasepool(|| unsafe {
            let library = new_library(self.device.id(), source.as_id(), std::ptr::null_mut(), &mut error);
            if library.is_null() { Err(cf::error_text(error)) } else { Ok(library) }
        })?;
        // SAFETY: a `new` method's result is owned.
        Ok(Library(unsafe { Retained::take(library) }.ok_or("no library")?))
    }

    /// A pipeline of two functions of `library`, drawing into `format`;
    /// with `blend`, what it draws is premultiplied and laid over what is
    /// there.
    pub fn pipeline(&self, library: &Library, vertex: &str, fragment: &str, format: PixelFormat, blend: bool) -> Result<Pipeline, String> {
        let function = |name: &str| -> Result<Retained, String> {
            let name_string = cf::string(name)?;
            // SAFETY: a library and a string; a `new` method's result is owned.
            unsafe { Retained::take(new_function(library.0.id(), name_string.as_id())) }.ok_or_else(|| format!("no function {name}"))
        };
        let (vertex, fragment) = (function(vertex)?, function(fragment)?);
        let class = objc::class(c"MTLRenderPipelineDescriptor").ok_or("no MTLRenderPipelineDescriptor")?;
        // SAFETY: alloc and init make a descriptor this side owns.
        let descriptor = unsafe { Retained::take(cf::init(cf::alloc(class))) }.ok_or("no pipeline descriptor")?;
        let mut error: Id = std::ptr::null_mut();
        let state = objc::autoreleasepool(|| {
            // SAFETY: a descriptor, its first color attachment, and the
            // values these methods take.
            unsafe {
                set_vertex_function(descriptor.id(), vertex.id());
                set_fragment_function(descriptor.id(), fragment.id());
                let attachment = pipeline_color_attachment(pipeline_color_attachments(descriptor.id()), 0);
                set_pixel_format(attachment, format as usize);
                set_blending_enabled(attachment, blend);
                if blend {
                    set_source_rgb_blend_factor(attachment, BLEND_ONE);
                    set_source_alpha_blend_factor(attachment, BLEND_ONE);
                    set_destination_rgb_blend_factor(attachment, BLEND_ONE_MINUS_SOURCE_ALPHA);
                    set_destination_alpha_blend_factor(attachment, BLEND_ONE_MINUS_SOURCE_ALPHA);
                }
                let state = new_pipeline(self.device.id(), descriptor.id(), &mut error);
                if state.is_null() { Err(cf::error_text(error)) } else { Ok(state) }
            }
        })?;
        // SAFETY: a `new` method's result is owned.
        Ok(Pipeline(unsafe { Retained::take(state) }.ok_or("no pipeline")?))
    }

    /// A texture the GPU samples, or draws into if `target`.
    pub fn texture(&self, format: PixelFormat, width: usize, height: usize, target: bool) -> Result<Texture, String> {
        let class = objc::class(c"MTLTextureDescriptor").ok_or("no MTLTextureDescriptor")?;
        let texture = objc::autoreleasepool(|| {
            // SAFETY: the class method returns an autoreleased descriptor,
            // used before the pool drains; a `new` method's result is owned.
            unsafe {
                let descriptor = texture_descriptor(class, format as usize, width.max(1), height.max(1), false);
                set_usage(descriptor, if target { USAGE_RENDER_TARGET | USAGE_SHADER_READ } else { USAGE_SHADER_READ });
                set_storage_mode(descriptor, STORAGE_SHARED);
                Retained::take(new_texture(self.device.id(), descriptor))
            }
        })
        .ok_or("no texture")?;
        Ok(Texture { texture, width: width.max(1), height: height.max(1), format })
    }

    /// A buffer of `len` bytes.
    pub fn buffer(&self, len: usize) -> Result<Buffer, String> {
        // SAFETY: a device; shared storage; a `new` method's result is owned.
        let buffer = unsafe { Retained::take(new_buffer(self.device.id(), len.max(16), STORAGE_SHARED)) }.ok_or("no buffer")?;
        Ok(Buffer { buffer, len: len.max(16) })
    }

    /// Records a render pass into `target`, cleared first to `clear`.
    pub fn frame(&self, target: Target<'_>, clear: [f64; 4], draw: impl FnOnce(&mut Encoder)) -> Result<Frame, String> {
        let class = objc::class(c"MTLRenderPassDescriptor").ok_or("no MTLRenderPassDescriptor")?;
        let texture = match target {
            Target::Texture(t) => t.texture.id(),
            Target::Borrowed(t) => t,
        };
        objc::autoreleasepool(|| {
            // SAFETY: the queue makes an autoreleased command buffer, kept
            // past the pool by retaining it; the descriptor and encoder are
            // used within the pool.
            unsafe {
                let commands = Retained::retain(command_buffer(self.queue.id())).ok_or("no command buffer")?;
                let pass = render_pass_descriptor(class);
                let attachment = pass_color_attachment(pass_color_attachments(pass), 0);
                set_texture(attachment, texture);
                set_load_action(attachment, LOAD_CLEAR);
                set_store_action(attachment, STORE_STORE);
                set_clear_color(attachment, MTLClearColor { red: clear[0], green: clear[1], blue: clear[2], alpha: clear[3] });
                let encoder = render_encoder(commands.id(), pass);
                if encoder.is_null() {
                    return Err("no render encoder".to_string());
                }
                let mut encoder = Encoder { encoder };
                draw(&mut encoder);
                end_encoding(encoder.encoder);
                Ok(Frame { commands })
            }
        })
    }
}

impl Texture {
    /// Bytes per pixel.
    fn bytes(&self) -> usize {
        match self.format {
            PixelFormat::R8 => 1,
            PixelFormat::Rgba8 | PixelFormat::Bgra8 => 4,
        }
    }

    /// Writes rows of pixels into a rectangle of the texture.
    pub fn write(&self, x: usize, y: usize, width: usize, height: usize, pixels: &[u8]) {
        let bytes_per_row = width * self.bytes();
        assert!(x + width <= self.width && y + height <= self.height, "within the texture");
        assert_eq!(pixels.len(), bytes_per_row * height, "one row of pixels for each");
        if width == 0 || height == 0 {
            return;
        }
        let region = MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width, height, depth: 1 } };
        // SAFETY: the rectangle lies within the texture, and `pixels` holds
        // it whole.
        unsafe { replace_region(self.texture.id(), region, 0, pixels.as_ptr().cast(), bytes_per_row) }
    }

    /// Every pixel, rows top to bottom.
    pub fn read(&self) -> Vec<u8> {
        let bytes_per_row = self.width * self.bytes();
        let mut pixels = vec![0; bytes_per_row * self.height];
        let region = MTLRegion { origin: MTLOrigin::default(), size: MTLSize { width: self.width, height: self.height, depth: 1 } };
        // SAFETY: room for the whole texture.
        unsafe { get_bytes(self.texture.id(), pixels.as_mut_ptr().cast(), bytes_per_row, region, 0) };
        pixels
    }

    pub fn id(&self) -> Id {
        self.texture.id()
    }
}

/// The size of a texture this side does not own.
///
/// # Safety
/// `texture` must be a live `id<MTLTexture>`.
pub unsafe fn texture_size(texture: Id) -> (usize, usize) {
    // SAFETY: a live texture.
    unsafe { (texture_width(texture), texture_height(texture)) }
}

/// Every pixel of a BGRA texture this side does not own.
///
/// # Safety
/// `texture` must be a live `id<MTLTexture>` of four bytes a pixel that
/// the CPU may read.
pub unsafe fn read_texture(texture: Id) -> (usize, usize, Vec<u8>) {
    // SAFETY: a live texture.
    let (width, height) = unsafe { texture_size(texture) };
    let mut pixels = vec![0; width * height * 4];
    let region = MTLRegion { origin: MTLOrigin::default(), size: MTLSize { width, height, depth: 1 } };
    // SAFETY: room for the whole texture.
    unsafe { get_bytes(texture, pixels.as_mut_ptr().cast(), width * 4, region, 0) };
    (width, height, pixels)
}

impl Buffer {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The buffer's bytes, once the GPU is done with it.
    pub fn read(&self) -> Vec<u8> {
        // SAFETY: shared memory of `len` bytes, which the GPU is done with.
        unsafe { std::slice::from_raw_parts(contents(self.buffer.id()).cast::<u8>(), self.len) }.to_vec()
    }

    /// Copies `bytes` to the start of the buffer.
    pub fn write(&mut self, bytes: &[u8]) {
        assert!(bytes.len() <= self.len, "within the buffer");
        // SAFETY: shared memory of `len` bytes, which the GPU is not using
        // while this side holds the buffer mutably.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), contents(self.buffer.id()).cast::<u8>(), bytes.len()) }
    }
}

impl Encoder {
    pub fn pipeline(&mut self, pipeline: &Pipeline) {
        // SAFETY: a live encoder and pipeline.
        unsafe { set_pipeline_state(self.encoder, pipeline.0.id()) }
    }

    /// Small data, at most 4 KB, copied into the pass.
    pub fn vertex_bytes(&mut self, index: usize, bytes: &[u8]) {
        assert!(bytes.len() <= 4096, "setVertexBytes takes at most 4 KB");
        // SAFETY: a live encoder; Metal copies the bytes.
        unsafe { set_vertex_bytes(self.encoder, bytes.as_ptr().cast(), bytes.len(), index) }
    }

    pub fn fragment_bytes(&mut self, index: usize, bytes: &[u8]) {
        assert!(bytes.len() <= 4096, "setFragmentBytes takes at most 4 KB");
        // SAFETY: a live encoder; Metal copies the bytes.
        unsafe { set_fragment_bytes(self.encoder, bytes.as_ptr().cast(), bytes.len(), index) }
    }

    /// A buffer, from `offset` bytes on.
    pub fn vertex_buffer(&mut self, index: usize, buffer: &Buffer, offset: usize) {
        assert!(offset <= buffer.len, "within the buffer");
        // SAFETY: a live encoder and buffer, and an offset within it.
        unsafe { set_vertex_buffer(self.encoder, buffer.buffer.id(), offset, index) }
    }

    pub fn fragment_buffer(&mut self, index: usize, buffer: &Buffer, offset: usize) {
        assert!(offset <= buffer.len, "within the buffer");
        // SAFETY: a live encoder and buffer, and an offset within it.
        unsafe { set_fragment_buffer(self.encoder, buffer.buffer.id(), offset, index) }
    }

    pub fn fragment_texture(&mut self, index: usize, texture: &Texture) {
        // SAFETY: a live encoder and texture.
        unsafe { set_fragment_texture(self.encoder, texture.texture.id(), index) }
    }

    /// Draws only within a rectangle of the target, in pixels.
    pub fn scissor(&mut self, x: usize, y: usize, width: usize, height: usize) {
        // SAFETY: a live encoder; Metal requires the rectangle within the
        // target, which the caller keeps it.
        unsafe { set_scissor_rect(self.encoder, MTLScissorRect { x, y, width, height }) }
    }

    pub fn triangles(&mut self, vertices: usize, instances: usize) {
        if vertices > 0 && instances > 0 {
            // SAFETY: a live encoder with a pipeline set.
            unsafe { draw_primitives(self.encoder, TRIANGLE, 0, vertices, instances) }
        }
    }

    pub fn strips(&mut self, vertices: usize, instances: usize) {
        if vertices > 0 && instances > 0 {
            // SAFETY: a live encoder with a pipeline set.
            unsafe { draw_primitives(self.encoder, TRIANGLE_STRIP, 0, vertices, instances) }
        }
    }
}

impl Frame {
    /// Copies the pixels the frame draws into `texture`, a target four
    /// bytes a pixel, into a buffer to be read once the frame is done.
    ///
    /// # Safety
    /// `texture` must be a live `id<MTLTexture>` of `width` by `height`
    /// pixels that the GPU may read, and the frame not yet committed.
    pub unsafe fn copy(&self, texture: Id, width: usize, height: usize) -> Result<Buffer, String> {
        let len = width * height * 4;
        // SAFETY: a live command buffer's device; shared storage; a `new`
        // method's result is owned.
        let buffer = unsafe { Retained::take(new_buffer(command_device(self.commands.id()), len.max(16), STORAGE_SHARED)) }.ok_or("no buffer")?;
        let buffer = Buffer { buffer, len: len.max(16) };
        objc::autoreleasepool(|| {
            // SAFETY: a command buffer not yet committed makes an
            // autoreleased encoder, used and ended within the pool; the
            // region lies within the texture and the buffer holds it.
            unsafe {
                let blit = blit_encoder(self.commands.id());
                if blit.is_null() {
                    return Err("no blit encoder".to_string());
                }
                let (origin, size) = (MTLOrigin { x: 0, y: 0, z: 0 }, MTLSize { width, height, depth: 1 });
                copy_texture_to_buffer(blit, texture, 0, 0, origin, size, buffer.buffer.id(), 0, width * 4, width * height * 4);
                end_encoding(blit);
                Ok(())
            }
        })?;
        Ok(buffer)
    }

    /// Shows a window's drawable once the frame is drawn.
    ///
    /// # Safety
    /// `drawable` must be a live `id<CAMetalDrawable>`.
    pub unsafe fn present(&self, drawable: Id) {
        // SAFETY: a live command buffer and drawable.
        unsafe { present_drawable(self.commands.id(), drawable) }
    }

    pub fn commit(&self) {
        // SAFETY: a live command buffer, committed once.
        unsafe { commit(self.commands.id()) }
    }

    pub fn wait(&self) {
        // SAFETY: a live, committed command buffer.
        unsafe { wait_until_completed(self.commands.id()) }
    }
}
