#![cfg(target_os = "macos")]
//! Every Objective-C method the App sends is sent as a function of the
//! types it is declared with: a wrong type is undefined behavior that
//! nothing reports. These tests hold the declarations to the runtime's.

use macos::objc::{Owner, Signature};

#[test]
fn every_method_is_declared_with_the_types_the_runtime_has_for_it() {
    macos::os().expect("the frameworks load");
    let wrong: Vec<String> = macos::signatures().filter_map(|s| s.check().err()).collect();
    assert!(wrong.is_empty(), "{} of {} declarations disagree with the runtime:\n{}", wrong.len(), macos::signatures().count(), wrong.join("\n"));
}

#[test]
fn a_declaration_with_a_wrong_type_is_caught() {
    macos::os().expect("the frameworks load");
    let checks = [
        // -[NSObject init] returns an object, not a number.
        Signature { owner: Owner::Instance(c"NSObject"), selector: c"init", declared: || "Q@:".into() },
        // -[MTLTexture replaceRegion:...] takes a region by value.
        Signature { owner: Owner::Protocol(c"MTLTexture"), selector: c"replaceRegion:mipmapLevel:withBytes:bytesPerRow:", declared: || "v@:^vQ^vQ".into() },
        // A struct of the wrong shape.
        Signature { owner: Owner::Instance(c"MTLRenderPassColorAttachmentDescriptor"), selector: c"setClearColor:", declared: || "v@:{MTLClearColor=ffff}".into() },
        // A missing argument.
        Signature { owner: Owner::Class(c"NSFont"), selector: c"monospacedSystemFontOfSize:weight:", declared: || "@@:d".into() },
        // No such method.
        Signature { owner: Owner::Instance(c"NSObject"), selector: c"noSuchMethod", declared: || "v@:".into() },
    ];
    for check in checks {
        assert!(check.check().is_err(), "{check:?} passed");
    }
}
