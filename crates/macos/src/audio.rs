//! The microphones of this Mac, as Core Audio lists them, and choosing one
//! for an audio engine's input. From the SDK's headers: CoreAudio
//! (`AudioHardware.h`, `AudioHardwareBase.h`) and AudioToolbox
//! (`AudioUnitProperties.h`, `AUComponent.h`).
//!
//! Listing the microphones asks macOS nothing and records nothing: only
//! listening does, and that asks first.

use crate::cf;
use crate::dl::framework;
use crate::frameworks::CFTypeRef;
use std::ffi::c_void;
use std::sync::OnceLock;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

framework! {
    pub struct CoreAudio = c"/System/Library/Frameworks/CoreAudio.framework/CoreAudio";
    fn {
        fn AudioObjectGetPropertyDataSize(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32) -> i32;
        fn AudioObjectGetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
    }
    const {}
}

framework! {
    pub struct AudioToolbox = c"/System/Library/Frameworks/AudioToolbox.framework/AudioToolbox";
    fn {
        fn AudioUnitSetProperty(unit: *mut c_void, property: u32, scope: u32, element: u32, data: *const c_void, size: u32) -> i32;
    }
    const {}
}

// SAFETY: tables of functions, which any thread may call.
unsafe impl Send for CoreAudio {}
// SAFETY: as above.
unsafe impl Sync for CoreAudio {}
// SAFETY: as above.
unsafe impl Send for AudioToolbox {}
// SAFETY: as above.
unsafe impl Sync for AudioToolbox {}

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const SYSTEM: u32 = 1;
const DEVICES: u32 = four(b"dev#");
const DEFAULT_INPUT: u32 = four(b"dIn ");
const STREAMS: u32 = four(b"stm#");
const NAME: u32 = four(b"lnam");
const UID: u32 = four(b"uid ");
const GLOBAL: u32 = four(b"glob");
const INPUT: u32 = four(b"inpt");
const MAIN: u32 = 0;
const CURRENT_DEVICE: u32 = 2000;
const UNIT_GLOBAL: u32 = 0;

fn core_audio() -> Option<&'static CoreAudio> {
    static LOADED: OnceLock<Option<CoreAudio>> = OnceLock::new();
    LOADED.get_or_init(|| CoreAudio::load().ok()).as_ref()
}

fn toolbox() -> Option<&'static AudioToolbox> {
    static LOADED: OnceLock<Option<AudioToolbox>> = OnceLock::new();
    LOADED.get_or_init(|| AudioToolbox::load().ok()).as_ref()
}

/// A microphone: Core Audio's lasting id for it, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Microphone {
    pub id: String,
    pub name: String,
}

/// The size of a property, in bytes: none where it has none.
fn size_of(ca: &CoreAudio, object: u32, address: Address) -> Option<u32> {
    let mut size = 0u32;
    // SAFETY: a live address and an out value of ours.
    let status = unsafe { (ca.AudioObjectGetPropertyDataSize)(object, &address, 0, std::ptr::null(), &mut size) };
    (status == 0).then_some(size)
}

/// A string property, owned by the caller as Core Audio hands it over.
fn string_of(ca: &CoreAudio, object: u32, selector: u32) -> Option<String> {
    let address = Address { selector, scope: GLOBAL, element: MAIN };
    let mut value: CFTypeRef = std::ptr::null();
    let mut size = std::mem::size_of::<CFTypeRef>() as u32;
    // SAFETY: a pointer-sized out value for a CFString property, which the
    // caller owns once given.
    unsafe {
        if (ca.AudioObjectGetPropertyData)(object, &address, 0, std::ptr::null(), &mut size, (&raw mut value).cast()) != 0 {
            return None;
        }
        let owned = cf::Cf::take(value)?;
        Some(cf::text(owned.as_id())).filter(|text| !text.is_empty())
    }
}

fn devices(ca: &CoreAudio) -> Vec<u32> {
    let address = Address { selector: DEVICES, scope: GLOBAL, element: MAIN };
    let Some(size) = size_of(ca, SYSTEM, address) else { return Vec::new() };
    let count = size as usize / std::mem::size_of::<u32>();
    let mut ids = vec![0u32; count];
    let mut size = (count * std::mem::size_of::<u32>()) as u32;
    // SAFETY: room for `count` ids, said in `size`.
    let status = unsafe { (ca.AudioObjectGetPropertyData)(SYSTEM, &address, 0, std::ptr::null(), &mut size, ids.as_mut_ptr().cast()) };
    if status != 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / std::mem::size_of::<u32>());
    ids
}

fn has_input(ca: &CoreAudio, device: u32) -> bool {
    size_of(ca, device, Address { selector: STREAMS, scope: INPUT, element: MAIN }).is_some_and(|size| size > 0)
}

/// The microphones connected now, the system's own first.
pub fn microphones() -> Vec<Microphone> {
    let Some(ca) = core_audio() else { return Vec::new() };
    let first = default_device(ca);
    let mut all: Vec<(bool, Microphone)> = devices(ca)
        .into_iter()
        .filter(|&device| has_input(ca, device))
        .filter_map(|device| Some((Some(device) == first, Microphone { id: string_of(ca, device, UID)?, name: string_of(ca, device, NAME).unwrap_or_default() })))
        .collect();
    all.sort_by_key(|(first, _)| !*first);
    all.into_iter().map(|(_, microphone)| microphone).collect()
}

fn default_device(ca: &CoreAudio) -> Option<u32> {
    let address = Address { selector: DEFAULT_INPUT, scope: GLOBAL, element: MAIN };
    let mut device = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: a u32 out value, said in `size`.
    let status = unsafe { (ca.AudioObjectGetPropertyData)(SYSTEM, &address, 0, std::ptr::null(), &mut size, (&raw mut device).cast()) };
    (status == 0 && device != 0).then_some(device)
}

/// The microphone of this lasting id, while it is connected.
fn device_of(ca: &CoreAudio, id: &str) -> Option<u32> {
    devices(ca).into_iter().find(|&device| has_input(ca, device) && string_of(ca, device, UID).as_deref() == Some(id))
}

/// Makes `unit`, an engine's input, hear the microphone of this id: an
/// error where it is not connected.
///
/// # Safety
/// `unit` is the live audio unit of an engine's input node.
pub(crate) unsafe fn choose(unit: *mut c_void, id: &str) -> Result<(), String> {
    let (Some(ca), Some(tb)) = (core_audio(), toolbox()) else { return Err("no Core Audio".into()) };
    let device = device_of(ca, id).ok_or("not connected")?;
    // SAFETY: as the caller says; a u32 device id, said in its size.
    let status = unsafe { (tb.AudioUnitSetProperty)(unit, CURRENT_DEVICE, UNIT_GLOBAL, 0, (&raw const device).cast(), std::mem::size_of::<u32>() as u32) };
    if status == 0 { Ok(()) } else { Err(format!("Core Audio answered {status}")) }
}
