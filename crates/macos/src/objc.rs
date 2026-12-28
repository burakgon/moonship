//! The Objective-C runtime, declared by hand from `<objc/runtime.h>` and
//! `<objc/message.h>`.
//!
//! A message is sent by calling `objc_msgSend` as a function of the
//! method's exact type. On arm64 it is not variadic: a wrong type is
//! undefined behavior that nothing reports. So every method this crate
//! sends is declared once, with `methods!`, and the tests check its types
//! against the encoding the runtime keeps for it (see [`Signature`]).

use std::ffi::{CStr, c_char, c_void};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicPtr, Ordering};

/// An Objective-C object, only ever behind a pointer.
#[repr(C)]
#[derive(Debug)]
pub struct Object {
    _private: [u8; 0],
}

/// A pointer to an object, or to a class, which is an object too; null is
/// nil.
pub type Id = *mut Object;

/// A method's name, unique in the process.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sel(*const c_void);

#[repr(C)]
struct MethodDescription {
    name: Sel,
    types: *const c_char,
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn objc_getProtocol(name: *const c_char) -> *const c_void;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn sel_getName(sel: Sel) -> *const c_char;
    fn objc_msgSend();
    fn objc_msgSendSuper();
    fn class_getInstanceMethod(class: Id, name: Sel) -> *const c_void;
    fn class_getClassMethod(class: Id, name: Sel) -> *const c_void;
    fn method_getTypeEncoding(method: *const c_void) -> *const c_char;
    fn protocol_getMethodDescription(protocol: *const c_void, name: Sel, required: bool, instance: bool) -> MethodDescription;
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra_bytes: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(class: Id, name: Sel, imp: *const c_void, types: *const c_char) -> bool;
    fn class_addIvar(class: Id, name: *const c_char, size: usize, alignment: u8, types: *const c_char) -> bool;
    fn class_addProtocol(class: Id, protocol: *const c_void) -> bool;
    fn class_getInstanceVariable(class: Id, name: *const c_char) -> *const c_void;
    fn ivar_getOffset(ivar: *const c_void) -> isize;
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
    fn objc_retain(object: Id) -> Id;
    fn objc_release(object: Id);
    fn objc_autorelease(object: Id) -> Id;
    fn object_getClass(object: Id) -> Id;
}

/// A selector looked up the first time it is used, then kept.
#[derive(Debug)]
pub struct Selector {
    name: &'static CStr,
    sel: AtomicPtr<c_void>,
}

impl Selector {
    pub const fn new(name: &'static CStr) -> Self {
        Selector { name, sel: AtomicPtr::new(std::ptr::null_mut()) }
    }

    pub fn get(&self) -> Sel {
        let sel = self.sel.load(Ordering::Relaxed);
        if !sel.is_null() {
            return Sel(sel);
        }
        // SAFETY: the name is a NUL-terminated string that lives forever.
        let sel = unsafe { sel_registerName(self.name.as_ptr()) };
        self.sel.store(sel.0.cast_mut(), Ordering::Relaxed);
        sel
    }
}

/// The selector of a name, looked up now.
pub fn sel(name: &CStr) -> Sel {
    // SAFETY: the name is a NUL-terminated string.
    unsafe { sel_registerName(name.as_ptr()) }
}

/// The name of a selector, or empty for a null selector.
pub fn sel_name(sel: Sel) -> &'static str {
    if sel.0.is_null() {
        return "";
    }
    // SAFETY: a registered selector's name is a NUL-terminated UTF-8 string
    // that lives for the whole process.
    unsafe { CStr::from_ptr(sel_getName(sel)) }.to_str().unwrap_or("")
}

/// A class by name, once the framework that defines it is loaded.
pub fn class(name: &CStr) -> Option<Id> {
    // SAFETY: the name is a NUL-terminated string.
    let class = unsafe { objc_getClass(name.as_ptr()) };
    (!class.is_null()).then_some(class)
}

/// A type whose Objective-C type encoding is known, so that a method
/// declared with it can be checked against the runtime.
///
/// # Safety
/// `ENCODING` must be the encoding the C compiler gives the type.
pub unsafe trait Encode: Copy {
    const ENCODING: &'static str;
}

