#![cfg(target_os = "macos")]
//! Unit tests for the Objective-C block ABI (`macos::block`), exercised
//! against Foundation (`NSArray`, `NSMethodSignature`) and libdispatch without
//! touching `UNUserNotificationCenter`.

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use macos::block::{BlockPtr, GlobalBlock, HeapBlock, StackBlock, copy_raw, release_raw};
use macos::cf;
use macos::objc::{self, Args, Id, Owner, Signature};

unsafe extern "C" {
    fn _Block_layout(block: *const c_void) -> *const c_char;
    fn _Block_extended_layout(block: *const c_void) -> *const c_char;
    fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *const c_void;
    fn dispatch_async(queue: *const c_void, block: BlockPtr);
    fn dispatch_block_create(flags: usize, block: BlockPtr) -> BlockPtr;
}

/// Builds an `NSArray` of `NSString`s inside an autorelease pool and passes it
/// to `f`.
fn with_string_array<T>(items: &[&str], f: impl FnOnce(Id) -> T) -> T {
    macos::os().expect("frameworks load");
    objc::autoreleasepool(|| {
        let strings: Vec<_> = items.iter().map(|s| cf::string(s).unwrap()).collect();
        let mut ids: Vec<Id> = strings.iter().map(|s| s.as_id()).collect();
        let class = objc::class(c"NSArray").expect("NSArray");
        // SAFETY: `+[NSArray arrayWithObjects:count:]` reads `ids.len()` valid
        // object pointers.
        let array: Id = unsafe { Args::send((ids.as_mut_ptr(), ids.len()), class, objc::sel(c"arrayWithObjects:count:")) };
        assert!(!array.is_null());
        f(array)
    })
}

/// Sends `-[NSArray enumerateObjectsUsingBlock:]`.
unsafe fn enumerate_array(array: Id, block: BlockPtr) {
    // SAFETY: caller passes a live NSArray and a `void (^)(id, NSUInteger, BOOL *)` block.
    unsafe { Args::send::<()>( (block,), array, objc::sel(c"enumerateObjectsUsingBlock:")) };
}

static GLOBAL_SEEN: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());

fn global_enumerate(obj: Id, idx: usize, stop: *mut bool) {
    // SAFETY: `NSArray` passes a live `NSString` and a valid `BOOL *stop`.
    let text = unsafe { cf::text(obj) };
    GLOBAL_SEEN.lock().unwrap().push((idx, text));
    if idx == 1 {
        unsafe { *stop = true };
    }
}

macos::global_block! {
    static GLOBAL_ENUM(obj: Id, idx: usize, stop: *mut bool) = global_enumerate;
}

#[test]
fn global_block_enumerates_nsarray_and_stops_early() {
    GLOBAL_SEEN.lock().unwrap().clear();
    with_string_array(&["alpha", "beta", "gamma"], |array| {
        // SAFETY: `GLOBAL_ENUM` has signature `void (^)(id, NSUInteger, BOOL *)`.
        unsafe { enumerate_array(array, GLOBAL_ENUM.as_ptr()) };
    });
    assert_eq!(*GLOBAL_SEEN.lock().unwrap(), vec![(0, "alpha".into()), (1, "beta".into())]);

    // Copying and releasing a global block are no-ops returning the same address.
    // SAFETY: `GLOBAL_ENUM` is a valid global block.
    unsafe {
        let copied = copy_raw(GLOBAL_ENUM.as_ptr());
        assert_eq!(copied, GLOBAL_ENUM.as_ptr());
        release_raw(copied);
    }
}

#[test]
fn stack_block_captures_state_enumerates_nsarray_and_drops_cleanly() {
    struct DropGuard(Arc<AtomicUsize>);
    impl Drop for DropGuard {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    let drops = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(Mutex::new(Vec::new()));
    {
        let guard = DropGuard(drops.clone());
        let seen_ref = seen.clone();
        let block = StackBlock::new3(move |obj: Id, idx: usize, stop: *mut bool| {
            let _ = &guard;
            // SAFETY: `NSArray` passes a live `NSString` and a valid `BOOL *stop`.
            let text = unsafe { cf::text(obj) };
            let done = text == "two";
            seen_ref.lock().unwrap().push((idx, text));
            if done {
                unsafe { *stop = true };
            }
        });
        with_string_array(&["one", "two", "three"], |array| {
            // SAFETY: `block` matches `void (^)(id, NSUInteger, BOOL *)`.
            unsafe { enumerate_array(array, block.as_ptr()) };
        });
        assert_eq!(drops.load(Ordering::SeqCst), 0, "captured state still alive while block is live");
    }
    assert_eq!(drops.load(Ordering::SeqCst), 1, "captured state dropped once when stack block dropped");
    assert_eq!(*seen.lock().unwrap(), vec![(0, "one".into()), (1, "two".into())]);
}

#[test]
fn heap_block_copy_and_dispose_manage_captured_state_across_queues() {
    struct DropGuard(Arc<AtomicUsize>);
    impl Drop for DropGuard {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    let drops = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();
    {
        let guard = DropGuard(drops.clone());
        // Pass a StackBlock directly to `dispatch_async`, which calls `_Block_copy`
        // to promote it to an `_NSConcreteMallocBlock` on the heap, invokes it on a
        // background queue after this stack frame returns, and releases it.
        let block = StackBlock::new0(move || {
            let _ = &guard;
            let _ = tx.send(42u32);
        });
        // SAFETY: global default-priority queue; `block` is `void (^)(void)`.
        unsafe { dispatch_async(dispatch_get_global_queue(0, 0), block.as_ptr()) };
    }
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), 42);
    // Wait briefly for libdispatch to call `_Block_release` after invoke returns.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while drops.load(Ordering::SeqCst) == 0 {
        assert!(std::time::Instant::now() < deadline, "dispose_helper never ran");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    // Cloning and dropping a `HeapBlock` runs `dispose_helper` only when the
    // last reference drops.
    let drops2 = Arc::new(AtomicUsize::new(0));
    let guard2 = DropGuard(drops2.clone());
    let heap = HeapBlock::new1(move |n: usize| {
        let _ = &guard2;
        n + 1
    });
    let heap_clone = heap.clone();
    drop(heap);
    assert_eq!(drops2.load(Ordering::SeqCst), 0);
    // SAFETY: `heap_clone` is a live `usize (^)(usize)` block.
    let out: usize = unsafe { heap_clone.as_ptr().call((9usize,)) };
    assert_eq!(out, 10);
    drop(heap_clone);
    assert_eq!(drops2.load(Ordering::SeqCst), 1);
}

