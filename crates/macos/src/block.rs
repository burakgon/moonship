//! Minimal Objective-C block ABI, per Clang's Block Implementation
//! Specification (`Block-ABI-Apple`).
//!
//! An Objective-C block starts with a 32-byte [`Header`] whose `isa` names its
//! storage class (`_NSConcreteGlobalBlock` for stateless static blocks,
//! `_NSConcreteStackBlock` for capturing blocks copied to `_NSConcreteMallocBlock`
//! by libclosure's `_Block_copy`). Every block carries `BLOCK_HAS_SIGNATURE`
//! so Foundation and XPC can inspect its Objective-C type encoding.

use std::ffi::{CStr, c_char, c_void};
use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

use crate::objc::Encode;

/// `BLOCK_HAS_COPY_DISPOSE`: the descriptor includes `copy` and `dispose`.
const HAS_COPY_DISPOSE: i32 = 1 << 25;
/// `BLOCK_IS_GLOBAL`: stateless block; `_Block_copy` and `_Block_release` are no-ops.
const IS_GLOBAL: i32 = 1 << 28;
/// `BLOCK_HAS_SIGNATURE`: the descriptor carries an Objective-C type encoding.
const HAS_SIGNATURE: i32 = 1 << 30;

unsafe extern "C" {
    #[doc(hidden)]
    pub static _NSConcreteGlobalBlock: u8;
    static _NSConcreteStackBlock: u8;
    fn _Block_copy(block: *const c_void) -> *mut c_void;
    fn _Block_release(block: *const c_void);
}

/// A pointer to an Objective-C block (`@?`), for passing to or receiving from
/// Objective-C methods. Null is nil.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockPtr(pub *const c_void);

// SAFETY: Objective-C encodes every block pointer as `@?`.
unsafe impl Encode for BlockPtr {
    const ENCODING: &'static str = "@?";
}

// SAFETY: block pointers passed to/from Objective-C are opaque handles;
// callers ensure thread safety of the underlying block when calling it.
unsafe impl Send for BlockPtr {}
// SAFETY: as above.
unsafe impl Sync for BlockPtr {}

impl BlockPtr {
    pub const NULL: BlockPtr = BlockPtr(std::ptr::null());

    pub fn is_null(self) -> bool {
        self.0.is_null()
    }

    /// Calls this Objective-C block with `args` and returns `R`.
    ///
    /// # Safety
    /// `self` must be a live, non-null block whose invoke function takes `A`
    /// and returns `R`.
    pub unsafe fn call<A: BlockArgs, R: Encode>(self, args: A) -> R {
        // SAFETY: the caller guarantees `self` is a live block of this type.
        unsafe { args.call(self) }
    }

    /// The Objective-C type encoding in this block's descriptor, if
    /// `BLOCK_HAS_SIGNATURE` is set.
    ///
    /// # Safety
    /// `self` must be null or a live Objective-C block.
    pub unsafe fn signature(self) -> Option<&'static CStr> {
        if self.0.is_null() {
            return None;
        }
        // SAFETY: every block starts with `Header`, and its `descriptor` layout
        // is determined by `HAS_COPY_DISPOSE` and `HAS_SIGNATURE`.
        unsafe {
            let header = &*self.0.cast::<Header>();
            if header.flags & HAS_SIGNATURE == 0 || header.descriptor.is_null() {
                return None;
            }
            let sig = if header.flags & HAS_COPY_DISPOSE != 0 {
                (*header.descriptor.cast::<CopyDescriptor>()).signature
            } else {
                (*header.descriptor.cast::<GlobalDescriptor>()).signature
            };
            (!sig.is_null()).then(|| CStr::from_ptr(sig))
        }
    }
}

/// The prefix every Objective-C block begins with (`Block_literal_1`).
#[repr(C)]
#[derive(Debug)]
#[doc(hidden)]
pub struct Header {
    pub isa: *const c_void,
    pub flags: i32,
    pub reserved: i32,
    pub invoke: *const c_void,
    pub descriptor: *const c_void,
}