macro_rules! encode {
    ($($ty:ty => $encoding:literal),* $(,)?) => {
        $(
            // SAFETY: these are the encodings of `@encode` on arm64.
            unsafe impl Encode for $ty {
                const ENCODING: &'static str = $encoding;
            }
        )*
    };
}

encode! {
    () => "v",
    bool => "B",
    i8 => "c",
    u8 => "C",
    i16 => "s",
    u16 => "S",
    i32 => "i",
    u32 => "I",
    i64 => "q",
    u64 => "Q",
    isize => "q",
    usize => "Q",
    f32 => "f",
    f64 => "d",
    Id => "@",
    *mut Id => "^@",
    Sel => ":",
    *const c_void => "^v",
    *mut c_void => "^v",
    *mut bool => "^B",
    *mut isize => "^q",
    *const c_char => "r*",
}

/// The arguments of a message, as a tuple.
///
/// # Safety
/// `send_by` must call the function it is given as one of exactly these
/// types.
pub unsafe trait Args: Sized {
    /// The arguments' encodings, in order.
    fn encoding() -> String;

    /// Sends `sel` with these arguments by one of the runtime's functions
    /// for that, to what this takes as its receiver.
    ///
    /// # Safety
    /// `to` must be what `by` takes, and the method it finds one that takes
    /// these arguments and returns `R`.
    unsafe fn send_by<R: Encode>(self, by: unsafe extern "C" fn(), to: *const c_void, sel: Sel) -> R;

    /// Sends `sel` to `receiver` with these arguments.
    ///
    /// # Safety
    /// The receiver must respond to `sel` with a method that takes these
    /// arguments and returns `R`.
    unsafe fn send<R: Encode>(self, receiver: Id, sel: Sel) -> R {
        // SAFETY: objc_msgSend takes the receiver; the caller promises the
        // method has these types.
        unsafe { self.send_by(objc_msgSend, receiver.cast_const().cast(), sel) }
    }
}

macro_rules! args {
    ($($a:ident),*) => {
        // SAFETY: `send_by` calls the function with the receiver and
        // selector, then exactly these arguments.
        unsafe impl<$($a: Encode),*> Args for ($($a,)*) {
            fn encoding() -> String {
                #[allow(unused_mut)]
                let mut encoding = String::new();
                $(encoding.push_str($a::ENCODING);)*
                encoding
            }

            #[allow(non_snake_case)]
            unsafe fn send_by<R: Encode>(self, by: unsafe extern "C" fn(), to: *const c_void, sel: Sel) -> R {
                let ($($a,)*) = self;
                // SAFETY: the function is called as the method itself: the
                // receiver, the selector, the method's arguments, its result.
                let send = unsafe {
                    std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(*const c_void, Sel $(, $a)*) -> R>(by)
                };
                // SAFETY: the caller promises the method has these types.
                unsafe { send(to, sel $(, $a)*) }
            }
        }
    };
}

args!();
args!(A);
args!(A, B);
args!(A, B, C);
args!(A, B, C, D);
args!(A, B, C, D, E);
args!(A, B, C, D, E, F);
args!(A, B, C, D, E, F, G);
args!(A, B, C, D, E, F, G, H);
args!(A, B, C, D, E, F, G, H, I);
args!(A, B, C, D, E, F, G, H, I, J);

/// What a message goes to that the class above answers: `objc_super`.
#[repr(C)]
struct Above {
    receiver: Id,
    class: Id,
}

/// Sends `sel` to `receiver` as `class` answers it, one of the classes above
/// its own: what `super` is in a method of a class defined here.
///
/// # Safety
/// `class` must be one the receiver is of, and respond to `sel` with a
/// method that takes these arguments and returns `R`.
pub unsafe fn send_above<A: Args, R: Encode>(receiver: Id, class: Id, sel: Sel, args: A) -> R {
    let above = Above { receiver, class };
    // SAFETY: objc_msgSendSuper takes a pointer to the two, read within the
    // call; the caller promises the rest.
    unsafe { args.send_by(objc_msgSendSuper, (&raw const above).cast(), sel) }
}

