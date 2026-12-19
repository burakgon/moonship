//! Secrets kept in the person's login keychain, as generic passwords of one
//! service: a key a person gives Moonship for a service that hears speech.
//! From the SDK's headers: Security (`SecItem.h`, `SecBase.h`).
//!
//! Each call goes to the system's own keychain of the person who runs
//! Moonship. A test or a lab never calls this: it keeps its keys in a file
//! of its own folder.

use crate::cf;
use crate::dl::framework;
use crate::frameworks::CFTypeRef;
use crate::objc::{self, Id, methods};
use std::sync::OnceLock;

methods! {
    fn dictionary_with(objects: *mut Id, keys: *mut Id, count: usize) -> Id = Class c"NSDictionary" c"dictionaryWithObjects:forKeys:count:";
}

framework! {
    pub struct Security = c"/System/Library/Frameworks/Security.framework/Security";
    fn {
        fn SecItemAdd(attributes: CFTypeRef, result: *mut CFTypeRef) -> i32;
        fn SecItemCopyMatching(query: CFTypeRef, result: *mut CFTypeRef) -> i32;
        fn SecItemUpdate(query: CFTypeRef, changes: CFTypeRef) -> i32;
        fn SecItemDelete(query: CFTypeRef) -> i32;
    }
    const {
        kSecClass: CFTypeRef;
        kSecClassGenericPassword: CFTypeRef;
        kSecAttrService: CFTypeRef;
        kSecAttrAccount: CFTypeRef;
        kSecAttrLabel: CFTypeRef;
        kSecValueData: CFTypeRef;
        kSecReturnData: CFTypeRef;
        kSecMatchLimit: CFTypeRef;
        kSecMatchLimitOne: CFTypeRef;
    }
}

// SAFETY: the table holds functions, which any thread may call, and
// constant strings that never change.
unsafe impl Send for Security {}
// SAFETY: as above.
unsafe impl Sync for Security {}

const SUCCESS: i32 = 0;
const NOT_FOUND: i32 = -25300;
const DUPLICATE: i32 = -25299;

fn security() -> Result<&'static Security, String> {
    static LOADED: OnceLock<Result<Security, String>> = OnceLock::new();
    LOADED.get_or_init(Security::load).as_ref().map_err(Clone::clone)
}

/// A dictionary of these keys and values, autoreleased.
///
/// # Safety
/// Within an autorelease pool; every key and value a live object.
unsafe fn dictionary(pairs: &[(CFTypeRef, CFTypeRef)]) -> Result<Id, String> {
    let class = objc::class(c"NSDictionary").ok_or("no NSDictionary")?;
    let mut keys: Vec<Id> = pairs.iter().map(|(k, _)| k.cast_mut().cast()).collect();
    let mut values: Vec<Id> = pairs.iter().map(|(_, v)| v.cast_mut().cast()).collect();
    // SAFETY: as the caller says; the arrays live through the call.
    let made = unsafe { dictionary_with(class, values.as_mut_ptr(), keys.as_mut_ptr(), keys.len()) };
    if made.is_null() { Err("cannot make the keychain's question".into()) } else { Ok(made) }
}

/// The secret kept for `account` of `service`, if there is one.
pub fn read(service: &str, account: &str) -> Result<Option<Vec<u8>>, String> {
    crate::os()?;
    let sec = security()?;
    let (service, account) = (cf::string(service)?, cf::string(account)?);
    let truth = crate::os()?.cf.kCFBooleanTrue;
    objc::autoreleasepool(|| {
        // SAFETY: constants of the framework and live strings, inside the
        // pool; the result is owned when found.
        unsafe {
            let query = dictionary(&[
                (sec.kSecClass, sec.kSecClassGenericPassword),
                (sec.kSecAttrService, service.as_ptr()),
                (sec.kSecAttrAccount, account.as_ptr()),
                (sec.kSecReturnData, truth),
                (sec.kSecMatchLimit, sec.kSecMatchLimitOne),
            ])?;
            let mut found: CFTypeRef = std::ptr::null();
            match (sec.SecItemCopyMatching)(query.cast_const().cast(), &mut found) {
                SUCCESS => {
                    let Some(data) = cf::Cf::take(found) else { return Ok(None) };
                    Ok(Some(cf::bytes(&data)))
                }
                NOT_FOUND => Ok(None),
                status => Err(format!("the keychain answered {status}")),
            }
        }
    })
}

/// Keeps `secret` for `account` of `service`, in place of one kept before.
pub fn write(service: &str, account: &str, label: &str, secret: &[u8]) -> Result<(), String> {
    crate::os()?;
    let sec = security()?;
    let (service, account, label, data) = (cf::string(service)?, cf::string(account)?, cf::string(label)?, cf::data(secret)?);
    objc::autoreleasepool(|| {
        // SAFETY: as in `read`.
        unsafe {
            let item = dictionary(&[
                (sec.kSecClass, sec.kSecClassGenericPassword),
                (sec.kSecAttrService, service.as_ptr()),
                (sec.kSecAttrAccount, account.as_ptr()),
                (sec.kSecAttrLabel, label.as_ptr()),
                (sec.kSecValueData, data.as_ptr()),
            ])?;
            match (sec.SecItemAdd)(item.cast_const().cast(), std::ptr::null_mut()) {
                SUCCESS => Ok(()),
                DUPLICATE => {
                    let query = dictionary(&[(sec.kSecClass, sec.kSecClassGenericPassword), (sec.kSecAttrService, service.as_ptr()), (sec.kSecAttrAccount, account.as_ptr())])?;
                    let changes = dictionary(&[(sec.kSecValueData, data.as_ptr())])?;
                    match (sec.SecItemUpdate)(query.cast_const().cast(), changes.cast_const().cast()) {
                        SUCCESS => Ok(()),
                        status => Err(format!("the keychain answered {status}")),
                    }
                }
                status => Err(format!("the keychain answered {status}")),
            }
        }
    })
}

/// Forgets what is kept for `account` of `service`; nothing kept is no
/// error.
pub fn delete(service: &str, account: &str) -> Result<(), String> {
    crate::os()?;
    let sec = security()?;
    let (service, account) = (cf::string(service)?, cf::string(account)?);
    objc::autoreleasepool(|| {
        // SAFETY: as in `read`.
        unsafe {
            let query = dictionary(&[(sec.kSecClass, sec.kSecClassGenericPassword), (sec.kSecAttrService, service.as_ptr()), (sec.kSecAttrAccount, account.as_ptr())])?;
            match (sec.SecItemDelete)(query.cast_const().cast()) {
                SUCCESS | NOT_FOUND => Ok(()),
                status => Err(format!("the keychain answered {status}")),
            }
        }
    })
}