/// `Block_descriptor_1` + `Block_descriptor_3` for a global block with no
/// copy/dispose helpers and `BLOCK_HAS_SIGNATURE`. `Block_descriptor_3`
/// ends in a layout, null here as Clang leaves it without
/// `BLOCK_HAS_EXTENDED_LAYOUT`, and read by libclosure's `_Block_layout`.
#[repr(C)]
#[derive(Debug)]
#[doc(hidden)]
pub struct GlobalDescriptor {
    reserved: usize,
    size: usize,
    signature: *const c_char,
    layout: *const c_char,
}

// SAFETY: holds only immutable integers and a pointer to static bytes.
unsafe impl Sync for GlobalDescriptor {}

/// `Block_descriptor_1` + `Block_descriptor_2` + `Block_descriptor_3` for a
/// capturing block with `BLOCK_HAS_COPY_DISPOSE | BLOCK_HAS_SIGNATURE`.
#[repr(C)]
struct CopyDescriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut c_void, *const c_void),
    dispose: unsafe extern "C" fn(*mut c_void),
    signature: *const c_char,
    layout: *const c_char,
}

// SAFETY: holds only immutable integers, function pointers and static bytes.
unsafe impl Sync for CopyDescriptor {}

/// A NUL-terminated Objective-C type encoding for a block's invoke signature,
/// e.g. `v@?B@` for `void (^)(BOOL, NSError *)`.
#[repr(C)]
#[derive(Debug)]
#[doc(hidden)]
pub struct Encoding([u8; 64]);

impl Encoding {
    const fn new(parts: &[&str]) -> Self {
        let mut buf = [0u8; 64];
        let mut at = 0;
        let mut p = 0;
        while p < parts.len() {
            let bytes = parts[p].as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                assert!(at + 1 < buf.len(), "block type encoding exceeds 63 bytes");
                buf[at] = bytes[i];
                at += 1;
                i += 1;
            }
            p += 1;
        }
        Encoding(buf)
    }

    const fn as_ptr(&self) -> *const c_char {
        self.0.as_ptr().cast()
    }
}

/// Compile-time Objective-C type encoding for a block returning `R` and taking
/// these argument types.
#[doc(hidden)]
pub trait Signature<R: Encode> {
    const ENCODING: &'static Encoding;
}

macro_rules! signatures {
    ($($a:ident),*) => {
        impl<R: Encode $(, $a: Encode)*> Signature<R> for ($($a,)*) {
            const ENCODING: &'static Encoding = &Encoding::new(&[R::ENCODING, "@?" $(, $a::ENCODING)*]);
        }
    };
}

signatures!();
signatures!(A);
signatures!(A, B);
signatures!(A, B, C);

impl GlobalDescriptor {
    #[doc(hidden)]
    pub const fn new<A: Signature<R>, R: Encode>() -> Self {
        GlobalDescriptor {
            reserved: 0,
            size: std::mem::size_of::<GlobalBlock>(),
            signature: A::ENCODING.as_ptr(),
            layout: std::ptr::null(),
        }
    }
}

/// A stateless Objective-C block (`_NSConcreteGlobalBlock`).
///
/// Must live at a `'static` address (declared via [`global_block!`]), because
/// `_Block_copy` on a global block is a no-op and returns the same pointer.
#[repr(C)]
#[derive(Debug)]
pub struct GlobalBlock {
    header: Header,
}

// SAFETY: a global block is immutable and libclosure never mutates a
// `BLOCK_IS_GLOBAL` block.
unsafe impl Sync for GlobalBlock {}
// SAFETY: as above.
unsafe impl Send for GlobalBlock {}

impl GlobalBlock {
    #[doc(hidden)]
    pub const fn from_parts(isa: *const c_void, invoke: *const c_void, descriptor: &'static GlobalDescriptor) -> Self {
        GlobalBlock {
            header: Header {
                isa,
                flags: IS_GLOBAL | HAS_SIGNATURE,
                reserved: 0,
                invoke,
                descriptor: (descriptor as *const GlobalDescriptor).cast(),
            },
        }
    }

    /// The block pointer to pass to Objective-C. Requiring `&'static self`
    /// ensures a global block can never live on the stack.
    pub fn as_ptr(&'static self) -> BlockPtr {
        BlockPtr((&raw const self.header).cast())
    }
}