#[test]
fn calling_blocks_and_once_completion_blocks() {
    // One-shot 2-arg completion block runs at most once even if called twice.
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_ref = calls.clone();
    let last = Arc::new(Mutex::new((false, 0usize)));
    let last_ref = last.clone();
    let once = HeapBlock::once2(move |granted: bool, code: usize| {
        calls_ref.fetch_add(1, Ordering::SeqCst);
        *last_ref.lock().unwrap() = (granted, code);
    });
    // SAFETY: `once` has signature `void (^)(bool, usize)`.
    unsafe {
        once.as_ptr().call::<_, ()>((true, 7usize));
        once.as_ptr().call::<_, ()>((false, 99usize));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(*last.lock().unwrap(), (true, 7));

    // Global block invoked via `BlockPtr::call`.
    fn add(a: i32, b: i32) -> i32 {
        a + b
    }
    macos::global_block! {
        static ADD(a: i32, b: i32) -> i32 = add;
    }
    // SAFETY: `ADD` has signature `i32 (^)(i32, i32)`.
    let sum: i32 = unsafe { ADD.as_ptr().call((19i32, 23i32)) };
    assert_eq!(sum, 42);
    let _ = std::mem::size_of::<GlobalBlock>();

    // Calling a Clang-compiled `void (^)(void)` block created by libdispatch
    // itself (`dispatch_block_create`), matching the exact ABI of completion
    // handlers handed to Objective-C delegates.
    let ran = Arc::new(AtomicUsize::new(0));
    let ran_ref = ran.clone();
    let inner = StackBlock::new0(move || {
        ran_ref.fetch_add(1, Ordering::SeqCst);
    });
    // SAFETY: `dispatch_block_create` returns a retained `void (^)(void)` block
    // compiled by Apple's libdispatch, which we invoke once and release.
    unsafe {
        let apple_block = dispatch_block_create(0, inner.as_ptr());
        assert!(!apple_block.is_null());
        apple_block.call::<_, ()>(());
        release_raw(apple_block);
    }
    assert_eq!(ran.load(Ordering::SeqCst), 1);
}

#[test]
fn block_signatures_are_accepted_by_foundation_and_match_runtime_methods() {
    macos::os().expect("frameworks load");

    // Verify `-[NSArray enumerateObjectsUsingBlock:]` agrees with `BlockPtr` (`@?`).
    let sig = Signature {
        owner: Owner::Instance(c"NSArray"),
        selector: c"enumerateObjectsUsingBlock:",
        declared: || "v@:@?".into(),
    };
    sig.check().expect("NSArray enumerateObjectsUsingBlock: matches @?");

    // Verify Foundation's `+[NSMethodSignature signatureWithObjCTypes:]` parses
    // the type encodings embedded in both global and heap block descriptors.
    let heap0 = HeapBlock::new0(|| {});
    let heap2 = HeapBlock::once2(|_granted: bool, _err: Id| {});
    let cases: &[(BlockPtr, &str, usize)] = &[
        (GLOBAL_ENUM.as_ptr(), "v@?@Q^B", 4),
        (heap0.as_ptr(), "v@?", 1),
        (heap2.as_ptr(), "v@?B@", 3),
    ];
    let ns_sig = objc::class(c"NSMethodSignature").expect("NSMethodSignature");
    objc::autoreleasepool(|| {
        for &(ptr, expected, arg_count) in cases {
            // SAFETY: live block.
            let raw = unsafe { ptr.signature() }.expect("BLOCK_HAS_SIGNATURE set");
            assert_eq!(raw.to_str().unwrap(), expected);
            // SAFETY: `signatureWithObjCTypes:` takes a NUL-terminated C string.
            let ms: Id = unsafe { Args::send((raw.as_ptr() as *const c_char,), ns_sig, objc::sel(c"signatureWithObjCTypes:")) };
            assert!(!ms.is_null(), "Foundation rejected block signature {expected:?}");
            let count: usize = unsafe { Args::send((), ms, objc::sel(c"numberOfArguments")) };
            assert_eq!(count, arg_count, "wrong arg count for {expected:?}");
        }
    });
}

#[test]
fn descriptors_end_in_a_null_layout_as_clang_writes_them() {
    macos::os().expect("frameworks load");
    // libclosure reads the layout after the signature: none here, as in a
    // block Clang compiles without BLOCK_HAS_EXTENDED_LAYOUT.
    let heap = HeapBlock::once2(|_granted: bool, _err: Id| {});
    for block in [GLOBAL_ENUM.as_ptr(), heap.as_ptr()] {
        // SAFETY: live blocks with BLOCK_HAS_SIGNATURE.
        unsafe {
            assert!(_Block_layout(block.0).is_null());
            assert!(_Block_extended_layout(block.0).is_null());
        }
    }
}