/// Where a method is declared.
#[derive(Clone, Copy, Debug)]
pub enum Owner {
    /// An instance method of a class.
    Instance(&'static CStr),
    /// A class method.
    Class(&'static CStr),
    /// An instance method of a protocol: how Metal's objects are known.
    Protocol(&'static CStr),
    /// The same of a protocol that the runtime knows only where an image
    /// that is open has a class of it: checked there.
    Heard(&'static CStr),
    /// An instance method of a class cluster, whose public class leaves its
    /// methods to the private class of its instances: checked on the class
    /// of one that `alloc` and `init` make.
    Cluster(&'static CStr),
}

/// A method this crate sends, and the types it sends it with.
#[derive(Clone, Copy, Debug)]
pub struct Signature {
    pub owner: Owner,
    pub selector: &'static CStr,
    /// The encoding the method is sent with: its result, the receiver, the
    /// selector, then its arguments.
    pub declared: fn() -> String,
}

impl Signature {
    /// Compares the declared types with the runtime's for the method, as
    /// far as they decide how values are passed. The frameworks that
    /// define the method must be loaded.
    pub fn check(&self) -> Result<(), String> {
        let name = sel(self.selector);
        let types = match self.owner {
            Owner::Instance(owner) | Owner::Class(owner) => {
                let class = class(owner).ok_or_else(|| format!("no class {owner:?}"))?;
                // SAFETY: a live class and a selector.
                let method = unsafe {
                    match self.owner {
                        Owner::Class(_) => class_getClassMethod(class, name),
                        _ => class_getInstanceMethod(class, name),
                    }
                };
                if method.is_null() {
                    return Err(format!("{owner:?} has no method {:?}", self.selector));
                }
                // SAFETY: a method of a live class.
                unsafe { method_getTypeEncoding(method) }
            }
            Owner::Cluster(owner) => {
                let class = class(owner).ok_or_else(|| format!("no class {owner:?}"))?;
                // SAFETY: alloc and init make an instance this side owns,
                // released once its class is known.
                let made = unsafe {
                    let instance: Id = Args::send((), Args::send::<Id>((), class, sel(c"alloc")), sel(c"init"));
                    if instance.is_null() {
                        return Err(format!("{owner:?} makes no instance"));
                    }
                    let made = object_getClass(instance);
                    objc_release(instance);
                    made
                };
                // SAFETY: a live class and a selector.
                let method = unsafe { class_getInstanceMethod(made, name) };
                if method.is_null() {
                    return Err(format!("{owner:?} has no method {:?}", self.selector));
                }
                // SAFETY: a method of a live class.
                unsafe { method_getTypeEncoding(method) }
            }
            Owner::Protocol(owner) | Owner::Heard(owner) => {
                // SAFETY: a NUL-terminated name.
                let protocol = unsafe { objc_getProtocol(owner.as_ptr()) };
                if protocol.is_null() {
                    return if matches!(self.owner, Owner::Heard(_)) { Ok(()) } else { Err(format!("no protocol {owner:?}")) };
                }
                // SAFETY: a live protocol and a selector.
                let mut method = unsafe { protocol_getMethodDescription(protocol, name, true, true) };
                if method.types.is_null() {
                    // SAFETY: as above.
                    method = unsafe { protocol_getMethodDescription(protocol, name, false, true) };
                }
                if method.types.is_null() {
                    return Err(format!("{owner:?} has no method {:?}", self.selector));
                }
                method.types
            }
        };
        if types.is_null() {
            return Err(format!("{:?} has no types", self.selector));
        }
        // SAFETY: the runtime keeps encodings as NUL-terminated strings.
        let runtime = unsafe { CStr::from_ptr(types) }.to_string_lossy();
        let declared = (self.declared)();
        if passing(&runtime) == passing(&declared) {
            Ok(())
        } else {
            Err(format!("{:?} {:?}: the runtime has {runtime}, declared {declared}", self.owner, self.selector))
        }
    }
}

/// What decides how values of the encoded types are passed: the encoding
/// without offsets, qualifiers, names, or what pointers point to.
pub fn passing(encoding: &str) -> String {
    let bytes = encoding.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        i = passing_one(bytes, i, &mut out);
    }
    out
}

fn passing_one(b: &[u8], mut i: usize, out: &mut String) -> usize {
    while i < b.len() && b"rnNoORVA".contains(&b[i]) {
        i += 1;
    }
    let Some(&c) = b.get(i) else { return i };
    i += 1;
    match c {
        b'@' => {
            out.push('P');
            match b.get(i) {
                Some(b'?') => i += 1,
                Some(b'"') => {
                    i += 1;
                    while i < b.len() && b[i] != b'"' {
                        i += 1;
                    }
                    i += 1;
                }
                _ => {}
            }
        }
        b'#' | b':' | b'*' => out.push('P'),
        b'^' => {
            out.push('P');
            i = passing_one(b, i, &mut String::new());
        }
        b'{' | b'(' => {
            let close = if c == b'{' { b'}' } else { b')' };
            out.push(c as char);
            let mut j = i;
            while j < b.len() && b[j] != b'=' && b[j] != close {
                j += 1;
            }
            i = if b.get(j) == Some(&b'=') { j + 1 } else { j };
            while i < b.len() && b[i] != close {
                i = passing_one(b, i, out);
            }
            i += 1;
            out.push(close as char);
        }
        b'[' => {
            out.push('[');
            while i < b.len() && b[i].is_ascii_digit() {
                out.push(b[i] as char);
                i += 1;
            }
            i = passing_one(b, i, out);
            i += 1;
            out.push(']');
        }
        other => out.push(other as char),
    }
    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'-') {
        i += 1;
    }
    i
}

/// Declares Objective-C methods: for each, a function that sends its
/// message; and `SIGNATURES`, which the tests check against the runtime.
macro_rules! methods {
    (@ret) => { () };
    (@ret $ret:ty) => { $ret };
    ($(
        $(#[$meta:meta])*
        $vis:vis fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? = $kind:ident $owner:literal $selector:literal;
    )*) => {
        $(
            $(#[$meta])*
            ///
            /// # Safety
            /// The receiver must be an object that responds to the message.
            #[allow(clippy::too_many_arguments, dead_code)]
            $vis unsafe fn $name(receiver: $crate::objc::Id $(, $arg: $ty)*) -> $crate::objc::methods!(@ret $($ret)?) {
                static SELECTOR: $crate::objc::Selector = $crate::objc::Selector::new($selector);
                // SAFETY: the method has the types declared, which the tests
                // check against the runtime.
                unsafe { $crate::objc::Args::send(($($arg,)*), receiver, SELECTOR.get()) }
            }
        )*

        /// The methods this module sends, for the tests to check.
        pub const SIGNATURES: &[$crate::objc::Signature] = &[$(
            $crate::objc::Signature {
                owner: $crate::objc::Owner::$kind($owner),
                selector: $selector,
                declared: || {
                    let mut encoding = String::from(<$crate::objc::methods!(@ret $($ret)?) as $crate::objc::Encode>::ENCODING);
                    encoding.push_str("@:");
                    encoding.push_str(&<($($ty,)*) as $crate::objc::Args>::encoding());
                    encoding
                },
            },
        )*];
    };
}

pub(crate) use methods;

/// An object this side holds a reference to, released when dropped.
#[derive(Debug)]
pub struct Retained(NonNull<Object>);

impl Retained {
    /// Takes over a reference the caller owns, such as `alloc`, `new`,
    /// `copy` and Create functions return; None for nil.
    ///
    /// # Safety
    /// The caller must own a reference to `object`, which this takes over.
    pub unsafe fn take(object: Id) -> Option<Self> {
        NonNull::new(object).map(Retained)
    }

    /// Retains an object the caller does not own, such as one autoreleased;
    /// None for nil.
    ///
    /// # Safety
    /// `object` must be nil or a live object.
    pub unsafe fn retain(object: Id) -> Option<Self> {
        // SAFETY: a live object, or nil, which objc_retain ignores.
        NonNull::new(unsafe { objc_retain(object) }).map(Retained)
    }

    pub fn id(&self) -> Id {
        self.0.as_ptr()
    }
}

impl Clone for Retained {
    fn clone(&self) -> Self {
        // SAFETY: this holds a reference, so the object is alive.
        unsafe { objc_retain(self.id()) };
        Retained(self.0)
    }
}

impl Drop for Retained {
    fn drop(&mut self) {
        // SAFETY: this holds a reference, which it gives up.
        unsafe { objc_release(self.id()) }
    }
}

/// An object that lives for as long as the pool of whoever asked, as what a
/// method gives back does.
///
/// # Safety
/// `object` must be nil or a live object.
pub unsafe fn autoreleased(object: Id) -> Id {
    // SAFETY: a live object, retained here for the pool to let go of.
    unsafe { objc_autorelease(objc_retain(object)) }
}

/// Runs `f` in an autorelease pool: what is autoreleased in it is released
/// when it returns.
pub fn autoreleasepool<T>(f: impl FnOnce() -> T) -> T {
    struct Pool(*mut c_void);
    impl Drop for Pool {
        fn drop(&mut self) {
            // SAFETY: the pool pushed below, popped once.
            unsafe { objc_autoreleasePoolPop(self.0) }
        }
    }
    // SAFETY: pushing a pool has no precondition.
    let _pool = Pool(unsafe { objc_autoreleasePoolPush() });
    f()
}

/// A function that implements a method of a class defined at run time.
///
/// # Safety
/// `encoding` must describe the function's own types.
pub unsafe trait Imp: Copy {
    fn encoding() -> String;
    fn address(self) -> *const c_void;
}

macro_rules! imps {
    ($($a:ident),*) => {
        // SAFETY: the encoding is built from the function's own types.
        unsafe impl<R: Encode, $($a: Encode),*> Imp for extern "C" fn(Id, Sel $(, $a)*) -> R {
            fn encoding() -> String {
                let mut encoding = String::from(R::ENCODING);
                encoding.push_str("@:");
                encoding.push_str(&<($($a,)*) as Args>::encoding());
                encoding
            }

            fn address(self) -> *const c_void {
                self as *const c_void
            }
        }
    };
}

imps!();
imps!(A);
imps!(A, B);
imps!(A, B, C);
imps!(A, B, C, D);

/// A class being defined at run time, as a subclass of an existing one.
#[derive(Debug)]
pub struct ClassDecl {
    class: Id,
}

impl ClassDecl {
    /// A subclass of the class named `superclass`; None if there is no
    /// such class, or a class named `name` exists already.
    pub fn new(name: &CStr, superclass: &CStr) -> Option<Self> {
        let superclass = class(superclass)?;
        // SAFETY: a class the runtime gave, and a NUL-terminated name.
        let class = unsafe { objc_allocateClassPair(superclass, name.as_ptr(), 0) };
        (!class.is_null()).then_some(ClassDecl { class })
    }

    /// Adds a method; false if the class has one of that name already.
    pub fn method<F: Imp>(&mut self, name: &CStr, imp: F) -> bool {
        let types = std::ffi::CString::new(F::encoding()).expect("an encoding has no NUL");
        // SAFETY: the function's encoding describes its own types, and the
        // runtime copies the types.
        unsafe { class_addMethod(self.class, sel(name), imp.address(), types.as_ptr()) }
    }

    /// Declares that the class conforms to a protocol, as some frameworks
    /// ask before they use an object; false if there is no such protocol.
    pub fn protocol(&mut self, name: &CStr) -> bool {
        // SAFETY: a NUL-terminated name.
        let protocol = unsafe { objc_getProtocol(name.as_ptr()) };
        // SAFETY: a class not yet registered, and a live protocol.
        !protocol.is_null() && unsafe { class_addProtocol(self.class, protocol) }
    }

    /// Adds a pointer-sized instance variable, for the object's state.
    pub fn pointer(&mut self, name: &CStr) -> bool {
        // SAFETY: a class not yet registered; a pointer's size, alignment
        // (as a power of two) and encoding.
        unsafe { class_addIvar(self.class, name.as_ptr(), 8, 3, c"^v".as_ptr()) }
    }

    pub fn register(self) -> Id {
        // SAFETY: a class allocated and not yet registered.
        unsafe { objc_registerClassPair(self.class) };
        self.class
    }
}

/// The address of a pointer-sized instance variable of an object.
///
/// # Safety
/// The object's class must have the variable, declared with
/// [`ClassDecl::pointer`].
pub unsafe fn pointer_of(object: Id, class: Id, name: &CStr) -> *mut *mut c_void {
    // SAFETY: the caller promises the class has the variable.
    let offset = unsafe { ivar_getOffset(class_getInstanceVariable(class, name.as_ptr())) };
    // SAFETY: the variable lies within the object at its offset.
    unsafe { object.cast::<u8>().offset(offset).cast() }
}