/// Declares a static stateless Objective-C block (`_NSConcreteGlobalBlock`).
///
/// ```ignore
/// global_block! {
///     static LOG_ERROR(error: Id) = log_error;
/// }
/// ```
#[macro_export]
macro_rules! global_block {
    (@ret) => { () };
    (@ret $ret:ty) => { $ret };
    ($(
        $(#[$meta:meta])*
        $vis:vis static $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? = $body:path;
    )*) => {
        $(
            $(#[$meta])*
            $vis static $name: $crate::block::GlobalBlock = {
                static DESCRIPTOR: $crate::block::GlobalDescriptor =
                    $crate::block::GlobalDescriptor::new::<($($ty,)*), $crate::global_block!(@ret $($ret)?)>();
                extern "C" fn invoke(_block: *const ::std::ffi::c_void $(, $arg: $ty)*) -> $crate::global_block!(@ret $($ret)?) {
                    let body: fn($($ty),*) -> $crate::global_block!(@ret $($ret)?) = $body;
                    body($($arg),*)
                }
                $crate::block::GlobalBlock::from_parts(
                    (&raw const $crate::block::_NSConcreteGlobalBlock).cast(),
                    invoke as *const ::std::ffi::c_void,
                    &DESCRIPTOR,
                )
            };
        )*
    };
}

/// A capturing Objective-C block on the stack (`_NSConcreteStackBlock`) with
/// `BLOCK_HAS_COPY_DISPOSE | BLOCK_HAS_SIGNATURE`.
///
/// Holds one strong reference to an `Arc<T>`. Synchronous Objective-C APIs
/// invoke it directly on the stack; asynchronous APIs copy it via `_Block_copy`
/// to an `_NSConcreteMallocBlock`, running `copy_helper` to increment the
/// `Arc` and `dispose_helper` when libclosure releases the heap copy.
#[repr(C)]
pub struct StackBlock<T: Send + Sync + 'static> {
    header: Header,
    data: *const T,
}

impl<T: Send + Sync + 'static> fmt::Debug for StackBlock<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StackBlock").field("flags", &self.header.flags).finish()
    }
}

impl<T: Send + Sync + 'static> Drop for StackBlock<T> {
    fn drop(&mut self) {
        // SAFETY: `self.data` owns one strong reference from `Arc::into_raw`.
        unsafe { Arc::decrement_strong_count(self.data) };
    }
}

unsafe extern "C" fn copy_helper<T: Send + Sync + 'static>(_dst: *mut c_void, src: *const c_void) {
    // SAFETY: libclosure just memmoved `src` into `dst` and asks us to retain
    // captured state; `src` is a live `StackBlock<T>` whose `data` came from
    // `Arc::into_raw`.
    unsafe {
        let data = (*src.cast::<StackBlock<T>>()).data;
        Arc::increment_strong_count(data);
    }
}

unsafe extern "C" fn dispose_helper<T: Send + Sync + 'static>(src: *mut c_void) {
    // SAFETY: libclosure is freeing a heap copy of `StackBlock<T>`, which owns
    // one strong reference from `copy_helper`.
    unsafe {
        let data = (*src.cast::<StackBlock<T>>()).data;
        Arc::decrement_strong_count(data);
    }
}

struct CopyDescriptorFor<T, A, R>(PhantomData<(T, A, R)>);

impl<T: Send + Sync + 'static, A: Signature<R>, R: Encode> CopyDescriptorFor<T, A, R> {
    const DESCRIPTOR: &'static CopyDescriptor = &CopyDescriptor {
        reserved: 0,
        size: std::mem::size_of::<StackBlock<T>>(),
        copy: copy_helper::<T>,
        dispose: dispose_helper::<T>,
        signature: A::ENCODING.as_ptr(),
        layout: std::ptr::null(),
    };
}

impl<T: Send + Sync + 'static> StackBlock<T> {
    fn from_raw<A: Signature<R>, R: Encode>(invoke: *const c_void, data: T) -> Self {
        let data = Arc::into_raw(Arc::new(data));
        StackBlock {
            header: Header {
                // SAFETY: external libSystem symbol; we only take its address.
                isa: (&raw const _NSConcreteStackBlock).cast(),
                flags: HAS_COPY_DISPOSE | HAS_SIGNATURE,
                reserved: 0,
                invoke,
                descriptor: (CopyDescriptorFor::<T, A, R>::DESCRIPTOR as *const CopyDescriptor).cast(),
            },
            data,
        }
    }

    /// A 0-argument capturing block: `R (^)(void)`.
    pub fn new0<R: Encode>(f: T) -> Self
    where
        T: Fn() -> R,
    {
        extern "C" fn invoke<T: Fn() -> R + Send + Sync + 'static, R: Encode>(block: *const StackBlock<T>) -> R {
            // SAFETY: libclosure / Objective-C invokes the block with its own pointer.
            unsafe { (&*(*block).data)() }
        }
        Self::from_raw::<(), R>(invoke::<T, R> as *const c_void, f)
    }

    /// A 1-argument capturing block: `R (^)(A)`.
    pub fn new1<A: Encode, R: Encode>(f: T) -> Self
    where
        T: Fn(A) -> R,
    {
        extern "C" fn invoke<T: Fn(A) -> R + Send + Sync + 'static, A: Encode, R: Encode>(block: *const StackBlock<T>, a: A) -> R {
            // SAFETY: as above.
            unsafe { (&*(*block).data)(a) }
        }
        Self::from_raw::<(A,), R>(invoke::<T, A, R> as *const c_void, f)
    }

    /// A 2-argument capturing block: `R (^)(A, B)`.
    pub fn new2<A: Encode, B: Encode, R: Encode>(f: T) -> Self
    where
        T: Fn(A, B) -> R,
    {
        extern "C" fn invoke<T: Fn(A, B) -> R + Send + Sync + 'static, A: Encode, B: Encode, R: Encode>(block: *const StackBlock<T>, a: A, b: B) -> R {
            // SAFETY: as above.
            unsafe { (&*(*block).data)(a, b) }
        }
        Self::from_raw::<(A, B), R>(invoke::<T, A, B, R> as *const c_void, f)
    }

    /// A 3-argument capturing block: `R (^)(A, B, C)`.
    pub fn new3<A: Encode, B: Encode, C: Encode, R: Encode>(f: T) -> Self
    where
        T: Fn(A, B, C) -> R,
    {
        extern "C" fn invoke<T: Fn(A, B, C) -> R + Send + Sync + 'static, A: Encode, B: Encode, C: Encode, R: Encode>(block: *const StackBlock<T>, a: A, b: B, c: C) -> R {
            // SAFETY: as above.
            unsafe { (&*(*block).data)(a, b, c) }
        }
        Self::from_raw::<(A, B, C), R>(invoke::<T, A, B, C, R> as *const c_void, f)
    }

    /// Pointer to pass to Objective-C while `self` remains live on the stack.
    pub fn as_ptr(&self) -> BlockPtr {
        BlockPtr((&raw const self.header).cast())
    }

    /// Copies this stack block to a libclosure-managed heap block
    /// (`_NSConcreteMallocBlock`) via `_Block_copy`.
    pub fn copy(&self) -> HeapBlock {
        // SAFETY: `self` is a valid `_NSConcreteStackBlock` with copy/dispose helpers.
        let ptr = unsafe { _Block_copy((&raw const self.header).cast()) };
        HeapBlock(NonNull::new(ptr).expect("_Block_copy returned null"))
    }
}

/// A heap-allocated Objective-C block (`_NSConcreteMallocBlock`) managed by
/// libclosure (`_Block_copy` / `_Block_release`).
pub struct HeapBlock(NonNull<c_void>);

// SAFETY: only created from `StackBlock<T>` where `T: Send + Sync + 'static`,
// and libclosure's block refcounting is atomic.
unsafe impl Send for HeapBlock {}
// SAFETY: as above.
unsafe impl Sync for HeapBlock {}

impl fmt::Debug for HeapBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("HeapBlock").field(&self.0).finish()
    }
}

impl Clone for HeapBlock {
    fn clone(&self) -> Self {
        // SAFETY: `self.0` is a live heap block; `_Block_copy` increments its refcount.
        let ptr = unsafe { _Block_copy(self.0.as_ptr()) };
        HeapBlock(NonNull::new(ptr).expect("_Block_copy returned null"))
    }
}

impl Drop for HeapBlock {
    fn drop(&mut self) {
        // SAFETY: `self.0` owns one libclosure reference.
        unsafe { _Block_release(self.0.as_ptr()) };
    }
}

impl HeapBlock {
    /// A 0-argument heap block: `R (^)(void)`.
    pub fn new0<F: Fn() -> R + Send + Sync + 'static, R: Encode>(f: F) -> Self {
        StackBlock::new0(f).copy()
    }

    /// A 1-argument heap block: `R (^)(A)`.
    pub fn new1<A: Encode, R: Encode, F: Fn(A) -> R + Send + Sync + 'static>(f: F) -> Self {
        StackBlock::new1(f).copy()
    }

    /// A 2-argument heap block: `R (^)(A, B)`.
    pub fn new2<A: Encode, B: Encode, R: Encode, F: Fn(A, B) -> R + Send + Sync + 'static>(f: F) -> Self {
        StackBlock::new2(f).copy()
    }

    /// A 3-argument heap block: `R (^)(A, B, C)`.
    pub fn new3<A: Encode, B: Encode, C: Encode, R: Encode, F: Fn(A, B, C) -> R + Send + Sync + 'static>(f: F) -> Self {
        StackBlock::new3(f).copy()
    }

    /// A one-shot 1-argument completion block: `void (^)(A)`.
    pub fn once1<A: Encode, F: FnOnce(A) + Send + 'static>(f: F) -> Self {
        let cell = Mutex::new(Some(f));
        Self::new1(move |a| {
            if let Some(f) = cell.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
                f(a);
            }
        })
    }

    /// A one-shot 2-argument completion block: `void (^)(A, B)`.
    pub fn once2<A: Encode, B: Encode, F: FnOnce(A, B) + Send + 'static>(f: F) -> Self {
        let cell = Mutex::new(Some(f));
        Self::new2(move |a, b| {
            if let Some(f) = cell.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
                f(a, b);
            }
        })
    }

    pub fn as_ptr(&self) -> BlockPtr {
        BlockPtr(self.0.as_ptr())
    }
}

/// Copies an arbitrary Objective-C block via `_Block_copy` and releases it via
/// `_Block_release`: mainly for tests verifying global-block semantics.
///
/// # Safety
/// `block` must be a live, non-null Objective-C block.
pub unsafe fn copy_raw(block: BlockPtr) -> BlockPtr {
    // SAFETY: caller guarantees `block` is a live block.
    BlockPtr(unsafe { _Block_copy(block.0) })
}

/// Releases an Objective-C block obtained from [`copy_raw`].
///
/// # Safety
/// `block` must be an owned reference from `_Block_copy` (or a global block).
pub unsafe fn release_raw(block: BlockPtr) {
    // SAFETY: caller guarantees ownership.
    unsafe { _Block_release(block.0) }
}

/// Arguments for calling an Objective-C block handed to us (e.g. a completion
/// handler).
///
/// # Safety
/// `call` must invoke `header.invoke` with the block pointer followed by
/// exactly these arguments.
pub unsafe trait BlockArgs {
    /// # Safety
    /// `block` must be a live, non-null block taking these arguments and
    /// returning `R`.
    unsafe fn call<R: Encode>(self, block: BlockPtr) -> R;
}

macro_rules! block_args {
    ($($a:ident),*) => {
        // SAFETY: invokes `header.invoke` with `(block, args...) -> R`.
        unsafe impl<$($a: Encode),*> BlockArgs for ($($a,)*) {
            #[allow(non_snake_case)]
            unsafe fn call<R: Encode>(self, block: BlockPtr) -> R {
                assert!(!block.0.is_null(), "called a null Objective-C block");
                let ($($a,)*) = self;
                // SAFETY: every Objective-C block begins with `Header`, whose
                // `invoke` function takes the block pointer first.
                unsafe {
                    let invoke = (*block.0.cast::<Header>()).invoke;
                    let f = std::mem::transmute::<*const c_void, unsafe extern "C" fn(*const c_void $(, $a)*) -> R>(invoke);
                    f(block.0 $(, $a)*)
                }
            }
        }
    };
}

block_args!();
block_args!(A);
block_args!(A, B);
block_args!(A, B, C);
