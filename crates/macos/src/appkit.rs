//! AppKit and Core Animation: the application, its window, and the view
//! Moonship draws into with Metal. The view is a class defined here at run
//! time: it turns what AppKit tells it into [`Event`]s, and gives them to
//! a Rust [`Handler`] one at a time, on the main thread.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::block::{BlockPtr, HeapBlock};
use crate::cf::{self, Cf};
use crate::frameworks::{CGPoint, CGRect, CGSize, loaded, os};
use crate::metal::{Buffer, Device, Frame};
use crate::objc::{self, ClassDecl, Encode, Id, Owner, Retained, Sel, Signature, methods};
use crate::tip::Tip;

/// A range of UTF-16 code units, as Cocoa's text system counts them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NSRange {
    pub location: usize,
    pub length: usize,
}

// SAFETY: `@encode(NSRange)` and `@encode(NSRange *)`.
unsafe impl Encode for NSRange {
    const ENCODING: &'static str = "{_NSRange=QQ}";
}
// SAFETY: as above.
unsafe impl Encode for *mut NSRange {
    const ENCODING: &'static str = "^{_NSRange=QQ}";
}

/// `NSNotFound`: no position.
const NOT_FOUND: usize = isize::MAX as usize;

#[path = "../../desktop/due.rs"]
mod due;
#[path = "../../desktop/events.rs"]
mod events;
pub use events::*;

const KEY_DOWN: usize = 10;
const KEY_UP: usize = 11;
const FLAGS_CHANGED: usize = 12;

/// Virtual key codes (`kVK_…`) of the keys `performKeyEquivalent:` and
/// `StandardKeyBinding.dict` distinguish.
const RETURN_KEY: u16 = 0x24;
const SPACE_KEY: u16 = 0x31;
const DELETE_KEY: u16 = 0x33;
const FORWARD_DELETE_KEY: u16 = 0x75;
const LEFT_KEY: u16 = 0x7b;
const RIGHT_KEY: u16 = 0x7c;
const DOWN_KEY: u16 = 0x7d;
const UP_KEY: u16 = 0x7e;

/// The input sources on which Option is Alt for [`OptionKey::AltOnUsLayouts`].
const US_LAYOUTS: [&str; 3] = ["com.apple.keylayout.US", "com.apple.keylayout.ABC", "com.apple.keylayout.USInternational-PC"];

/// Where the view's events go, one at a time.
pub trait Handler {
    fn event(&mut self, view: View, event: Event);
}

methods! {
    fn shared_application() -> Id = Class c"NSApplication" c"sharedApplication";
    fn current_event() -> Id = Instance c"NSApplication" c"currentEvent";
    fn perform_window_drag(event: Id) = Instance c"NSWindow" c"performWindowDragWithEvent:";
    fn zoom(sender: Id) = Instance c"NSWindow" c"zoom:";
    fn miniaturize(sender: Id) = Instance c"NSWindow" c"miniaturize:";
    fn is_miniaturized() -> bool = Instance c"NSWindow" c"isMiniaturized";
    fn deminiaturize(sender: Id) = Instance c"NSWindow" c"deminiaturize:";
    fn standard_user_defaults() -> Id = Class c"NSUserDefaults" c"standardUserDefaults";
    fn string_for_key(key: Id) -> Id = Instance c"NSUserDefaults" c"stringForKey:";
    fn bool_for_key(key: Id) -> bool = Instance c"NSUserDefaults" c"boolForKey:";
    fn set_bool_for_key(value: bool, key: Id) = Instance c"NSUserDefaults" c"setBool:forKey:";
    fn double_for_key(key: Id) -> f64 = Instance c"NSUserDefaults" c"doubleForKey:";
    fn set_double_for_key(value: f64, key: Id) = Instance c"NSUserDefaults" c"setDouble:forKey:";
    fn remove_object_for_key(key: Id) = Instance c"NSUserDefaults" c"removeObjectForKey:";
    fn main_bundle() -> Id = Class c"NSBundle" c"mainBundle";
    fn bundle_identifier() -> Id = Instance c"NSBundle" c"bundleIdentifier";
    fn bundle_path_of() -> Id = Instance c"NSBundle" c"bundlePath";
    fn set_activation_policy(policy: isize) -> bool = Instance c"NSApplication" c"setActivationPolicy:";
    fn activation_policy() -> isize = Instance c"NSApplication" c"activationPolicy";
    fn run() = Instance c"NSApplication" c"run";
    fn terminate(sender: Id) = Instance c"NSApplication" c"terminate:";
    fn dock_tile() -> Id = Instance c"NSApplication" c"dockTile";
    fn effective_appearance() -> Id = Instance c"NSApplication" c"effectiveAppearance";
    fn set_application_appearance(appearance: Id) = Instance c"NSApplication" c"setAppearance:";
    fn set_window_appearance(appearance: Id) = Instance c"NSWindow" c"setAppearance:";
    fn set_menu_appearance(appearance: Id) = Instance c"NSMenu" c"setAppearance:";
    fn view_appearance() -> Id = Instance c"NSView" c"effectiveAppearance";
    fn mouse_location() -> CGPoint = Class c"NSEvent" c"mouseLocation";
    fn event_window() -> Id = Instance c"NSEvent" c"window";
    fn appearance_named(name: Id) -> Id = Class c"NSAppearance" c"appearanceNamed:";
    fn best_match_from_appearances_with_names(names: Id) -> Id = Instance c"NSAppearance" c"bestMatchFromAppearancesWithNames:";
    fn array_with_objects(objects: *mut Id, count: usize) -> Id = Class c"NSArray" c"arrayWithObjects:count:";
    fn set_badge_label(label: Id) = Instance c"NSDockTile" c"setBadgeLabel:";
    fn init_window(rect: CGRect, style: usize, backing: usize, defer: bool) -> Id = Instance c"NSWindow" c"initWithContentRect:styleMask:backing:defer:";
    fn set_released_when_closed(released: bool) = Instance c"NSWindow" c"setReleasedWhenClosed:";
    fn set_restorable(restorable: bool) = Instance c"NSWindow" c"setRestorable:";
    fn is_restorable() -> bool = Instance c"NSWindow" c"isRestorable";
    fn set_tabbing_mode(mode: isize) = Instance c"NSWindow" c"setTabbingMode:";
    fn tabbing_mode() -> isize = Instance c"NSWindow" c"tabbingMode";
    fn set_collection_behavior(behavior: usize) = Instance c"NSWindow" c"setCollectionBehavior:";
    fn collection_behavior() -> usize = Instance c"NSWindow" c"collectionBehavior";
    fn style_mask() -> usize = Instance c"NSWindow" c"styleMask";
    fn set_title(title: Id) = Instance c"NSWindow" c"setTitle:";
    fn window_title_of() -> Id = Instance c"NSWindow" c"title";
    fn set_frame_autosave_name(name: Id) -> bool = Instance c"NSWindow" c"setFrameAutosaveName:";
    fn set_frame_using_name(name: Id) -> bool = Instance c"NSWindow" c"setFrameUsingName:";
    fn set_window_frame(frame: CGRect, display: bool) = Instance c"NSWindow" c"setFrame:display:";
    fn window_screen() -> Id = Instance c"NSWindow" c"screen";
    fn visible_frame() -> CGRect = Instance c"NSScreen" c"visibleFrame";
    fn center_window() = Instance c"NSWindow" c"center";
    fn set_titlebar_appears_transparent(transparent: bool) = Instance c"NSWindow" c"setTitlebarAppearsTransparent:";
    fn set_title_visibility(visibility: isize) = Instance c"NSWindow" c"setTitleVisibility:";
    fn set_content_view(view: Id) = Instance c"NSWindow" c"setContentView:";
    fn content_view() -> Id = Instance c"NSWindow" c"contentView";
    fn close_window() = Instance c"NSWindow" c"close";
    fn order_out(sender: Id) = Instance c"NSWindow" c"orderOut:";
    fn order_back(sender: Id) = Instance c"NSWindow" c"orderBack:";
    fn order_window(place: isize, other: isize) = Instance c"NSWindow" c"orderWindow:relativeTo:";
    fn window_number() -> isize = Instance c"NSWindow" c"windowNumber";
    fn toggle_full_screen(sender: Id) = Instance c"NSWindow" c"toggleFullScreen:";
    fn parent_window() -> Id = Instance c"NSWindow" c"parentWindow";
    fn child_windows() -> Id = Instance c"NSWindow" c"childWindows";
    fn remove_child_window(child: Id) = Instance c"NSWindow" c"removeChildWindow:";
    fn attached_sheet() -> Id = Instance c"NSWindow" c"attachedSheet";
    fn end_sheet(sheet: Id) = Instance c"NSWindow" c"endSheet:";
    fn set_frame_origin(origin: CGPoint) = Instance c"NSWindow" c"setFrameOrigin:";
    fn set_window_delegate(delegate: Id) = Instance c"NSWindow" c"setDelegate:";
    fn perform_close(sender: Id) = Instance c"NSWindow" c"performClose:";
    fn make_first_responder(responder: Id) -> bool = Instance c"NSWindow" c"makeFirstResponder:";
    fn make_key_and_order_front(sender: Id) = Instance c"NSWindow" c"makeKeyAndOrderFront:";
    fn set_content_size(size: CGSize) = Instance c"NSWindow" c"setContentSize:";
    fn backing_scale_factor() -> f64 = Instance c"NSWindow" c"backingScaleFactor";
    fn is_visible() -> bool = Instance c"NSWindow" c"isVisible";
    fn occlusion_state() -> usize = Instance c"NSWindow" c"occlusionState";
    fn convert_rect_to_screen(rect: CGRect) -> CGRect = Instance c"NSWindow" c"convertRectToScreen:";
    fn can_move_window() -> bool = Instance c"NSView" c"mouseDownCanMoveWindow";
    fn init_view(frame: CGRect) -> Id = Instance c"NSView" c"initWithFrame:";
    fn set_wants_layer(wants: bool) = Instance c"NSView" c"setWantsLayer:";
    fn set_layer(layer: Id) = Instance c"NSView" c"setLayer:";
    fn bounds() -> CGRect = Instance c"NSView" c"bounds";
    fn view_window() -> Id = Instance c"NSView" c"window";
    fn convert_rect_to_view(rect: CGRect, view: Id) -> CGRect = Instance c"NSView" c"convertRect:toView:";
    fn display_link(target: Id, selector: Sel) -> Id = Instance c"NSView" c"displayLinkWithTarget:selector:";
    fn interpret_key_events(events: Id) = Instance c"NSResponder" c"interpretKeyEvents:";
    fn metal_layer() -> Id = Class c"CAMetalLayer" c"layer";
    fn set_device(device: Id) = Instance c"CAMetalLayer" c"setDevice:";
    fn set_pixel_format(format: usize) = Instance c"CAMetalLayer" c"setPixelFormat:";
    fn set_framebuffer_only(only: bool) = Instance c"CAMetalLayer" c"setFramebufferOnly:";
    fn set_drawable_size(size: CGSize) = Instance c"CAMetalLayer" c"setDrawableSize:";
    fn set_colorspace(space: *const c_void) = Instance c"CAMetalLayer" c"setColorspace:";
    fn next_drawable() -> Id = Instance c"CAMetalLayer" c"nextDrawable";
    fn set_maximum_drawable_count(count: usize) = Instance c"CAMetalLayer" c"setMaximumDrawableCount:";
    fn maximum_drawable_count() -> usize = Instance c"CAMetalLayer" c"maximumDrawableCount";
    fn set_contents_scale(scale: f64) = Instance c"CALayer" c"setContentsScale:";
    fn set_opaque(opaque: bool) = Instance c"CALayer" c"setOpaque:";
    fn drawable_texture() -> Id = Protocol c"CAMetalDrawable" c"texture";
    fn add_to_run_loop(run_loop: Id, mode: Id) = Instance c"CADisplayLink" c"addToRunLoop:forMode:";
    fn set_paused(paused: bool) = Instance c"CADisplayLink" c"setPaused:";
    fn main_run_loop() -> Id = Class c"NSRunLoop" c"mainRunLoop";
    fn array_with_object(object: Id) -> Id = Class c"NSArray" c"arrayWithObject:";
    fn empty_array() -> Id = Class c"NSArray" c"array";
    fn is_kind_of_class(class: Id) -> bool = Instance c"NSObject" c"isKindOfClass:";
    fn attributed_string_text() -> Id = Instance c"NSAttributedString" c"string";
    fn event_type() -> usize = Instance c"NSEvent" c"type";
    fn event_timestamp() -> f64 = Instance c"NSEvent" c"timestamp";
    fn key_code() -> u16 = Instance c"NSEvent" c"keyCode";
    fn modifier_flags() -> usize = Instance c"NSEvent" c"modifierFlags";
    fn characters() -> Id = Instance c"NSEvent" c"characters";
    fn characters_ignoring_modifiers() -> Id = Instance c"NSEvent" c"charactersIgnoringModifiers";
    fn characters_by_applying_modifiers(modifiers: usize) -> Id = Instance c"NSEvent" c"charactersByApplyingModifiers:";
    fn is_a_repeat() -> bool = Instance c"NSEvent" c"isARepeat";
    fn key_event(kind: usize, location: CGPoint, modifiers: usize, timestamp: f64, window: isize, context: Id, characters: Id, unmodified: Id, repeat: bool, code: u16) -> Id = Class c"NSEvent" c"keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:";
    fn key_down_message(event: Id) = Instance c"NSResponder" c"keyDown:";
    fn key_up_message(event: Id) = Instance c"NSResponder" c"keyUp:";
    fn flags_changed_message(event: Id) = Instance c"NSResponder" c"flagsChanged:";
    fn input_context() -> Id = Instance c"NSView" c"inputContext";
    fn selected_keyboard_input_source() -> Id = Instance c"NSTextInputContext" c"selectedKeyboardInputSource";
    fn location_in_window() -> CGPoint = Instance c"NSEvent" c"locationInWindow";
    fn button_number() -> isize = Instance c"NSEvent" c"buttonNumber";
    fn click_count() -> isize = Instance c"NSEvent" c"clickCount";
    fn scrolling_delta_x() -> f64 = Instance c"NSEvent" c"scrollingDeltaX";
    fn scrolling_delta_y() -> f64 = Instance c"NSEvent" c"scrollingDeltaY";
    fn has_precise_scrolling_deltas() -> bool = Instance c"NSEvent" c"hasPreciseScrollingDeltas";
    fn scroll_phase() -> usize = Instance c"NSEvent" c"phase";
    fn scroll_momentum() -> usize = Instance c"NSEvent" c"momentumPhase";
    fn magnification() -> f64 = Instance c"NSEvent" c"magnification";
    fn event_with_cg_event(event: *const c_void) -> Id = Class c"NSEvent" c"eventWithCGEvent:";
    fn convert_point_from_view(point: CGPoint, view: Id) -> CGPoint = Instance c"NSView" c"convertPoint:fromView:";
    fn convert_point_to_view(point: CGPoint, view: Id) -> CGPoint = Instance c"NSView" c"convertPoint:toView:";
    fn standard_window_button(kind: usize) -> Id = Instance c"NSWindow" c"standardWindowButton:";
    fn window_frame() -> CGRect = Instance c"NSWindow" c"frame";
    fn superview() -> Id = Instance c"NSView" c"superview";
    fn view_frame() -> CGRect = Instance c"NSView" c"frame";
    fn set_view_frame(frame: CGRect) = Instance c"NSView" c"setFrame:";
    fn set_posts_frame_changed(posts: bool) = Instance c"NSView" c"setPostsFrameChangedNotifications:";
    fn notification_center() -> Id = Class c"NSNotificationCenter" c"defaultCenter";
    fn notification_object() -> Id = Instance c"NSNotification" c"object";
    fn add_observer(observer: Id, selector: Sel, name: Id, object: Id) = Instance c"NSNotificationCenter" c"addObserver:selector:name:object:";
    fn set_accepts_mouse_moved_events(accepts: bool) = Instance c"NSWindow" c"setAcceptsMouseMovedEvents:";
    fn arrow_cursor() -> Id = Class c"NSCursor" c"arrowCursor";
    fn ibeam_cursor() -> Id = Class c"NSCursor" c"IBeamCursor";
    fn column_resize_cursor() -> Id = Class c"NSCursor" c"columnResizeCursor";
    fn row_resize_cursor() -> Id = Class c"NSCursor" c"rowResizeCursor";
    fn pointing_hand_cursor() -> Id = Class c"NSCursor" c"pointingHandCursor";
    fn open_hand_cursor() -> Id = Class c"NSCursor" c"openHandCursor";
    fn closed_hand_cursor() -> Id = Class c"NSCursor" c"closedHandCursor";
    fn shared_workspace() -> Id = Class c"NSWorkspace" c"sharedWorkspace";
    fn open_url_in(url: Id) -> bool = Instance c"NSWorkspace" c"openURL:";
    fn select_file(path: Id, root: Id) -> bool = Instance c"NSWorkspace" c"selectFile:inFileViewerRootedAtPath:";
    fn should_reduce_motion() -> bool = Instance c"NSWorkspace" c"accessibilityDisplayShouldReduceMotion";
    fn should_increase_contrast() -> bool = Instance c"NSWorkspace" c"accessibilityDisplayShouldIncreaseContrast";
    fn url_with_string(string: Id) -> Id = Class c"NSURL" c"URLWithString:";
    fn set_cursor() = Instance c"NSCursor" c"set";
    fn general_pasteboard() -> Id = Class c"NSPasteboard" c"generalPasteboard";
    fn pasteboard_with_name(name: Id) -> Id = Class c"NSPasteboard" c"pasteboardWithName:";
    fn string_for_type(kind: Id) -> Id = Instance c"NSPasteboard" c"stringForType:";
    fn data_for_type(kind: Id) -> Id = Instance c"NSPasteboard" c"dataForType:";
    fn set_data_for_type(data: Id, kind: Id) -> bool = Instance c"NSPasteboard" c"setData:forType:";
    fn register_for_dragged_types(types: Id) = Instance c"NSView" c"registerForDraggedTypes:";
    fn init_tracking_area(rect: CGRect, options: usize, owner: Id, user_info: Id) -> Id = Instance c"NSTrackingArea" c"initWithRect:options:owner:userInfo:";
    fn add_tracking_area(area: Id) = Instance c"NSView" c"addTrackingArea:";
    fn dragging_pasteboard() -> Id = Protocol c"NSDraggingInfo" c"draggingPasteboard";
    fn dragging_location() -> CGPoint = Protocol c"NSDraggingInfo" c"draggingLocation";
    fn pasteboard_items() -> Id = Instance c"NSPasteboard" c"pasteboardItems";
    fn array_count() -> usize = Instance c"NSArray" c"count";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";
    fn item_string_for_type(kind: Id) -> Id = Instance c"NSPasteboardItem" c"stringForType:";
    fn url_path() -> Id = Instance c"NSURL" c"path";
    fn absolute_string() -> Id = Instance c"NSURL" c"absoluteString";
    fn is_file_url() -> bool = Instance c"NSURL" c"isFileURL";
    fn clear_contents() -> isize = Instance c"NSPasteboard" c"clearContents";
    fn set_string_for_type(string: Id, kind: Id) -> bool = Instance c"NSPasteboard" c"setString:forType:";
    fn release_globally() = Instance c"NSPasteboard" c"releaseGlobally";
    fn new_object() -> Id = Class c"NSObject" c"new";
    fn file_url_with_path(path: Id) -> Id = Class c"NSURL" c"fileURLWithPath:";
    fn set_app_delegate(delegate: Id) = Instance c"NSApplication" c"setDelegate:";
    fn app_delegate() -> Id = Instance c"NSApplication" c"delegate";
    fn set_services_provider(provider: Id) = Instance c"NSApplication" c"setServicesProvider:";
    fn activate_app() = Instance c"NSApplication" c"activate";
    fn ask_to_open_urls(app: Id, urls: Id) = Protocol c"NSApplicationDelegate" c"application:openURLs:";
    fn ask_for_dock_menu(app: Id) -> Id = Protocol c"NSApplicationDelegate" c"applicationDockMenu:";
    fn ask_to_reopen(app: Id, shows: bool) -> bool = Protocol c"NSApplicationDelegate" c"applicationShouldHandleReopen:hasVisibleWindows:";
    fn perform_action_for_item_at_index(index: isize) = Instance c"NSMenu" c"performActionForItemAtIndex:";
    fn init_menu(title: Id) -> Id = Instance c"NSMenu" c"initWithTitle:";
    fn menu_title() -> Id = Instance c"NSMenu" c"title";
    fn menu_items() -> Id = Instance c"NSMenu" c"itemArray";
    fn menu_update() = Instance c"NSMenu" c"update";
    fn add_item(item: Id) = Instance c"NSMenu" c"addItem:";
    fn add_item_with_title(title: Id, action: Sel, key: Id) -> Id = Instance c"NSMenu" c"addItemWithTitle:action:keyEquivalent:";
    fn separator_item() -> Id = Class c"NSMenuItem" c"separatorItem";
    fn pop_up_context_menu(menu: Id, event: Id, view: Id) = Class c"NSMenu" c"popUpContextMenu:withEvent:forView:";
    fn pop_up_at(item: Id, at: CGPoint, view: Id) -> bool = Instance c"NSMenu" c"popUpMenuPositioningItem:atLocation:inView:";
    fn section_header(title: Id) -> Id = Class c"NSMenuItem" c"sectionHeaderWithTitle:";
    fn open_panel() -> Id = Class c"NSOpenPanel" c"openPanel";
    fn set_can_choose_directories(can: bool) = Instance c"NSOpenPanel" c"setCanChooseDirectories:";
    fn set_can_choose_files(can: bool) = Instance c"NSOpenPanel" c"setCanChooseFiles:";
    fn set_can_create_directories(can: bool) = Instance c"NSSavePanel" c"setCanCreateDirectories:";
    fn set_panel_message(text: Id) = Instance c"NSSavePanel" c"setMessage:";
    fn set_panel_prompt(text: Id) = Instance c"NSSavePanel" c"setPrompt:";
    fn begin_sheet(window: Id, done: BlockPtr) = Instance c"NSSavePanel" c"beginSheetModalForWindow:completionHandler:";
    fn panel_url() -> Id = Instance c"NSSavePanel" c"URL";
    fn panel_urls() -> Id = Instance c"NSOpenPanel" c"URLs";
    fn save_panel() -> Id = Class c"NSSavePanel" c"savePanel";
    fn set_name_field(name: Id) = Instance c"NSSavePanel" c"setNameFieldStringValue:";
    fn set_allows_multiple_selection(allows: bool) = Instance c"NSOpenPanel" c"setAllowsMultipleSelection:";
    fn item_title() -> Id = Instance c"NSMenuItem" c"title";
    fn is_separator_item() -> bool = Instance c"NSMenuItem" c"isSeparatorItem";
    fn item_action() -> Sel = Instance c"NSMenuItem" c"action";
    fn item_key_equivalent() -> Id = Instance c"NSMenuItem" c"keyEquivalent";
    fn item_modifier_mask() -> usize = Instance c"NSMenuItem" c"keyEquivalentModifierMask";
    fn is_hidden() -> bool = Instance c"NSMenuItem" c"isHidden";
    fn allows_key_equivalent_when_hidden() -> bool = Instance c"NSMenuItem" c"allowsKeyEquivalentWhenHidden";
    fn item_submenu() -> Id = Instance c"NSMenuItem" c"submenu";
    fn set_submenu(menu: Id) = Instance c"NSMenuItem" c"setSubmenu:";
    fn set_key_equivalent_modifier_mask(mask: usize) = Instance c"NSMenuItem" c"setKeyEquivalentModifierMask:";
    fn set_tag(tag: isize) = Instance c"NSMenuItem" c"setTag:";
    fn set_allows_automatic_key_equivalent_localization(allows: bool) = Instance c"NSMenuItem" c"setAllowsAutomaticKeyEquivalentLocalization:";
    fn set_hidden(hidden: bool) = Instance c"NSMenuItem" c"setHidden:";
    fn set_allows_key_equivalent_when_hidden(allows: bool) = Instance c"NSMenuItem" c"setAllowsKeyEquivalentWhenHidden:";
    fn tag() -> isize = Instance c"NSMenuItem" c"tag";
    fn set_target(target: Id) = Instance c"NSMenuItem" c"setTarget:";
    fn main_menu() -> Id = Instance c"NSApplication" c"mainMenu";
    fn number_of_items() -> isize = Instance c"NSMenu" c"numberOfItems";
    fn item_at_index(index: isize) -> Id = Instance c"NSMenu" c"itemAtIndex:";
    fn index_of_item(item: Id) -> isize = Instance c"NSMenu" c"indexOfItem:";
    fn item_with_tag(tag: isize) -> Id = Instance c"NSMenu" c"itemWithTag:";
    fn submenu() -> Id = Instance c"NSMenuItem" c"submenu";
    fn set_item_title(title: Id) = Instance c"NSMenuItem" c"setTitle:";
    fn set_item_state(state: isize) = Instance c"NSMenuItem" c"setState:";
    fn set_subtitle(text: Id) = Instance c"NSMenuItem" c"setSubtitle:";
    fn item_state() -> isize = Instance c"NSMenuItem" c"state";
    fn windows_menu() -> Id = Instance c"NSApplication" c"windowsMenu";
    fn set_windows_menu(menu: Id) = Instance c"NSApplication" c"setWindowsMenu:";
    fn set_services_menu(menu: Id) = Instance c"NSApplication" c"setServicesMenu:";
    fn set_help_menu(menu: Id) = Instance c"NSApplication" c"setHelpMenu:";
    fn services_menu() -> Id = Instance c"NSApplication" c"servicesMenu";
    fn help_menu() -> Id = Instance c"NSApplication" c"helpMenu";
    fn perform_key_equivalent(event: Id) -> bool = Instance c"NSMenu" c"performKeyEquivalent:";
    fn view_key_equivalent(event: Id) -> bool = Instance c"NSView" c"performKeyEquivalent:";
    fn set_main_menu(menu: Id) = Instance c"NSApplication" c"setMainMenu:";
    fn mouse_down_message(event: Id) = Instance c"NSResponder" c"mouseDown:";
    fn mouse_up_message(event: Id) = Instance c"NSResponder" c"mouseUp:";
    fn mouse_dragged_message(event: Id) = Instance c"NSResponder" c"mouseDragged:";
    fn right_mouse_down_message(event: Id) = Instance c"NSResponder" c"rightMouseDown:";
    fn right_mouse_up_message(event: Id) = Instance c"NSResponder" c"rightMouseUp:";
    fn right_mouse_dragged_message(event: Id) = Instance c"NSResponder" c"rightMouseDragged:";
    fn other_mouse_down_message(event: Id) = Instance c"NSResponder" c"otherMouseDown:";
    fn other_mouse_up_message(event: Id) = Instance c"NSResponder" c"otherMouseUp:";
    fn other_mouse_dragged_message(event: Id) = Instance c"NSResponder" c"otherMouseDragged:";
    fn mouse_moved_message(event: Id) = Instance c"NSResponder" c"mouseMoved:";
    fn mouse_exited_message(event: Id) = Instance c"NSResponder" c"mouseExited:";
    fn scroll_wheel_message(event: Id) = Instance c"NSResponder" c"scrollWheel:";
    fn paste_message(sender: Id) = Instance c"NSTextView" c"paste:";
    fn copy_message(sender: Id) = Instance c"NSTextView" c"copy:";
    fn did_become_key_message(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidBecomeKey:";
    fn did_resign_key_message(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidResignKey:";
    fn will_enter_full_screen_message(notification: Id) = Protocol c"NSWindowDelegate" c"windowWillEnterFullScreen:";
    fn did_enter_full_screen_message(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidEnterFullScreen:";
    fn will_exit_full_screen_message(notification: Id) = Protocol c"NSWindowDelegate" c"windowWillExitFullScreen:";
    fn did_exit_full_screen_message(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidExitFullScreen:";
    fn did_fail_to_enter_full_screen_message(window: Id) = Protocol c"NSWindowDelegate" c"windowDidFailToEnterFullScreen:";
    fn set_marked_text_message(string: Id, selected: NSRange, replacement: NSRange) = Protocol c"NSTextInputClient" c"setMarkedText:selectedRange:replacementRange:";
    fn insert_text_message(string: Id, replacement: NSRange) = Protocol c"NSTextInputClient" c"insertText:replacementRange:";
}

/// Shows the pointer as `pointer` until it is shown otherwise.
pub fn set_pointer(pointer: Pointer) {
    let Some(class) = crate::objc::class(c"NSCursor") else { return };
    // SAFETY: NSCursor answers these class methods with a shared cursor,
    // which answers `set`.
    unsafe {
        let cursor = match pointer {
            Pointer::Arrow => arrow_cursor(class),
            Pointer::Text => ibeam_cursor(class),
            Pointer::ResizeAcross => column_resize_cursor(class),
            Pointer::ResizeDown => row_resize_cursor(class),
            Pointer::Link => pointing_hand_cursor(class),
            Pointer::Grab => open_hand_cursor(class),
            Pointer::Grabbing => closed_hand_cursor(class),
        };
        if !cursor.is_null() {
            set_cursor(cursor);
        }
    }
}

/// The application: one per process.
#[derive(Debug, Clone, Copy)]
pub struct App(Id);

// AppKit asks synchronously whether a system quit may proceed. A handler
// approving that request must answer it without re-entering terminate:.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quit {
    Idle,
    Asking,
    Approved,
}

thread_local! {
    static QUIT: Cell<Quit> = const { Cell::new(Quit::Idle) };
    static SHARED: RefCell<ManuallyDrop<Shared>> = const {
        RefCell::new(ManuallyDrop::new(Shared { open: Vec::new(), spare: Vec::new(), bar: Vec::new(), shown: BTreeMap::new() }))
    };
}

/// What the application's windows have between them. It is never dropped:
/// AppKit may tell of its windows while the process ends, once what a
/// thread keeps for itself is gone.
struct Shared {
    /// The views of the open windows, that of the window in front last: the
    /// one whose window, or a page of it, had the keys last. Before those
    /// that had them come those that never did, the first opened last.
    open: Vec<Id>,
    /// The views of closed windows out of sight, for the next that opens;
    /// each with the state it closed in, which is gone once nothing runs
    /// any longer that was begun for it.
    spare: Vec<(Id, Weak<State>)>,
    /// The items of the menu bar as it was made, and what it shows now that
    /// is not so: what the window in front says.
    bar: Vec<&'static [MenuItem]>,
    shown: BTreeMap<isize, Said>,
}

/// What a window says of a command's item in the menu bar, where that is
/// not as the bar was made.
#[derive(Clone, Default, PartialEq, Eq)]
struct Said {
    title: Option<String>,
    on: bool,
    hidden: bool,
}

/// The view of the window in front, whose the commands of the menu bar are:
/// none with no window open.
fn front() -> Option<Id> {
    SHARED.with_borrow(|shared| shared.open.last().copied())
}

/// Puts the view's window in front of the others: whether it is an open one.
fn come_to_front(view: Id) -> bool {
    let open = SHARED.with_borrow_mut(|shared| {
        let at = shared.open.iter().position(|open| *open == view);
        at.map(|at| shared.open[at..].rotate_left(1)).is_some()
    });
    if open {
        show_bar();
    }
    open
}

/// Has the menu bar say of its commands what the window in front says:
/// what they are called, which are ticked and which hidden.
fn show_bar() {
    let now = front().map(|view| state_of(view).said.borrow().clone()).unwrap_or_default();
    let before = SHARED.with_borrow_mut(|shared| std::mem::replace(&mut shared.shown, now.clone()));
    let made = Said::default();
    for command in before.keys().chain(now.keys()).collect::<BTreeSet<_>>() {
        let (was, is) = (before.get(command).unwrap_or(&made), now.get(command).unwrap_or(&made));
        let Some((menu, item)) = menu_and_item(*command).filter(|_| was != is) else { continue };
        let title = is.title.clone().or_else(|| title_made(*command)).filter(|_| was.title != is.title);
        // SAFETY: an item of a live menu of the menu bar, which keeps the
        // title, and the item before it, at an index below the menu's count.
        unsafe {
            if let Some(Ok(title)) = title.as_deref().map(cf::string) {
                set_item_title(item, title.as_id());
            }
            // NSControlStateValueOn is 1.
            set_item_state(item, isize::from(is.on));
            if was.hidden != is.hidden {
                set_hidden(item, is.hidden);
                let at = index_of_item(menu, item);
                let ends = at + 1 == number_of_items(menu) || is_separator_item(item_at_index(menu, at + 1));
                let line = if at > 0 && ends { item_at_index(menu, at - 1) } else { std::ptr::null_mut() };
                if !line.is_null() && is_separator_item(line) {
                    set_hidden(line, is.hidden);
                }
            }
        }
    }
}

/// What the menu bar was made to call a command.
fn title_made(command: isize) -> Option<String> {
    SHARED.with_borrow(|shared| {
        shared.bar.iter().copied().flatten().find_map(|item| match item {
            MenuItem::Command(title, number, ..) if *number == command => Some((*title).to_owned()),
            _ => None,
        })
    })
}

impl App {
    pub fn new(policy: Policy) -> Result<App, String> {
        os()?;
        let class = objc::class(c"NSApplication").ok_or("no NSApplication")?;
        // SAFETY: the shared application lives for the whole process.
        let app = unsafe { shared_application(class) };
        if app.is_null() {
            return Err("no application".into());
        }
        // SAFETY: the shared application, and a policy it knows. Asking for
        // the policy it has already (a command line's is Prohibited) fails,
        // so what counts is the policy it ends up with.
        if unsafe { !set_activation_policy(app, policy as isize) && activation_policy(app) != policy as isize } {
            return Err("cannot set the application's activation policy".into());
        }
        Ok(App(app))
    }

    /// Runs the application's event loop: it returns only by ending the
    /// process.
    pub fn run(&self) {
        // SAFETY: the shared application, on the main thread.
        unsafe { run(self.0) }
    }

    pub fn terminate(&self) {
        if QUIT.replace(Quit::Approved) != Quit::Idle {
            return;
        }
        // SAFETY: as above.
        unsafe { terminate(self.0, std::ptr::null_mut()) }
        QUIT.set(Quit::Idle);
    }

    /// Exercise the same AppKit entry points as the Dock and red button
    /// between events, when the view can process a close synchronously.
    pub fn request_close(&self, view: View, window_only: bool) {
        extern "C" fn close_window(view: *mut c_void) {
            // SAFETY: the served view and its window live for this process.
            unsafe { perform_close(view_window(view.cast()), std::ptr::null_mut()) }
        }
        extern "C" fn quit_app(app: *mut c_void) {
            // SAFETY: the shared application, on its main thread.
            unsafe { terminate(app.cast(), std::ptr::null_mut()) }
        }
        // SAFETY: both objects live through the next turn of the main loop.
        unsafe {
            if window_only {
                crate::dispatch::main_async(view.0.cast(), close_window);
            } else {
                crate::dispatch::main_async(self.0.cast(), quit_app);
            }
        }
    }

    /// Whether the application looks dark: as the system does, unless
    /// `set_appearance` said otherwise.
    pub fn dark(&self) -> Result<bool, String> {
        crate::objc::autoreleasepool(|| {
            let names = [cf::string(AQUA)?, cf::string(DARK_AQUA)?];
            let mut ids = [names[0].as_id(), names[1].as_id()];
            let class = objc::class(c"NSArray").ok_or("no NSArray")?;
            // SAFETY: the shared application; an array of two names, which
            // outlive it; the name it returns is one of them, or nil.
            let best = unsafe { best_match_from_appearances_with_names(effective_appearance(self.0), array_with_objects(class, ids.as_mut_ptr(), 2)) };
            // SAFETY: an NSString or nil.
            Ok(unsafe { cf::text(best) } == DARK_AQUA)
        })
    }

    /// Makes the application look dark or light whatever the system's
    /// appearance, or as it, for None.
    pub fn set_appearance(&self, dark: Option<bool>) -> Result<(), String> {
        let appearance = appearance(dark)?;
        // SAFETY: the shared application, and an appearance or nil.
        unsafe { set_application_appearance(self.0, appearance) };
        Ok(())
    }

    /// Shows `label` on the application's icon in the Dock, or nothing.
    pub fn set_badge(&self, label: Option<&str>) -> Result<(), String> {
        let label = label.map(cf::string).transpose()?;
        // SAFETY: the shared application's Dock tile lives as long as it;
        // a string or nil for the label, which the tile copies.
        unsafe { set_badge_label(dock_tile(self.0), label.as_ref().map_or(std::ptr::null_mut(), |label| label.as_id())) };
        Ok(())
    }
}

/// The identifier of the bundle the running program is in, as macOS knows
/// it; none for a program outside one.
pub fn bundle() -> Option<String> {
    let class = crate::objc::class(c"NSBundle")?;
    crate::objc::autoreleasepool(|| {
        // SAFETY: the main bundle lives as long as the process; its
        // identifier, autoreleased, is read within the pool.
        unsafe {
            let bundle = main_bundle(class);
            let identifier = if bundle.is_null() { std::ptr::null_mut() } else { bundle_identifier(bundle) };
            (!identifier.is_null()).then(|| cf::text(identifier))
        }
    })
}

/// The path of the main bundle the running program is in, as macOS knows it.
pub fn bundle_path() -> Option<String> {
    let class = crate::objc::class(c"NSBundle")?;
    crate::objc::autoreleasepool(|| {
        // SAFETY: the main bundle lives as long as the process; its path,
        // autoreleased, is read within the pool.
        unsafe {
            let bundle = main_bundle(class);
            let path = if bundle.is_null() { std::ptr::null_mut() } else { bundle_path_of(bundle) };
            (!path.is_null()).then(|| cf::text(path))
        }
    })
}

/// Opens `uri` as macOS does: with whatever app handles its scheme, which
/// comes to the front.
pub fn open_url(uri: &str) -> Result<(), String> {
    let (Some(workspace), Some(url_class)) = (crate::objc::class(c"NSWorkspace"), crate::objc::class(c"NSURL")) else {
        return Err("AppKit cannot open links".into());
    };
    let string = cf::string(uri)?;
    // SAFETY: NSURL answers a string with a URL or nil, autoreleased; the
    // shared workspace lives as long as the process.
    let opened = unsafe {
        let url = url_with_string(url_class, string.as_id());
        !url.is_null() && open_url_in(shared_workspace(workspace), url)
    };
    if opened { Ok(()) } else { Err(format!("macOS cannot open {uri}")) }
}

/// Shows the file at `path` in the Finder, chosen in its folder.
pub fn show_file(path: &str) -> Result<(), String> {
    let workspace = crate::objc::class(c"NSWorkspace").ok_or("AppKit cannot show files")?;
    let (file, root) = (cf::string(path)?, cf::string("")?);
    // SAFETY: the shared workspace lives as long as the process; it reads
    // both strings within the call.
    let shown = unsafe { select_file(shared_workspace(workspace), file.as_id(), root.as_id()) };
    if shown { Ok(()) } else { Err(format!("macOS cannot show {path}")) }
}

/// Whether the person asked this computer for less motion: System Settings ›
/// Accessibility › Display › Reduce Motion.
pub fn less_motion() -> bool {
    let Some(workspace) = crate::objc::class(c"NSWorkspace") else { return false };
    // SAFETY: the shared workspace lives as long as the process.
    unsafe { should_reduce_motion(shared_workspace(workspace)) }
}

/// Whether the person asked this computer for more contrast: System Settings
/// › Accessibility › Display › Increase Contrast.
pub fn more_contrast() -> bool {
    let Some(workspace) = crate::objc::class(c"NSWorkspace") else { return false };
    // SAFETY: the shared workspace lives as long as the process.
    unsafe { should_increase_contrast(shared_workspace(workspace)) }
}

/// The names of the light and dark appearances: `NSAppearanceNameAqua`
/// and `NSAppearanceNameDarkAqua`, whose values are their names.
const AQUA: &str = "NSAppearanceNameAqua";
const DARK_AQUA: &str = "NSAppearanceNameDarkAqua";

/// The dark or the light appearance, or nil for None. AppKit keeps the
/// appearances it names for the life of the process.
fn appearance(dark: Option<bool>) -> Result<Id, String> {
    let Some(dark) = dark else { return Ok(std::ptr::null_mut()) };
    let class = objc::class(c"NSAppearance").ok_or("no NSAppearance")?;
    let name = cf::string(if dark { DARK_AQUA } else { AQUA })?;
    // SAFETY: an appearance's name.
    let appearance = unsafe { appearance_named(class, name.as_id()) };
    if appearance.is_null() { Err("no such appearance".into()) } else { Ok(appearance) }
}

/// A window, holding the one view Moonship draws into.
///
/// Neither is ever freed: when a window closes, AppKit may be in the
/// middle of giving its view an event, and other threads have the view's
/// address to wake it by. Both wait for the next window that opens.
#[derive(Debug)]
pub struct Window {
    view: View,
}

impl Window {
    /// A window `size` points, its view drawn by `device`, its events going
    /// to `handler`; its frames readable back, for tests. A `seamless` one
    /// draws under its title bar, which shows only its buttons.
    pub fn new(title: &str, size: (f64, f64), device: &Device, readable: bool, seamless: bool, handler: Box<dyn Handler>) -> Result<Window, String> {
        let class = view_class()?;
        // Told which window has the keys, from the first window on.
        delegate()?;
        let title = cf::string(title)?;
        let rect = CGRect { origin: CGPoint::default(), size: CGSize { width: size.0, height: size.1 } };
        // Titled, closable, miniaturizable and resizable, and its view
        // under its title bar if seamless.
        let style = if seamless { 15 | 1 << 15 } else { 15 };
        objc::autoreleasepool(|| {
            let layer = new_layer()?;
            // SAFETY: a live layer and the device its frames are drawn by.
            unsafe {
                set_device(layer.id(), device.id());
                set_framebuffer_only(layer.id(), !readable);
            }
            let fixed_scale = readable.then_some(2.0);
            if let Some(view) = spare(style) {
                // SAFETY: a live view of the class in its live window, which
                // copies the title; nobody hears how they are made ready.
                unsafe {
                    let window = view_window(view);
                    set_window_appearance(window, std::ptr::null_mut());
                    set_title(window, title.as_id());
                    set_content_size(window, rect.size);
                    set_frame_origin(window, rect.origin);
                    make_first_responder(window, view);
                    give(view, State::new(view, layer, fixed_scale, handler));
                }
                // What a view hears as it comes into a new window.
                deliver(view, Event::Appearance);
                return Ok(open(view));
            }
            let window_class = objc::class(c"NSWindow").ok_or("no NSWindow")?;
            // SAFETY: alloc and init make objects this side owns, and never
            // gives up: the window, which keeps its view, and the state;
            // the display link and layer are retained from autoreleased
            // objects within the pool.
            unsafe {
                // Buffered, and made now.
                let window = init_window(cf::alloc(window_class), rect, style, 2, false);
                if window.is_null() {
                    return Err("no window".into());
                }
                set_released_when_closed(window, false);
                // Moonship keeps its Terminals and its tabs itself: AppKit,
                // left to keep the window's state for a relaunch and to
                // offer tabs of its own, does work for them while the App
                // rests.
                set_restorable(window, false);
                // NSWindowTabbingModeDisallowed.
                set_tabbing_mode(window, 2);
                // NSWindowCollectionBehaviorFullScreenPrimary: the window
                // may take the whole screen, as its green button and ⌃⌘F
                // ask.
                set_collection_behavior(window, collection_behavior(window) | 1 << 7);
                set_title(window, title.as_id());
                if seamless {
                    set_titlebar_appears_transparent(window, true);
                    // NSWindowTitleHidden.
                    set_title_visibility(window, 1);
                }
                let view = init_view(cf::alloc(class), rect);
                if view.is_null() {
                    return Err("no view".into());
                }
                give(view, State::new(view, layer, fixed_scale, handler));
                set_wants_layer(view, true);
                set_content_view(window, view);
                set_window_delegate(window, view);
                make_first_responder(window, view);
                set_accepts_mouse_moved_events(window, true);
                // The last window under the pointer fits its terminals, even
                // before activation. Enter/exit, movement, always, visible rect.
                let tracking = objc::class(c"NSTrackingArea").ok_or("no NSTrackingArea")?;
                let area = Retained::take(init_tracking_area(cf::alloc(tracking), CGRect::default(), 0x01 | 0x02 | 0x80 | 0x200, view, std::ptr::null_mut())).ok_or("no tracking area")?;
                add_tracking_area(view, area.id());
                // Files and text may be dropped on it, as on any terminal.
                let array = objc::class(c"NSArray").ok_or("no NSArray")?;
                let mut types = [cf::string(FILE_URL)?, cf::string(PLAIN_TEXT)?];
                let mut ids = types.iter_mut().map(|t| t.as_id()).collect::<Vec<_>>();
                register_for_dragged_types(view, array_with_objects(array, ids.as_mut_ptr(), ids.len()));
                let link = Retained::retain(display_link(view, view, objc::sel(c"step:"))).ok_or("no display link")?;
                let run_loop = main_run_loop(objc::class(c"NSRunLoop").ok_or("no NSRunLoop")?);
                add_to_run_loop(link.id(), run_loop, loaded().cf.kCFRunLoopCommonModes.cast_mut().cast());
                set_paused(link.id(), true);
                *state_of(view).link.borrow_mut() = Some(link);
                Ok(open(view))
            }
        })
    }

    /// AppKit's window.
    fn id(&self) -> Id {
        // SAFETY: a live view, in its window.
        unsafe { view_window(self.view.0) }
    }

    /// Makes the window, and what AppKit draws of it, look dark or light
    /// whatever the application's appearance, or as it, for None.
    pub fn set_appearance(&self, dark: Option<bool>) -> Result<(), String> {
        let appearance = appearance(dark)?;
        // SAFETY: a live window, and an appearance or nil.
        unsafe { set_window_appearance(self.id(), appearance) };
        place_lights(self.view.0);
        Ok(())
    }

    /// Keeps the window's place and size in the user's defaults under
    /// `name`, as AppKit does for a window so named, and takes them from
    /// there now if they were kept, which it tells: it opens where it was
    /// left, and in the middle of the screen the first time. A name is one
    /// window's while that is open: another that asks for it stays in the
    /// middle.
    pub fn remember_frame(&self, name: &str) -> Result<bool, String> {
        let name = crate::cf::string(name)?;
        // SAFETY: a live window, and a string it copies.
        unsafe {
            center_window(self.id());
            let kept = set_frame_using_name(self.id(), name.as_id());
            set_frame_autosave_name(self.id(), name.as_id());
            Ok(kept)
        }
    }

    /// Puts the window a step right of another one's and down from it, on
    /// that one's screen, and a step further where one stands there: none
    /// opens right over another. It is made smaller where the screen ends
    /// before it would.
    pub fn stand_beside(&self, other: View) {
        let (own, open) = (self.view.0, SHARED.with_borrow(|shared| shared.open.clone()));
        // SAFETY: live views' live windows, and the screen one is on.
        unsafe {
            let (window, other) = (view_window(own), view_window(other.0));
            let taken: Vec<CGRect> = open.into_iter().filter(|view| *view != own).map(|view| window_frame(view_window(view))).collect();
            let screen = window_screen(other);
            let room = (!screen.is_null()).then(|| visible_frame(screen));
            set_window_frame(window, crate::frame::beside(window_frame(other), window_frame(window).size, &taken, room), false);
        }
    }

    /// Shows the window in front, and makes it the key window.
    pub fn show(&self) {
        self.view.show();
    }

    pub fn view(&self) -> View {
        self.view
    }
}

impl Drop for Window {
    /// Closes the window: it leaves the screen, with what hangs on it. Its
    /// handler is told of nothing any longer, not of this either, and goes:
    /// at once, or after the event it is at.
    fn drop(&mut self) {
        let (view, window) = (self.view.0, self.id());
        // The pages of the browser are the other windows' from now on.
        let _ = crate::browser::call(view, "unbind");
        let state = state_of(view);
        state.open.set(false);
        SHARED.with_borrow_mut(|shared| shared.open.retain(|open| *open != view));
        objc::autoreleasepool(|| {
            // SAFETY: the live window and view, which stay; what hangs on
            // the window lives while it does; the function takes back the
            // context it is given.
            unsafe {
                // Another window may have its name, and open where it was.
                if let Ok(name) = cf::string("") {
                    set_frame_autosave_name(window, name.as_id());
                }
                let sheet = attached_sheet(window);
                if !sheet.is_null() {
                    end_sheet(window, sheet);
                }
                // The pages of the browser, which would come back with the
                // next window on this view.
                let hanging = child_windows(window);
                let count = if hanging.is_null() { 0 } else { array_count(hanging) };
                for page in (0..count).map(|i| array_object_at(hanging, i)).collect::<Vec<_>>() {
                    remove_child_window(window, page);
                    order_out(page, std::ptr::null_mut());
                }
                close_window(window);
                if let Some(link) = state.link.borrow().as_ref() {
                    set_paused(link.id(), true);
                }
                give(view, State::closed(view, state.layer.clone()));
                let closed = Box::new((view, Rc::downgrade(&state)));
                crate::dispatch::main_after(OUT_OF_SIGHT, Box::into_raw(closed).cast(), out_of_sight);
            }
        });
        show_bar();
    }
}

/// How long after it closed a window may be seen: one that fills the screen
/// slides away.
const OUT_OF_SIGHT: Duration = Duration::from_secs(1);

/// Keeps a closed window for the next that opens, and gives back what it
/// drew in: two surfaces as large as it was. They go with their layer, which
/// told of another size keeps them until it is drawn in again.
extern "C" fn out_of_sight(closed: *mut c_void) {
    // SAFETY: what the window gave as it closed.
    let (view, closed) = *unsafe { Box::from_raw(closed.cast::<(Id, Weak<State>)>()) };
    if let Ok(layer) = new_layer() {
        // SAFETY: a live view of the class.
        unsafe { give(view, State::closed(view, layer)) }
    }
    SHARED.with_borrow_mut(|shared| shared.spare.push((view, closed)));
}

/// Counts the view's window among the open ones, which its handler hears
/// the size of now.
fn open(view: Id) -> Window {
    SHARED.with_borrow_mut(|shared| shared.open.insert(0, view));
    show_bar();
    fit(view);
    Window { view: View(view) }
}

/// The view of a closed window whose style is `style`, to open another on:
/// one that nothing runs for any longer, as a menu shown in it, and that is
/// out of full screen and of the Dock.
fn spare(style: usize) -> Option<Id> {
    SHARED.with_borrow_mut(|shared| {
        let at = shared.spare.iter().position(|(view, closed)| {
            // SAFETY: a live view, in its live window.
            closed.strong_count() == 0 && unsafe {
                let window = view_window(*view);
                style_mask(window) == style && !is_miniaturized(window)
            }
        })?;
        Some(shared.spare.remove(at).0)
    })
}

/// A layer to draw a window's frames in, which has no surface yet.
fn new_layer() -> Result<Retained, String> {
    let space = Space::srgb()?;
    let class = objc::class(c"CAMetalLayer").ok_or("no CAMetalLayer")?;
    objc::autoreleasepool(|| {
        // SAFETY: an autoreleased layer, retained within the pool, and
        // values its methods take.
        unsafe {
            let layer = Retained::retain(metal_layer(class)).ok_or("no layer")?;
            set_pixel_format(layer.id(), crate::metal::PixelFormat::Bgra8 as usize);
            set_opaque(layer.id(), true);
            set_colorspace(layer.id(), space.0.as_ptr());
            // Two surfaces to draw in, each the window's size in pixels,
            // rather than three: AppKit keeps a third, once a run of
            // frames has made it, as long as the window. Measured on a
            // 120 Hz display, six rounds of three `cat`s of a large file
            // against three: the App held 54 MB rather than 69 after,
            // output went as fast or faster (343.7 MB/s against 338.5,
            // the mean), each `cat` took less of the processor, and
            // frames kept the display's pace; some 3 to 4% of frames
            // waited for a surface during the flood, up to 14 ms.
            set_maximum_drawable_count(layer.id(), 2);
            Ok(layer)
        }
    })
}

/// Where the first of the window's three buttons has its middle, from the
/// left and from the top: in the middle of the line the App draws there.
const LIGHTS: f64 = 26.0;

/// From the middle of one of them to the next one's, as AppKit has them.
const LIGHTS_STEP: f64 = 23.0;

/// The buttons, and the part of AppKit's title bar that holds them.
fn lights(window: Id) -> Option<([Id; 3], Id)> {
    // SAFETY: a live window; the buttons and the views around them are
    // AppKit's own.
    unsafe {
        let buttons = [0, 1, 2].map(|kind| standard_window_button(window, kind));
        if buttons.iter().any(|button| button.is_null()) {
            return None;
        }
        let bar = superview(buttons[0]);
        let holder = if bar.is_null() { bar } else { superview(bar) };
        (!holder.is_null()).then_some((buttons, holder))
    }
}

/// Puts the window's buttons there. AppKit keeps them in a title bar lower
/// than that line, so the bar is made as high as the line.
fn place_lights(view: Id) {
    // SAFETY: a live view in its live window, and views that are only moved.
    unsafe {
        let window = view_window(view);
        // Full screen has a bar of its own: NSWindowStyleMaskFullScreen. A
        // window without the App's line keeps AppKit's.
        if window.is_null() || style_mask(window) & (1 << 14 | 1 << 15) != 1 << 15 {
            return;
        }
        let Some((buttons, holder)) = lights(window) else { return };
        follow_lights(view, [buttons[0], buttons[1], buttons[2], holder]);
        let put = |view: Id, frame: CGRect| {
            if view_frame(view) != frame {
                set_view_frame(view, frame);
            }
        };
        let height = 2.0 * LIGHTS;
        let mut frame = view_frame(holder);
        frame.origin.y = window_frame(window).size.height - height;
        frame.size.height = height;
        put(holder, frame);
        for (at, button) in buttons.into_iter().enumerate() {
            let mut frame = view_frame(button);
            frame.origin.x = LIGHTS - frame.size.width / 2.0 + at as f64 * LIGHTS_STEP;
            frame.origin.y = (height - frame.size.height) / 2.0;
            put(button, frame);
        }
    }
}

/// AppKit puts them back whenever it lays its bar out: as the window is
/// resized, gets another title or comes to the front. Each time, they are
/// moved again before anything is drawn. It also makes new ones, as once
/// the window may fill the screen.
fn follow_lights(view: Id, parts: [Id; 4]) {
    let state = state_of(view);
    let known = state.lights.replace(parts);
    let Some(class) = objc::class(c"NSNotificationCenter").filter(|_| known != parts) else { return };
    let Ok(moved) = cf::string("NSViewFrameDidChangeNotification") else { return };
    for part in parts.into_iter().filter(|part| !known.contains(part)) {
        // SAFETY: live views. The center forgets the observer with its view.
        unsafe {
            set_posts_frame_changed(part, true);
            add_observer(notification_center(class), view, objc::sel(c"lightsMoved:"), moved.as_id(), part);
        }
    }
}

extern "C" fn lights_moved(this: Id, _: Sel, _: Id) {
    place_lights(this);
}

/// A color space this side owns.
struct Space(Cf);

impl Space {
    fn srgb() -> Result<Space, String> {
        let os = os()?;
        // SAFETY: a color space's name; a Create function's result is owned.
        unsafe { Cf::take((os.cg.CGColorSpaceCreateWithName)(os.cg.kCGColorSpaceSRGB)) }.map(Space).ok_or_else(|| "no sRGB".into())
    }
}

/// The view, which lives as long as the process: only ever used on the
/// main thread. Once its window closed it is taken again for another that
/// opens, but not before the handler it had is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View(Id);

impl View {
    /// The view AppKit knows by this address, one of the class defined here.
    pub(crate) fn of(view: Id) -> View {
        View(view)
    }

    pub(crate) fn id(self) -> Id {
        self.0
    }

    /// How many pixels a point has in it now.
    pub(crate) fn points(self) -> f64 {
        state_of(self.0).size.get().2.max(0.1)
    }

    /// Run a browser action on this window's main thread.
    pub fn browser(self, action: &str) -> Result<String, String> {
        crate::browser::call(self.0, action)
    }

    /// Asks for an [`Event::Frame`] when the display next refreshes; at
    /// once if the window is not on the screen, where no display paces it.
    pub fn request_frame(self) {
        let state = state_of(self.0);
        state.wanted.set(true);
        // SAFETY: a live view in a live window.
        if unsafe { !is_visible(view_window(self.0)) } {
            if !state.dispatched.replace(true) {
                // SAFETY: the view lives as long as the process.
                unsafe { crate::dispatch::main_async(self.0.cast(), frame_now) }
            }
            return;
        }
        if let Some(link) = state.link.borrow().as_ref() {
            // SAFETY: a live display link.
            unsafe { set_paused(link.id(), false) }
        }
    }

    /// Moves the window with the pointer from the press of the left button
    /// being handled, as its title bar would; pressed twice, does what the
    /// user's settings say a double click on a title bar does: zooms the
    /// window, minimizes it, or nothing. Whether a press was being handled.
    pub fn move_window(self) -> bool {
        // NSEventTypeLeftMouseDown.
        const PRESS: usize = 1;
        let (Some(app), Some(defaults)) = (objc::class(c"NSApplication"), objc::class(c"NSUserDefaults")) else { return false };
        // SAFETY: the application's event being handled, if any, a live
        // view's live window, and the user's defaults, whose string, if
        // any, is read at once.
        unsafe {
            let event = current_event(shared_application(app));
            if event.is_null() || event_type(event) != PRESS {
                return false;
            }
            let window = view_window(self.0);
            // NSWindowStyleMaskFullScreen: a full-screen window cannot be dragged or zoomed.
            if style_mask(window) & (1 << 14) != 0 {
                return false;
            }
            if click_count(event) < 2 {
                perform_window_drag(window, event);
                return true;
            }
            let action = cf::string("AppleActionOnDoubleClick").ok().map(|key| string_for_key(standard_user_defaults(defaults), key.as_id()));
            match action.filter(|action| !action.is_null()).map(|action| string_of(action)).as_deref() {
                Some("Minimize") => miniaturize(window, std::ptr::null_mut()),
                Some("None") => {}
                _ => zoom(window, std::ptr::null_mut()),
            }
            true
        }
    }

    /// Whether some of the window shows on a screen: it is not hidden,
    /// minimized, or covered whole by other windows.
    pub fn on_screen(self) -> bool {
        // NSWindowOcclusionStateVisible.
        const SHOWN: usize = 1 << 1;
        // SAFETY: a live view in a live window.
        unsafe {
            let window = view_window(self.0);
            is_visible(window) && occlusion_state(window) & SHOWN != 0
        }
    }

    /// Whether the window is in the Dock.
    pub fn minimized(self) -> bool {
        // SAFETY: a live view in a live window.
        state_of(self.0).minimized.get() || unsafe { is_miniaturized(view_window(self.0)) }
    }

    /// The next drawable to draw a frame into; None if the display has none
    /// free.
    pub fn next_drawable(self) -> Option<Drawable> {
        // SAFETY: a live layer; an autoreleased drawable, retained.
        unsafe { Retained::retain(next_drawable(state_of(self.0).layer.id())) }.map(Drawable)
    }

    /// How many surfaces the window draws in, at most.
    pub fn surfaces(self) -> usize {
        // SAFETY: a live layer.
        unsafe { maximum_drawable_count(state_of(self.0).layer.id()) }
    }

    /// Whether AppKit keeps the window's state for a relaunch.
    pub fn restorable(self) -> bool {
        // SAFETY: a live view, in its window.
        unsafe { is_restorable(view_window(self.0)) }
    }

    /// How the window takes to AppKit's tabs: 2 when it is offered none.
    pub fn tabbing_mode(self) -> isize {
        // SAFETY: a live view, in its window.
        unsafe { tabbing_mode(view_window(self.0)) }
    }

    /// The window's `NSWindowCollectionBehavior` flags.
    pub fn collection_behavior(self) -> usize {
        // SAFETY: a live view, in its window.
        unsafe { collection_behavior(view_window(self.0)) }
    }

    /// Whether AppKit moves the window by a press on the view, as it would
    /// by its title bar.
    pub fn press_moves_window(self) -> bool {
        // SAFETY: a live view.
        unsafe { can_move_window(self.0) }
    }

    /// The view's size in pixels, and pixels to a point.
    pub fn size(self) -> (usize, usize, f64) {
        state_of(self.0).size.get()
    }

    /// Where the text cursor is, in pixels from the view's top left: input
    /// methods put their candidates by it.
    pub fn set_text_cursor(self, x: usize, y: usize, width: usize, height: usize) {
        let scale = self.size().2;
        let rect = CGRect { origin: CGPoint { x: x as f64 / scale, y: y as f64 / scale }, size: CGSize { width: width as f64 / scale, height: height as f64 / scale } };
        state_of(self.0).cursor.set(rect);
    }

    /// Where the text cursor was last said to be, in pixels from the view's
    /// top left: its place, its width and its height.
    pub fn text_cursor(self) -> [usize; 4] {
        let (scale, rect) = (self.size().2, state_of(self.0).cursor.get());
        [rect.origin.x, rect.origin.y, rect.size.width, rect.size.height].map(|points| (points * scale).round() as usize)
    }

    /// Resizes the window to make the view `width` by `height` points.
    pub fn set_size(self, width: f64, height: f64) {
        // SAFETY: a live view in a live window.
        unsafe { set_content_size(view_window(self.0), CGSize { width, height }) }
    }

    /// Makes the view's window, and what AppKit draws of it, look dark or
    /// light whatever the application's appearance, or as it, for None.
    pub fn set_window_appearance(self, dark: Option<bool>) -> Result<(), String> {
        let appearance = appearance(dark)?;
        // SAFETY: a view in a window, and an appearance or nil.
        unsafe { set_window_appearance(view_window(self.0), appearance) };
        Ok(())
    }

    /// Something any thread can wake the main thread with.
    pub fn waker(self) -> Waker {
        let wake = state_of(self.0).wake.clone();
        let since = wake.handed().len();
        Waker { wake, since }
    }

    /// As [`View::waker`], for what stays with this window whatever goes on
    /// in another.
    pub fn own_waker(self) -> Waker {
        Waker { since: NOBODY - 1, ..self.waker() }
    }

    /// What was begun for this window until now goes on in the other: from
    /// here on it wakes that one too, and that one alone once this closed.
    pub fn hand_wakes(self, to: View) {
        let with = to.waker();
        if self != to {
            state_of(self.0).wake.handed().push(with);
        }
    }

    /// Hands the view a key as AppKit would: for tests, which have no
    /// keyboard. Its `base` and `shifted` are taken for the layout's, so
    /// that a test passes whatever layout the user has; the text input
    /// methods make its `text`.
    pub fn key(self, key: &Key) -> Result<(), String> {
        self.hand_key(key, false).map(drop)
    }

    /// Whether the command the window is told now comes of a key that is held
    /// down and repeats.
    pub fn repeats(self) -> bool {
        state_of(self.0).repeats.get()
    }

    /// Asks the view alone, as AppKit does before the menus, whether a
    /// pressed key is one it takes in place of a menu's: whether it took it.
    pub fn key_equivalent(self, key: &Key) -> Result<bool, String> {
        self.hand_key(key, true)
    }

    fn hand_key(self, key: &Key, only_the_view: bool) -> Result<bool, String> {
        let kind = key.kind.ok_or("no kind of key event")?;
        let unmodified_text = if key.modifiers & modifiers::SHIFT != 0 { &key.shifted } else { &key.base };
        let (characters, unmodified) = (cf::string(&key.characters)?, cf::string(unmodified_text)?);
        let class = objc::class(c"NSEvent").ok_or("no NSEvent")?;
        let app = objc::class(c"NSApplication").ok_or("no NSApplication")?;
        let (event_kind, message): (usize, unsafe fn(Id, Id)) = match kind {
            KeyKind::Down => (KEY_DOWN, key_down_message),
            KeyKind::Up => (KEY_UP, key_up_message),
            KeyKind::Modifiers => (FLAGS_CHANGED, flags_changed_message),
        };
        let state = state_of(self.0);
        *state.pretended.borrow_mut() = Some((key.base.clone(), key.shifted.clone(), key.repeat));
        let sent = objc::autoreleasepool(|| {
            // SAFETY: an autoreleased event used within the pool, sent to a
            // live view.
            unsafe {
                let event = key_event(class, event_kind, CGPoint::default(), key.modifiers, 0.0, 0, std::ptr::null_mut(), characters.as_id(), unmodified.as_id(), key.repeat, key.code);
                if event.is_null() {
                    return Err("no event".to_string());
                }
                // As AppKit does, the view has a pressed key held with Command
                // or Control first, then the menus have it, or one held with
                // fn: a key with none of them is the view's alone, as the
                // Edit menu's Emoji & Symbols, which AppKit adds, is fn and E.
                let down = kind == KeyKind::Down;
                if only_the_view {
                    return Ok(down && view_key_equivalent(self.0, event));
                }
                let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0;
                if down && held && view_key_equivalent(self.0, event) {
                    return Ok(true);
                }
                let menu = main_menu(shared_application(app));
                let for_menus = held || key.modifiers & modifiers::FUNCTION != 0;
                if down && for_menus && !menu.is_null() {
                    // AppKit's NSMenu ignores Shift on synthetic NSEvents made
                    // with keyEventWithType:; a CGEvent-backed NSEvent matches
                    // Shift as a real keyboard does, whenever the host layout
                    // produces the same character for this key.
                    let menu_event = cg_menu_event(class, key, unmodified_text).unwrap_or(event);
                    if perform_key_equivalent(menu, menu_event) {
                        return Ok(true);
                    }
                }
                // On a key window, an NSTextInputClient whose
                // performKeyEquivalent: and menus leave a StandardKeyBinding.dict
                // Command key gets doCommandBySelector:, never keyDown:.
                let page = crate::web::first(self);
                if down && page.is_none() && standard_command_binding(key) {
                    do_command(self.0, objc::sel(c"doCommandBySelector:"), objc::sel(c"noop:"));
                    return Ok(true);
                }
                message(page.unwrap_or(self.0), event);
                Ok(true)
            }
        });
        state.pretended.borrow_mut().take();
        sent
    }

    /// Gives the application its menu bar, which all its windows have
    /// between them. AppKit handles the keys of its items before the view
    /// sees them; a command is told to the window in front: the one that
    /// has the keys, or whose page has them, or else had them last. What
    /// each window says of the items holds in the new bar too.
    pub fn set_menus(self, menus: &[Menu]) -> Result<(), String> {
        let app = objc::class(c"NSApplication").ok_or("no NSApplication")?;
        let menu_class = objc::class(c"NSMenu").ok_or("no NSMenu")?;
        let item_class = objc::class(c"NSMenuItem").ok_or("no NSMenuItem")?;
        let delegate = delegate()?;
        objc::autoreleasepool(|| {
            // SAFETY: alloc and init (or new) make objects this side owns,
            // which the menus they are added to retain; items a menu makes
            // belong to it. A menu item does not retain its target, the
            // delegate, which lives as long as the process.
            unsafe {
                let bar = Retained::take(init_menu(cf::alloc(menu_class), cf::string("")?.as_id())).ok_or("no menu")?;
                for group in menus {
                    let menu = Retained::take(init_menu(cf::alloc(menu_class), cf::string(group.title)?.as_id())).ok_or("no menu")?;
                    for item in group.items {
                        let (title, action, key, mask) = match *item {
                            MenuItem::Separator => {
                                add_item(menu.id(), separator_item(item_class));
                                continue;
                            }
                            MenuItem::Services => {
                                let services = Retained::take(init_menu(cf::alloc(menu_class), cf::string("Services")?.as_id())).ok_or("no menu")?;
                                let holder = Retained::take(new_object(item_class)).ok_or("no menu item")?;
                                set_item_title(holder.id(), cf::string("Services")?.as_id());
                                set_submenu(holder.id(), services.id());
                                add_item(menu.id(), holder.id());
                                set_services_menu(shared_application(app), services.id());
                                continue;
                            }
                            MenuItem::Action(title, action, key, mask) => (title, action, key, mask),
                            MenuItem::Command(title, _, key, mask) => (title, c"command:", key, mask),
                            MenuItem::Heading(ref title) => {
                                add_item(menu.id(), section_header(item_class, cf::string(title)?.as_id()));
                                continue;
                            }
                            MenuItem::Choice(..) | MenuItem::Chosen(..) => continue,
                            MenuItem::Hidden(_, key, mask) => ("", c"command:", key, mask),
                        };
                        let added = add_item_with_title(menu.id(), cf::string(title)?.as_id(), objc::sel(action), cf::string(key)?.as_id());
                        if mask != modifiers::COMMAND {
                            set_key_equivalent_modifier_mask(added, mask);
                        }
                        // AppKit moves ⌘/ on a layout that types / with Shift,
                        // as a Turkish one does, to a key that neither ⌘/
                        // nor ⌘⇧7 reaches; left where it is, it is matched by
                        // what the key types, ⌘⇧7 there, as Xcode's ⌘/ is.
                        if key == "/" {
                            set_allows_automatic_key_equivalent_localization(added, false);
                        }
                        if let MenuItem::Command(_, command, _, _) | MenuItem::Hidden(command, _, _) = *item {
                            set_tag(added, command);
                            set_target(added, delegate);
                        }
                        if let MenuItem::Hidden(..) = *item {
                            set_hidden(added, true);
                            set_allows_key_equivalent_when_hidden(added, true);
                        }
                    }
                    let holder = Retained::take(new_object(item_class)).ok_or("no menu item")?;
                    set_submenu(holder.id(), menu.id());
                    add_item(bar.id(), holder.id());
                    // AppKit lists the windows in the Window menu, and puts
                    // its search of the menus in the Help menu.
                    match group.title {
                        "Window" => set_windows_menu(shared_application(app), menu.id()),
                        "Help" => set_help_menu(shared_application(app), menu.id()),
                        _ => {}
                    }
                }
                set_main_menu(shared_application(app), bar.id());
                Ok::<_, String>(())
            }
        })?;
        SHARED.with_borrow_mut(|shared| {
            shared.bar = menus.iter().map(|menu| menu.items).collect();
            shared.shown.clear();
        });
        show_bar();
        Ok(())
    }

    /// Has the view serve what the application is asked from outside its
    /// windows: the Dock's menu, of `dock`; folders opened with it, dropped
    /// on its Dock icon or sent by Finder's service, each told as
    /// `Event::Open`; and to quit, told as `Event::Quit`. With `forward`,
    /// the application comes forward for the first two, as Terminal.app
    /// does: never for a test. Once its window closed, the one in front
    /// serves instead.
    pub fn serve(self, dock: &'static [MenuItem], forward: bool) -> Result<(), String> {
        let delegate = delegate()?;
        let app = objc::class(c"NSApplication").ok_or("no NSApplication")?;
        SERVED.set(Served { first: state_of(self.0).wake.clone(), forward, dock }).map_err(|_| "the application is served already")?;
        // SAFETY: the shared application, and the delegate, which lives as
        // long as the process: the application does not retain it.
        unsafe {
            let app = shared_application(app);
            set_app_delegate(app, delegate);
            set_services_provider(app, delegate);
        }
        Ok(())
    }

    /// Calls the view's window `title`: what Mission Control, the Window
    /// menu and VoiceOver call it, its title bar hiding it.
    pub fn set_window_title(self, title: &str) {
        let Ok(title) = cf::string(title) else { return };
        // SAFETY: a live view's live window, which copies the title.
        unsafe { set_title(view_window(self.0), title.as_id()) }
    }

    /// The tip of what the pointer is on. Moonship draws its own tips, in
    /// its look: the view keeps the words and wakes the window when they
    /// have been held long enough to be shown.
    pub fn tool_tip(self, text: Option<&str>) {
        if let Some(after) = state_of(self.0).tip.hold(text) {
            self.own_waker().wake_after(after);
        }
    }

    /// Other words for the tip of what the pointer is on still: one that
    /// shows goes on with them.
    pub fn tip_says(self, text: &str) {
        if state_of(self.0).tip.say(text) {
            self.own_waker().wake();
        }
    }

    /// The tip of what the pointer is on in this window, held long enough
    /// to be shown, unless a press put it away.
    pub fn held_tip(&self) -> Option<String> {
        state_of(self.0).tip.held()
    }

    /// Puts the tip away until the pointer is on something else, as a
    /// press does: whether one showed.
    pub fn put_tip_away(self) -> bool {
        state_of(self.0).tip.put_away()
    }

    /// What the view's window is called.
    pub fn window_title(self) -> String {
        // SAFETY: a live view's live window, and its title, read at once.
        unsafe { string_of(window_title_of(view_window(self.0))) }
    }

    /// Calls the menu bar's item for command `command` `title`, in
    /// whichever menu it is, while this window is in front.
    pub fn retitle(self, command: isize, title: &str) -> Result<(), String> {
        self.say(command, |said| said.title = Some(title.to_owned()))
    }

    /// Hides the menu bar's item for command `command`, with the line
    /// before it where nothing else stands under that, or shows them again,
    /// while this window is in front.
    pub fn hide_item(self, command: isize, hidden: bool) -> Result<(), String> {
        self.say(command, |said| said.hidden = hidden)
    }

    /// Checks the menu bar's item for command `command`, or unchecks it,
    /// while this window is in front.
    pub fn check(self, command: isize, on: bool) -> Result<(), String> {
        self.say(command, |said| said.on = on)
    }

    fn say(self, command: isize, what: impl FnOnce(&mut Said)) -> Result<(), String> {
        menu_and_item(command).ok_or("no such menu item")?;
        what(state_of(self.0).said.borrow_mut().entry(command).or_default());
        show_bar();
        Ok(())
    }

    /// Whether the menu bar's item for command `command` is checked: for
    /// tests.
    pub fn checked(self, command: isize) -> bool {
        // SAFETY: an item of the live menu bar, read at once.
        menu_item(command).is_some_and(|item| unsafe { item_state(item) } == 1)
    }

    /// What the menu bar's item for command `command` is called: for tests.
    pub fn menu_title(self, command: isize) -> Option<String> {
        // SAFETY: an item of the live menu bar, and its title, read at once.
        menu_item(command).map(|item| unsafe { string_of(item_title(item)) })
    }

    /// Shows a menu of `items` where the mouse is, as for a right click,
    /// once the event being handled is: AppKit's actions go to whatever
    /// responds to them, the application's commands to this view.
    pub fn pop_up_menu(self, items: Vec<MenuItem>) {
        *state_of(self.0).menu.borrow_mut() = Some((items, None));
    }

    /// The same with the menu's top left at a pixel, as under a button.
    pub fn pop_up_menu_at(self, items: Vec<MenuItem>, x: f64, y: f64) {
        *state_of(self.0).menu.borrow_mut() = Some((items, Some((x, y))));
    }

    /// Asks for a folder of this computer in the system's own panel, which
    /// `says` what it is for. [`Event::Folder`] tells the answer.
    pub fn choose_folder(self, says: &str, choose: &str) -> Result<(), String> {
        let class = objc::class(c"NSOpenPanel").ok_or("no NSOpenPanel")?;
        let asking = state_of(self.0).wake.clone();
        // SAFETY: the main thread's panel, which AppKit keeps while it
        // shows on the live window of a live view. The block runs on the
        // main thread and reads the panel it is given back by `open`.
        objc::autoreleasepool(|| unsafe {
            let panel = open_panel(class);
            if panel.is_null() {
                return Err("no panel".into());
            }
            set_can_choose_files(panel, false);
            set_can_choose_directories(panel, true);
            set_can_create_directories(panel, true);
            set_panel_message(panel, cf::string(says)?.as_id());
            set_panel_prompt(panel, cf::string(choose)?.as_id());
            let open = panel as usize;
            let done = HeapBlock::once1(move |answer: isize| {
                let url = panel_url(open as Id);
                let path = (answer == 1 && !url.is_null()).then(|| cf::text(url_path(url)));
                asking.tell(Event::Folder(path.filter(|path| !path.is_empty())));
            });
            begin_sheet(panel, view_window(self.0), done.as_ptr());
            Ok(())
        })
    }

    /// Asks for files of this computer in the system's own panel, any
    /// number of them, and for `folders` beside them. [`Event::Files`] tells
    /// the answer.
    pub fn choose_files(self, says: &str, choose: &str, folders: bool) -> Result<(), String> {
        let class = objc::class(c"NSOpenPanel").ok_or("no NSOpenPanel")?;
        let asking = state_of(self.0).wake.clone();
        // SAFETY: as for `choose_folder`: the panel on the live window, its
        // block run once on the main thread with the panel it is given.
        objc::autoreleasepool(|| unsafe {
            let panel = open_panel(class);
            if panel.is_null() {
                return Err("no panel".into());
            }
            set_can_choose_files(panel, true);
            set_can_choose_directories(panel, folders);
            set_allows_multiple_selection(panel, true);
            set_panel_message(panel, cf::string(says)?.as_id());
            set_panel_prompt(panel, cf::string(choose)?.as_id());
            let open = panel as usize;
            let done = HeapBlock::once1(move |answer: isize| {
                let mut paths = Vec::new();
                let urls = if answer == 1 { panel_urls(open as Id) } else { std::ptr::null_mut() };
                if !urls.is_null() {
                    for i in 0..array_count(urls) {
                        let url = array_object_at(urls, i);
                        if is_file_url(url) && !url_path(url).is_null() {
                            paths.push(string_of(url_path(url)));
                        }
                    }
                }
                asking.tell(Event::Files(paths));
            });
            begin_sheet(panel, view_window(self.0), done.as_ptr());
            Ok(())
        })
    }

    /// Asks where to keep a file called `name` in the system's own panel,
    /// which asks by itself before another is written over. [`Event::Place`]
    /// tells the answer.
    pub fn choose_place(self, name: &str) -> Result<(), String> {
        let class = objc::class(c"NSSavePanel").ok_or("no NSSavePanel")?;
        let asking = state_of(self.0).wake.clone();
        // SAFETY: as for `choose_folder`: the panel on the live window, its
        // block run once on the main thread with the panel it is given.
        objc::autoreleasepool(|| unsafe {
            let panel = save_panel(class);
            if panel.is_null() {
                return Err("no panel".into());
            }
            set_can_create_directories(panel, true);
            set_name_field(panel, cf::string(name)?.as_id());
            let open = panel as usize;
            let done = HeapBlock::once1(move |answer: isize| {
                let url = panel_url(open as Id);
                let path = (answer == 1 && !url.is_null()).then(|| cf::text(url_path(url)));
                asking.tell(Event::Place(path.filter(|path| !path.is_empty())));
            });
            begin_sheet(panel, view_window(self.0), done.as_ptr());
            Ok(())
        })
    }

    /// Describes the application's live menu bar as AppKit holds it, after
    /// updating each menu: for tests.
    pub fn menus(self) -> Result<String, String> {
        let app_class = objc::class(c"NSApplication").ok_or("no NSApplication")?;
        objc::autoreleasepool(|| {
            // SAFETY: the shared application and its menus live on the main
            // thread; strings and arrays returned are read within the pool.
            unsafe {
                let app = shared_application(app_class);
                let bar = main_menu(app);
                if bar.is_null() {
                    return Ok(String::new());
                }
                let (windows, services, help) = (windows_menu(app), services_menu(app), help_menu(app));
                let roles = |menu: Id| {
                    let mut out = String::new();
                    if !windows.is_null() && menu == windows {
                        out.push_str("\twindows");
                    }
                    if !services.is_null() && menu == services {
                        out.push_str("\tservices");
                    }
                    if !help.is_null() && menu == help {
                        out.push_str("\thelp");
                    }
                    out
                };
                let mut text = String::new();
                let top = menu_items(bar);
                for i in 0..array_count(top) {
                    let holder = array_object_at(top, i);
                    let menu = item_submenu(holder);
                    if menu.is_null() {
                        continue;
                    }
                    menu_update(menu);
                    let title = cf::text(menu_title(menu));
                    text.push_str(&format!("menu {title}{}\n", roles(menu)));
                    let items = menu_items(menu);
                    for j in 0..array_count(items) {
                        let item = array_object_at(items, j);
                        if is_separator_item(item) {
                            text.push_str("separator\n");
                            continue;
                        }
                        let sub = item_submenu(item);
                        let title = cf::text(item_title(item));
                        if !sub.is_null() {
                            text.push_str(&format!("submenu {title}{}\n", roles(sub)));
                            continue;
                        }
                        let action = objc::sel_name(item_action(item));
                        let key = format_key(&cf::text(item_key_equivalent(item)));
                        let mask = item_modifier_mask(item);
                        let number = tag(item);
                        let hidden = if is_hidden(item) { "hidden" } else { "visible" };
                        let when = if allows_key_equivalent_when_hidden(item) { "when-hidden" } else { "not-when-hidden" };
                        text.push_str(&format!("item {title}\t{action}\t{key}\t{mask:x}\t{number}\t{hidden}\t{when}\n"));
                    }
                }
                Ok(text)
            }
        })
    }

    /// Says what Option does to the keys pressed with it from now on.
    pub fn set_option(self, option: OptionKey) {
        state_of(self.0).option.set(option);
    }

    /// Keys held with Command that the window reads as keys pressed, held
    /// and let go, rather than as a menu's: each by its code and the
    /// modifiers held (Shift, Control, Option, Command). A menu item may
    /// still show the key; a click on it gives its command.
    pub fn hold_keys(self, keys: &[(u16, usize)]) {
        *state_of(self.0).held_keys.borrow_mut() = keys.to_vec();
    }

    /// What Option does to the keys pressed with it: for tests.
    pub fn option(self) -> OptionKey {
        state_of(self.0).option.get()
    }

    /// Has the view take every key pressed before the menus do, or no
    /// longer: so that a key a command has can be recorded for another.
    pub fn take_every_key(self, all: bool) {
        state_of(self.0).every_key.set(all);
    }

    /// Makes the view take this input source for the one selected, as
    /// Option is Alt or not by it: for tests, which cannot change the
    /// user's.
    pub fn pretend_layout(self, layout: &str) {
        *state_of(self.0).layout.borrow_mut() = Some(layout.to_string());
    }

    /// Has the window in the Dock, or out of it again, as far as the view is
    /// told: for tests, which show none.
    pub fn pretend_minimized(self, on: bool) {
        state_of(self.0).minimized.set(on);
        deliver(self.0, Event::Visible(!on));
    }
}

impl View {
    /// Hands the view text an input method is composing, its cursor after
    /// `selected` chars, as AppKit would: for tests.
    pub fn compose(self, text: &str, selected: usize) -> Result<(), String> {
        let string = cf::string(text)?;
        let location = text.chars().take(selected).map(char::len_utf16).sum();
        // SAFETY: a live view, which implements the method, and a live
        // string.
        unsafe { set_marked_text_message(self.0, string.as_id(), NSRange { location, length: 0 }, NSRange { location: NOT_FOUND, length: 0 }) };
        Ok(())
    }

    /// Hands the view text an input method commits, as AppKit would: for
    /// tests.
    pub fn commit(self, text: &str) -> Result<(), String> {
        let string = cf::string(text)?;
        // SAFETY: as above.
        unsafe { insert_text_message(self.0, string.as_id(), NSRange { location: NOT_FOUND, length: 0 }) };
        Ok(())
    }

    /// Gives the view a pasteboard of its own for Copy and Paste, named
    /// `name`, so that tests never touch the user's: made the first time
    /// it is used. Most tests never use one, and the pasteboard server, which
    /// keeps each one made until it is released, once crashed as one was.
    pub fn use_private_pasteboard(self, name: &str) -> Result<(), String> {
        *state_of(self.0).pasteboard_name.borrow_mut() = Some(name.to_owned());
        Ok(())
    }

    /// Gives back the view's own pasteboard, if it made one.
    pub fn release_private_pasteboard(self) {
        let state = state_of(self.0);
        state.pasteboard_name.borrow_mut().take();
        state.pasteboard_stand_in.borrow_mut().take();
        if let Some(pasteboard) = state.pasteboard.borrow_mut().take() {
            // SAFETY: a live pasteboard.
            unsafe { release_globally(pasteboard.id()) }
        }
    }

    /// The pasteboard Copy and Paste use: the view's own if it has a name
    /// for one, made now if it is not yet; else the user's.
    fn pasteboard(self) -> Result<Id, String> {
        let state = state_of(self.0);
        let Some(name) = state.pasteboard_name.borrow().clone() else {
            let class = objc::class(c"NSPasteboard").ok_or("no NSPasteboard")?;
            // SAFETY: the shared pasteboard lives as long as the process.
            return Ok(unsafe { general_pasteboard(class) });
        };
        if state.pasteboard.borrow().is_none() {
            let class = objc::class(c"NSPasteboard").ok_or("no NSPasteboard")?;
            let name = cf::string(&name)?;
            // SAFETY: a pasteboard made for the name, retained.
            let made = objc::autoreleasepool(|| unsafe { Retained::retain(pasteboard_with_name(class, name.as_id())) }).ok_or("no pasteboard")?;
            *state.pasteboard.borrow_mut() = Some(made);
        }
        state.pasteboard.borrow().as_ref().map(Retained::id).ok_or_else(|| "no pasteboard".into())
    }

    /// The text on the pasteboard Paste uses. Only a Mac tells it at once:
    /// `ask_pasteboard` is the way to it on every system.
    fn pasteboard_text(self) -> Option<String> {
        let kind = cf::string(PLAIN_TEXT).ok()?;
        let Ok(pasteboard) = self.pasteboard() else {
            return state_of(self.0).pasteboard_stand_in.borrow().as_ref().map(|(text, _)| text.clone());
        };
        text_of(pasteboard, &kind)
    }

    /// What the view's own pasteboard holds: for tests.
    pub fn private_pasteboard_text(self) -> Option<String> {
        state_of(self.0).pasteboard_name.borrow().is_some().then(|| self.pasteboard_text())?
    }

    /// The HTML beside that: for tests.
    pub fn private_pasteboard_html(self) -> Option<String> {
        state_of(self.0).pasteboard_name.borrow().is_some().then(|| self.pasteboard_html())?
    }

    /// The HTML beside the text of the pasteboard Paste uses.
    pub fn pasteboard_html(self) -> Option<String> {
        let kind = cf::string(HTML).ok()?;
        match self.pasteboard() {
            Ok(pasteboard) => text_of(pasteboard, &kind),
            Err(_) => state_of(self.0).pasteboard_stand_in.borrow().as_ref().and_then(|(_, html)| html.clone()),
        }
    }

    /// Asks what text the pasteboard holds, for all else than Paste:
    /// `Event::Pasteboard` tells it by the number given here, after the
    /// event at hand. On Linux the program that copied it answers when it
    /// likes, and `first` has what is typed meanwhile come after it.
    pub fn ask_pasteboard(self, _first: bool) -> usize {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let asked = NEXT.fetch_add(1, Ordering::Relaxed);
        deliver(self.0, Event::Pasteboard { asked, text: self.pasteboard_text() });
        asked
    }

    /// Chooses Paste, as the menu bar does.
    pub fn read_paste(self) {
        // SAFETY: a live view, which implements the method.
        unsafe { paste_message(self.0, std::ptr::null_mut()) }
    }

    /// The files on the pasteboard Paste uses, as copied in the Finder, by
    /// their paths: its text is only their names.
    pub fn pasteboard_files(self) -> Vec<String> {
        let Ok(pasteboard) = self.pasteboard() else { return Vec::new() };
        // SAFETY: a live pasteboard, read within the pool.
        let items = objc::autoreleasepool(|| unsafe { dropped_items(pasteboard) });
        items.into_iter().filter_map(|item| if let Dropped::File(path) = item { Some(path) } else { None }).collect()
    }

    /// Puts text on the pasteboard Copy uses, as plain text.
    pub fn set_pasteboard_text(self, text: &str) -> Result<(), String> {
        self.put_on_pasteboard(text, None)
    }

    /// The same with HTML beside it, for a program that shows how words look:
    /// any other is given the text.
    pub fn set_pasteboard_words(self, text: &str, html: &str) -> Result<(), String> {
        self.put_on_pasteboard(text, Some(html))
    }

    fn put_on_pasteboard(self, text: &str, html: Option<&str>) -> Result<(), String> {
        let mut kinds = vec![(cf::string(PLAIN_TEXT)?, cf::string(text)?)];
        if let Some(html) = html {
            kinds.push((cf::string(HTML)?, cf::string(html)?));
        }
        let pasteboard = match self.pasteboard() {
            Ok(pasteboard) => pasteboard,
            // Never in place of the user's: only a test has one of its own.
            Err(_) if state_of(self.0).pasteboard_name.borrow().is_some() => {
                *state_of(self.0).pasteboard_stand_in.borrow_mut() = Some((text.to_owned(), html.map(str::to_owned)));
                return Ok(());
            }
            Err(reason) => return Err(reason),
        };
        objc::autoreleasepool(|| {
            // SAFETY: a live pasteboard and strings.
            unsafe {
                clear_contents(pasteboard);
                let put = kinds.iter().all(|(kind, string)| set_string_for_type(pasteboard, string.as_id(), kind.as_id()));
                if put { Ok(()) } else { Err("the pasteboard refused the text".into()) }
            }
        })
    }

    /// Puts a picture on the pasteboard Copy uses, in the bytes of a PNG.
    pub fn set_pasteboard_picture(self, png: &[u8]) -> Result<(), String> {
        let (kind, data) = (cf::string("public.png")?, cf::data(png)?);
        let pasteboard = self.pasteboard()?;
        objc::autoreleasepool(|| {
            // SAFETY: a live pasteboard and data.
            unsafe {
                clear_contents(pasteboard);
                if set_data_for_type(pasteboard, data.as_id(), kind.as_id()) { Ok(()) } else { Err("the pasteboard refused the picture".into()) }
            }
        })
    }

    /// The bytes of one kind the pasteboard Paste uses holds.
    fn pasteboard_data(self, kind: &str) -> Option<Vec<u8>> {
        let pasteboard = self.pasteboard().ok()?;
        let kind = cf::string(kind).ok()?;
        let os = crate::frameworks::os().ok()?;
        objc::autoreleasepool(|| {
            // SAFETY: a live pasteboard; the data it returns is
            // autoreleased, copied within the pool.
            unsafe {
                let data = data_for_type(pasteboard, kind.as_id());
                if data.is_null() {
                    return None;
                }
                let (bytes, length) = ((os.cf.CFDataGetBytePtr)(data.cast()), (os.cf.CFDataGetLength)(data.cast()));
                (!bytes.is_null() && length > 0).then(|| std::slice::from_raw_parts(bytes, length as usize).to_vec())
            }
        })
    }

    /// The pictures attached to the words on the pasteboard Paste uses, `most`
    /// of them at most, in the words' order: each written to a file of its own
    /// in a private folder, by its path.
    pub fn pasteboard_attached(self, most: usize) -> Vec<String> {
        let Some(rtfd) = self.pasteboard_data("com.apple.flat-rtfd") else { return Vec::new() };
        let written = |(kind, bytes): (String, Vec<u8>)| {
            let path = picture_path()?;
            if matches!(kind.as_str(), "tiff" | "tif" | "heic") {
                crate::png::convert(&bytes, &path).ok()?;
                return Some(path.display().to_string());
            }
            let path = path.with_extension(kind);
            std::fs::write(&path, bytes).ok()?;
            Some(path.display().to_string())
        };
        crate::pasted::pictures(&rtfd).into_iter().take(most).filter_map(written).collect()
    }

    /// The one picture that lies on the pasteboard beside its words.
    pub fn pasteboard_picture(self) -> Option<String> {
        self.pasted_picture()
    }

    /// The picture on the pasteboard Paste uses, written to a PNG file of
    /// its own in a private folder: a PNG as it is, a TIFF, as a screenshot
    /// to the clipboard may be, made a PNG. Its path; none without one.
    fn pasted_picture(self) -> Option<String> {
        let read = |kind: &str| self.pasteboard_data(kind);
        let path = picture_path()?;
        match (read("public.png"), read("public.tiff")) {
            (Some(png), _) => std::fs::write(&path, png).ok()?,
            (None, Some(tiff)) => crate::png::convert(&tiff, &path).ok()?,
            (None, None) => return None,
        }
        Some(path.display().to_string())
    }

    /// Puts a PNG picture on the view's own pasteboard, and nothing else,
    /// and chooses Paste, as the menu would: for tests.
    pub fn paste_picture(self, png: &[u8]) -> Result<(), String> {
        if state_of(self.0).pasteboard_name.borrow().is_none() {
            return Err("no pasteboard of its own".into());
        }
        self.set_pasteboard_picture(png)?;
        // SAFETY: a live view, which implements the method.
        unsafe { paste_message(self.0, std::ptr::null_mut()) };
        Ok(())
    }

    /// Puts a file on the view's own pasteboard, as Copy in the Finder
    /// does, with its name as text, and chooses Paste: for tests.
    pub fn paste_file(self, path: &str) -> Result<(), String> {
        if state_of(self.0).pasteboard_name.borrow().is_none() {
            return Err("no pasteboard of its own".into());
        }
        let pasteboard = self.pasteboard()?;
        let name = path.rsplit('/').next().unwrap_or(path);
        let written = format!("file://{}", path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect::<String>());
        let (url_kind, url, text_kind, name) = (cf::string(FILE_URL)?, cf::string(&written)?, cf::string(PLAIN_TEXT)?, cf::string(name)?);
        objc::autoreleasepool(|| {
            // SAFETY: a live pasteboard and strings.
            unsafe {
                clear_contents(pasteboard);
                let put = set_string_for_type(pasteboard, url.as_id(), url_kind.as_id()) && set_string_for_type(pasteboard, name.as_id(), text_kind.as_id());
                if put { Ok(()) } else { Err("the pasteboard refused the file".to_owned()) }
            }
        })?;
        // SAFETY: a live view, which implements the method.
        unsafe { paste_message(self.0, std::ptr::null_mut()) };
        Ok(())
    }

    /// Puts text on the view's own pasteboard and chooses Paste, as the
    /// menu would: for tests. Refused without a pasteboard of its own.
    pub fn paste(self, text: &str) -> Result<(), String> {
        if state_of(self.0).pasteboard_name.borrow().is_none() {
            return Err("no pasteboard of its own".into());
        }
        self.set_pasteboard_text(text)?;
        // SAFETY: a live view, which implements the method.
        unsafe { paste_message(self.0, std::ptr::null_mut()) };
        Ok(())
    }

    /// Drops files or text on the view at a pixel of it, as a drag would:
    /// for tests.
    pub fn pretend_drop(self, items: Vec<Dropped>, x: f64, y: f64) {
        deliver(self.0, Event::Drop { items, x, y });
    }

    /// Chooses Copy, as the menu would: for tests.
    pub fn copy(self) {
        // SAFETY: a live view, which implements the method.
        unsafe { copy_message(self.0, std::ptr::null_mut()) }
    }

    /// Tells the view its window became the key window, or stopped being
    /// it, as AppKit would: for tests.
    pub fn focus(self, focused: bool) {
        // SAFETY: a live view, which implements the methods.
        unsafe {
            if focused {
                did_become_key_message(self.0, std::ptr::null_mut());
            } else {
                did_resign_key_message(self.0, std::ptr::null_mut());
            }
        }
    }

    /// Brings the application and the view's window forward, restoring it if
    /// minimized. Never called in tests.
    pub fn bring_forward(self) {
        let Some(app) = objc::class(c"NSApplication") else { return };
        state_of(self.0).goes.set(false);
        // SAFETY: the shared application, and the live view's live window.
        unsafe {
            let window = view_window(self.0);
            if is_miniaturized(window) {
                deminiaturize(window, std::ptr::null_mut());
            }
            activate_app(shared_application(app));
            make_key_and_order_front(window, std::ptr::null_mut());
        }
    }

    /// Shows the view's window in front of the App's others, and makes it the
    /// key window. The App itself comes forward for `bring_forward` alone.
    /// Never called in tests.
    pub fn show(self) {
        state_of(self.0).goes.set(false);
        place_lights(self.0);
        // SAFETY: a live view's live window.
        unsafe { make_key_and_order_front(view_window(self.0), std::ptr::null_mut()) }
    }

    /// Shows the view's window behind that of `front`, which keeps the keys
    /// if it has them: as one comes back that nobody asked for just now.
    /// Never called in tests.
    pub fn show_behind(self, front: View) {
        // NSWindowBelow.
        const BELOW: isize = -1;
        place_lights(self.0);
        // SAFETY: two live views' live windows.
        unsafe {
            let (window, front) = (view_window(self.0), view_window(front.0));
            if is_visible(front) {
                order_window(window, BELOW, window_number(front));
            } else {
                order_back(window, std::ptr::null_mut());
            }
        }
    }

    /// The number the system knows the view's window by.
    pub fn number(self) -> isize {
        // SAFETY: a live view's live window.
        unsafe { window_number(view_window(self.0)) }
    }

    /// Takes the view's window off the screen and closes nothing: it hears
    /// that none of it shows any more, and is there again as it was once it
    /// is brought forward. One in full screen leaves that first: its Space
    /// would stay behind empty.
    pub fn put_away(self) {
        // SAFETY: a live view's live window.
        unsafe {
            let window = view_window(self.0);
            // NSWindowStyleMaskFullScreen.
            let full = style_mask(window) & (1 << 14) != 0;
            state_of(self.0).goes.set(full);
            if full {
                toggle_full_screen(window, std::ptr::null_mut());
            } else {
                order_out(window, std::ptr::null_mut());
            }
        }
    }

    /// Has the view hear at once what it is woken for: another window is to
    /// know what it does about that before it goes on. In the middle of an
    /// event of its own it hears it after that.
    pub fn hear(self) {
        deliver(self.0, Event::Wake);
    }

    /// Tells the view its window came on screen or left it, as AppKit would:
    /// for tests.
    pub fn visible(self, shown: bool) {
        deliver(self.0, Event::Visible(shown));
    }

    /// Tells the view its window entered native full screen, as AppKit
    /// would: for tests, without putting the window on screen.
    pub fn enter_full_screen(self) {
        // SAFETY: a live view, which implements the NSWindowDelegate methods.
        unsafe {
            will_enter_full_screen_message(self.0, std::ptr::null_mut());
            did_enter_full_screen_message(self.0, std::ptr::null_mut());
        }
    }

    /// Tells the view its window left native full screen, as AppKit would:
    /// for tests.
    pub fn exit_full_screen(self) {
        // SAFETY: a live view, which implements the NSWindowDelegate methods.
        unsafe {
            will_exit_full_screen_message(self.0, std::ptr::null_mut());
            did_exit_full_screen_message(self.0, std::ptr::null_mut());
        }
    }

    /// Tells the view its window started entering native full screen and
    /// failed, as AppKit would: for tests.
    pub fn fail_full_screen(self) {
        // SAFETY: a live view, which implements the NSWindowDelegate methods.
        unsafe {
            will_enter_full_screen_message(self.0, std::ptr::null_mut());
            did_fail_to_enter_full_screen_message(self.0, view_window(self.0));
        }
    }

    /// Tells the view the pointer left it, as AppKit would: for tests.
    pub fn leave(self) {
        // SAFETY: a live view, which implements the method and reads no
        // event.
        unsafe { mouse_exited_message(self.0, std::ptr::null_mut()) }
    }

    /// Hands the view a mouse event as the window server would: for tests.
    /// `x` and `y` are pixels from the view's top left; `button` is 0 for
    /// the left button, 1 the right, 2 the middle.
    pub fn mouse(self, kind: MouseKind, button: usize, x: f64, y: f64, modifiers: usize, clicks: usize) -> Result<(), String> {
        let os = os()?;
        let global = self.global_point(x, y)?;
        // CGEventType: a press, release or drag of the left button, of the
        // right one, or of another; or a move.
        let (code, message): (u32, unsafe fn(Id, Id)) = match (kind, button) {
            (MouseKind::Down, 0) => (1, mouse_down_message),
            (MouseKind::Up, 0) => (2, mouse_up_message),
            (MouseKind::Dragged, 0) => (6, mouse_dragged_message),
            (MouseKind::Down, 1) => (3, right_mouse_down_message),
            (MouseKind::Up, 1) => (4, right_mouse_up_message),
            (MouseKind::Dragged, 1) => (7, right_mouse_dragged_message),
            (MouseKind::Down, _) => (25, other_mouse_down_message),
            (MouseKind::Up, _) => (26, other_mouse_up_message),
            (MouseKind::Dragged, _) => (27, other_mouse_dragged_message),
            (MouseKind::Moved, _) => (5, mouse_moved_message),
        };
        // SAFETY: a mouse event this side owns; its NSEvent is autoreleased
        // and used within the pool, sent to a live view.
        unsafe {
            let event = Cf::take((os.cg.CGEventCreateMouseEvent)(std::ptr::null(), code, global, button as u32)).ok_or("no event")?;
            (os.cg.CGEventSetFlags)(event.as_ptr(), modifiers as u64);
            // kCGMouseEventClickState.
            (os.cg.CGEventSetIntegerValueField)(event.as_ptr(), 1, clicks as i64);
            objc::autoreleasepool(|| {
                let event = event_with_cg_event(objc::class(c"NSEvent").ok_or("no NSEvent")?, event.as_ptr());
                if event.is_null() {
                    return Err("no event".to_string());
                }
                message(crate::web::under(self.0, event).unwrap_or(self.0), event);
                Ok(())
            })
        }
    }

    /// Hands the view a scroll as the window server would: for tests. `dy`
    /// is lines up (negative down), or points when `precise`.
    pub fn scroll(self, dx: i32, dy: i32, precise: bool, x: f64, y: f64) -> Result<(), String> {
        let os = os()?;
        let global = self.global_point(x, y)?;
        // SAFETY: as above.
        unsafe {
            // kCGScrollEventUnitPixel or kCGScrollEventUnitLine.
            let event = Cf::take((os.cg.CGEventCreateScrollWheelEvent2)(std::ptr::null(), u32::from(!precise), 2, dy, dx, 0)).ok_or("no event")?;
            (os.cg.CGEventSetLocation)(event.as_ptr(), global);
            objc::autoreleasepool(|| {
                let event = event_with_cg_event(objc::class(c"NSEvent").ok_or("no NSEvent")?, event.as_ptr());
                if event.is_null() {
                    return Err("no event".to_string());
                }
                scroll_wheel_message(crate::web::under(self.0, event).unwrap_or(self.0), event);
                Ok(())
            })
        }
    }

    /// Hands the view two fingers on the trackpad: for tests. The window
    /// server makes such an event out of a real one alone.
    pub fn pinch(self, by: Option<f64>, x: f64, y: f64) {
        deliver(self.0, Event::Pinch(Pinch { by, x, y }));
    }

    /// The global display point at which an event without a window has
    /// the location in the window that pixel (`x`, `y`) of the view has:
    /// AppKit gives such an event's location in the window from the top of
    /// the main display.
    fn global_point(self, x: f64, y: f64) -> Result<CGPoint, String> {
        let os = os()?;
        let scale = state_of(self.0).size.get().2;
        // SAFETY: a live view.
        let point = unsafe { convert_point_to_view(self.0, CGPoint { x: x / scale, y: y / scale }, std::ptr::null_mut()) };
        // SAFETY: plain functions of the display.
        let main = unsafe { (os.cg.CGDisplayBounds)((os.cg.CGMainDisplayID)()) };
        Ok(CGPoint { x: point.x, y: main.size.height - point.y })
    }
}

/// A drawable of the window's layer: a texture to draw a frame into, then
/// to present.
#[derive(Debug)]
pub struct Drawable(Retained);

impl Drawable {
    pub fn id(&self) -> Id {
        self.0.id()
    }

    /// Its texture, as long as the drawable lives.
    pub fn texture(&self) -> Id {
        // SAFETY: a live drawable.
        unsafe { drawable_texture(self.0.id()) }
    }

    /// Copies the pixels `frame` draws into this drawable, to be read once
    /// the frame is done: with the drawable's width and height. The window
    /// must have been made `readable`, and the frame not yet committed.
    pub fn copy(&self, frame: &Frame) -> Result<(Buffer, usize, usize), String> {
        let texture = self.texture();
        // SAFETY: the live drawable's texture, which a readable window's
        // layer lets the GPU read, copied whole.
        unsafe {
            let (width, height) = crate::metal::texture_size(texture);
            frame.copy(texture, width, height).map(|buffer| (buffer, width, height))
        }
    }

    /// Shows the drawable once `frame` is drawn into it.
    pub fn present(&self, frame: &Frame) {
        // SAFETY: a live drawable.
        unsafe { frame.present(self.0.id()) }
    }
}

/// Wakes the main thread from any thread: the view gets an [`Event::Wake`],
/// and so do those its window handed its wakes to since this was made
/// ([`View::hand_wakes`]). Wakes not yet delivered are one. Once the window
/// closed it hears none, as that of one made for no window.
#[derive(Debug, Clone, Default)]
pub struct Waker {
    wake: Arc<Wake>,
    /// To how many the window had handed them by then.
    since: usize,
}

/// How what comes later finds the window it is for.
#[derive(Debug, Default)]
struct Wake {
    /// The view, which only the main thread touches: null for none.
    view: usize,
    asked: Oldest,
    later: due::Later,
    /// What is woken with its window since that handed its wakes on, in the
    /// order it did. Only the main thread asks for it.
    handed: Mutex<Vec<Waker>>,
}

/// Which of a window's wakers asked for the wake on its way: the first made
/// of them, by its `since`. `NOBODY` while none is.
#[derive(Debug)]
struct Oldest(AtomicUsize);
const NOBODY: usize = usize::MAX;

impl Default for Oldest {
    fn default() -> Oldest {
        Oldest(AtomicUsize::new(NOBODY))
    }
}

impl Wake {
    fn handed(&self) -> MutexGuard<'_, Vec<Waker>> {
        self.handed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The view while it has the window this is for: none once that closed,
    /// also where another opened on the same view since.
    fn view(&self) -> Option<Id> {
        let view = self.view as Id;
        (!view.is_null() && std::ptr::eq(&*state_of(view).wake, self)).then_some(view)
    }

    /// Tells that window, or nobody. On the main thread.
    fn tell(&self, event: Event) {
        if let Some(view) = self.view() {
            deliver(view, event);
        }
    }
}

impl Waker {
    pub fn wake(&self) {
        if self.wake.view != 0 && self.wake.asked.0.fetch_min(self.since, Ordering::AcqRel) == NOBODY {
            // SAFETY: the main queue lives forever; the context is one the
            // function takes back.
            unsafe { crate::dispatch::main_async(self.sent(), woken) }
        }
    }

    /// Wakes the view `delay` from now, woken in between or not.
    pub fn wake_after(&self, delay: Duration) {
        if self.wake.view == 0 {
            return;
        }
        let Some((delay, at)) = self.wake.later.asks(self.since, delay, Instant::now()) else { return };
        let sent = Box::into_raw(Box::new((self.clone(), at))).cast();
        // SAFETY: the main queue lives forever; the context is one the
        // function takes back.
        unsafe { crate::dispatch::main_after(delay, sent, woken_later) }
    }

    /// For the main queue to hand back to `woken`.
    fn sent(&self) -> *mut c_void {
        Box::into_raw(Box::new(self.clone())).cast()
    }

    /// The window hears it while it is open, and so does each other one it
    /// is for: once, however many windows it went through. On the main
    /// thread.
    fn arrive(&self) {
        self.wake.tell(Event::Wake);
        // Should one close before it comes there, it goes on as any other.
        self.goes_on_in().into_iter().for_each(|to| to.waker().wake());
    }

    /// The other open windows it is for: those this one handed its wakes to
    /// since, and those they handed them on to later than they got them. So
    /// one that was handed back goes in no circle.
    fn goes_on_in(&self) -> Vec<View> {
        let (mut all, mut at) = (vec![self.clone()], 0);
        while let Some(Waker { wake, since }) = all.get(at).cloned() {
            for to in wake.handed().iter().skip(since) {
                if !all.iter().any(|known| Arc::ptr_eq(&known.wake, &to.wake) && known.since <= to.since) {
                    all.push(to.clone());
                }
            }
            at += 1;
        }
        all.iter().filter(|to| !Arc::ptr_eq(&to.wake, &self.wake)).filter_map(|to| to.wake.view().map(View)).collect()
    }
}

extern "C" fn woken_later(context: *mut c_void) {
    // SAFETY: the one `wake_after` gave, which comes back once.
    let (waker, at) = *unsafe { Box::from_raw(context.cast::<(Waker, Instant)>()) };
    waker.wake.later.came(waker.since, at);
    waker.arrive();
}

extern "C" fn woken(context: *mut c_void) {
    // SAFETY: the one `wake` gave, which comes back once.
    let mut waker = unsafe { Box::from_raw(context.cast::<Waker>()) };
    waker.since = waker.wake.asked.0.swap(NOBODY, Ordering::AcqRel);
    waker.arrive();
}

/// A menu to show, and where: none for where the pointer is.
type Asked = (Vec<MenuItem>, Option<(f64, f64)>);

/// The state of the view's window: another for each that opens on the view,
/// so that none begins with what is left of the one before. What runs for a
/// window holds its state, and no other opens on the view until it is done.
struct State {
    /// False once the window closed: its handler hears nothing any longer.
    open: Cell<bool>,
    handler: RefCell<Box<dyn Handler>>,
    /// Events not yet handled: one comes while another is being handled
    /// when the handler makes AppKit call the view again. Each has with it
    /// whether it is the command of a key that is held down and repeats.
    queue: RefCell<VecDeque<(Event, bool)>>,
    /// That of the one being handled.
    repeats: Cell<bool>,
    layer: Retained,
    link: RefCell<Option<Retained>>,
    /// A frame was asked for since the last.
    wanted: Cell<bool>,
    /// A frame is on its way through the main queue, for a window not on
    /// the screen.
    dispatched: Cell<bool>,
    /// Text input methods made of the key press being handled, if one is.
    typed: RefCell<Option<String>>,
    /// The text being composed.
    marked: RefCell<String>,
    /// Composition began, changed or ended during the key press.
    composed: Cell<bool>,
    /// The text cursor, in points from the view's top left.
    cursor: Cell<CGRect>,
    size: Cell<(usize, usize, f64)>,
    /// A test's window draws as on a Retina screen, whatever screen there
    /// is. Without a desktop login there is none.
    fixed_scale: Option<f64>,
    wake: Arc<Wake>,
    /// A pasteboard of the view's own, for tests: Copy and Paste use the
    /// user's otherwise. Its name, and the pasteboard once it is made.
    pasteboard_name: RefCell<Option<String>>,
    pasteboard: RefCell<Option<Retained>>,
    /// What that pasteboard holds where macOS has no server to make one:
    /// in a session without a desktop login, as over SSH.
    pasteboard_stand_in: RefCell<Option<(String, Option<String>)>>,
    option: Cell<OptionKey>,
    /// Every key is the view's, and none the menus': while a shortcut is
    /// being recorded.
    every_key: Cell<bool>,
    /// The input source tests pretend is selected.
    layout: RefCell<Option<String>>,
    /// A test has the window in the Dock.
    minimized: Cell<bool>,
    /// What the key a test hands the view types with no modifiers and with
    /// Shift alone, in place of what the user's layout makes of it; and
    /// whether it is held down and repeats.
    pretended: RefCell<Option<(String, String, bool)>>,
    /// A menu to show where the mouse is once the event being handled is.
    menu: RefCell<Option<Asked>>,
    /// What the menu bar says of its commands while the window is in front.
    said: RefCell<BTreeMap<isize, Said>>,
    tip: Tip,
    /// The window's buttons and what holds them, whose moves are told.
    lights: Cell<[Id; 4]>,
    /// Keys held with Command the window reads as keys, by code and the
    /// modifiers held: for talking while one is held.
    held_keys: RefCell<Vec<(u16, usize)>>,
    /// The window leaves full screen to be put away once it has.
    goes: Cell<bool>,
    reader: Rc<crate::reader::Reader>,
}

/// Hears nothing: the handler of a view whose window closed.
struct Nobody;

impl Handler for Nobody {
    fn event(&mut self, _: View, _: Event) {}
}

impl State {
    /// The state of a view between two windows.
    fn closed(view: Id, layer: Retained) -> State {
        State { open: Cell::new(false), ..State::new(view, layer, None, Box::new(Nobody)) }
    }

    /// The state of a window that opens: nothing asked for, held, typed or
    /// said yet.
    fn new(view: Id, layer: Retained, fixed_scale: Option<f64>, handler: Box<dyn Handler>) -> State {
        State {
            open: Cell::new(true),
            handler: RefCell::new(handler),
            queue: RefCell::new(VecDeque::new()),
            repeats: Cell::new(false),
            layer,
            link: RefCell::new(None),
            wanted: Cell::new(false),
            dispatched: Cell::new(false),
            typed: RefCell::new(None),
            marked: RefCell::new(String::new()),
            composed: Cell::new(false),
            cursor: Cell::new(CGRect::default()),
            size: Cell::new((0, 0, 1.0)),
            fixed_scale,
            wake: Arc::new(Wake { view: view as usize, ..Wake::default() }),
            pasteboard_name: RefCell::new(None),
            pasteboard: RefCell::new(None),
            pasteboard_stand_in: RefCell::new(None),
            option: Cell::new(OptionKey::default()),
            every_key: Cell::new(false),
            held_keys: RefCell::new(Vec::new()),
            goes: Cell::new(false),
            reader: Rc::default(),
            layout: RefCell::new(None),
            minimized: Cell::new(false),
            pretended: RefCell::new(None),
            menu: RefCell::new(None),
            said: RefCell::new(BTreeMap::new()),
            tip: Tip::default(),
            lights: Cell::new([std::ptr::null_mut(); 4]),
        }
    }
}

/// Where the view keeps its state: null until it has one, then an `Rc`'s
/// pointer, which counts for the view.
fn state_place(view: Id) -> *mut *mut c_void {
    // SAFETY: a view of the class, which has the variable.
    unsafe { objc::pointer_of(view, view_class().expect("the class exists"), c"state") }
}

fn state_of(view: Id) -> Rc<State> {
    // SAFETY: every view of the class has a state from before AppKit knows
    // of it, which it holds until `give` puts another in its place: the
    // pointer is an `Rc`'s that lives, and the one made here is counted.
    unsafe {
        let state = (*state_place(view)).cast_const().cast::<State>();
        Rc::increment_strong_count(state);
        Rc::from_raw(state)
    }
}

/// Gives the view another state, and its layer to draw in. What is the
/// view's own, whichever window it has, goes over from the one before; that
/// goes, and its handler with it, once nothing that runs holds it.
///
/// # Safety
/// `view` is a live view of the class.
unsafe fn give(view: Id, state: State) {
    let place = state_place(view);
    // SAFETY: the view's place for its state, and the reference to the one
    // before that the view held, if it had one; the view retains the layer.
    let before = unsafe {
        set_layer(view, state.layer.id());
        let before = (*place).cast_const().cast::<State>();
        (!before.is_null()).then(|| Rc::from_raw(before))
    };
    if let Some(before) = &before {
        state.link.replace(before.link.take());
        state.lights.set(before.lights.get());
    }
    // SAFETY: as above: the view holds the reference it is given.
    unsafe { *place = Rc::into_raw(Rc::new(state)).cast_mut().cast() };
}

/// Whether the key being handled is held down and repeats: the menus repeat
/// their keys too, and what they do for one does not say.
fn key_repeats(view: Id) -> bool {
    if let Some((.., repeats)) = *state_of(view).pretended.borrow() {
        return repeats;
    }
    let Some(app) = objc::class(c"NSApplication") else { return false };
    // SAFETY: the application's event being handled, if any.
    unsafe {
        let event = current_event(shared_application(app));
        !event.is_null() && event_type(event) == KEY_DOWN && is_a_repeat(event)
    }
}

/// Queues an event, and hands the handler every queued event unless it is
/// handling one already: then it gets this one when it is done. It gets
/// none once its window closed, as at one of them.
pub(crate) fn deliver(view: Id, event: Event) {
    let state = state_of(view);
    if !state.open.get() {
        return;
    }
    let repeats = matches!(event, Event::Command(_)) && key_repeats(view);
    state.queue.borrow_mut().push_back((event, repeats));
    let Ok(mut handler) = state.handler.try_borrow_mut() else { return };
    while state.open.get() {
        let Some((event, repeats)) = state.queue.borrow_mut().pop_front() else { break };
        state.repeats.set(repeats);
        handler.event(View(view), event);
        state.repeats.set(false);
    }
    // A menu is shown with the handler free: AppKit runs the application
    // while it shows, and what comes meanwhile, frames too, is handled.
    drop(handler);
    if !state.open.get() {
        return;
    }
    // AppKit makes one of them again after the window is shown, and tells
    // nobody.
    place_lights(view);
    let menu = state.menu.borrow_mut().take();
    if let Some((items, at)) = menu
        && let Err(reason) = show_menu(view, &items, at)
    {
        eprintln!("moonship: cannot show a menu: {reason}");
    }
}

/// What the application's delegate serves, and the window it tells.
struct Served {
    first: Arc<Wake>,
    forward: bool,
    dock: &'static [MenuItem],
}

impl Served {
    /// The view of that window, and once it closed of the one in front.
    fn view(&self) -> Option<Id> {
        self.first.view().or_else(front)
    }

    /// Brings the application and the window told forward, when it may.
    fn bring_forward(&self) {
        if let Some(view) = self.view().filter(|_| self.forward) {
            View(view).bring_forward();
        }
    }

    fn tell(&self, event: Event) {
        if let Some(view) = self.view() {
            deliver(view, event);
        }
    }
}

static SERVED: OnceLock<Served> = OnceLock::new();

/// The methods of its protocol the application's delegate implements, for
/// the tests to check against their declarations.
pub const DELEGATE_CALLBACKS: &[Signature] = &[
    Signature {
        owner: Owner::Protocol(c"NSApplicationDelegate"),
        selector: c"applicationShouldTerminate:",
        declared: || <extern "C" fn(Id, Sel, Id) -> usize as objc::Imp>::encoding(),
    },
    Signature {
        owner: Owner::Protocol(c"NSApplicationDelegate"),
        selector: c"applicationDockMenu:",
        declared: || <extern "C" fn(Id, Sel, Id) -> Id as objc::Imp>::encoding(),
    },
    Signature {
        owner: Owner::Protocol(c"NSApplicationDelegate"),
        selector: c"applicationShouldHandleReopen:hasVisibleWindows:",
        declared: || <extern "C" fn(Id, Sel, Id, bool) -> bool as objc::Imp>::encoding(),
    },
    Signature {
        owner: Owner::Protocol(c"NSApplicationDelegate"),
        selector: c"application:openURLs:",
        declared: || <extern "C" fn(Id, Sel, Id, Id) as objc::Imp>::encoding(),
    },
];

/// The application's delegate, whom the commands of its menu bar, the
/// windows that get the keys and what it is asked from outside are told:
/// made once, and kept as long as the process, as none of them retains it.
fn delegate() -> Result<Id, String> {
    static MADE: OnceLock<Result<usize, String>> = OnceLock::new();
    MADE.get_or_init(|| {
        let (class, center) = (delegate_class()?, objc::class(c"NSNotificationCenter").ok_or("no NSNotificationCenter")?);
        let got_keys = cf::string("NSWindowDidBecomeKeyNotification")?;
        // SAFETY: an object made here and never freed, which has the method
        // it is told of any window by; the center copies the name.
        unsafe {
            let delegate = new_object(class);
            if delegate.is_null() {
                return Err("no delegate".into());
            }
            add_observer(notification_center(center), delegate, objc::sel(c"windowGotKeys:"), got_keys.as_id(), std::ptr::null_mut());
            Ok(delegate as usize)
        }
    })
    .clone()
    .map(|delegate| delegate as Id)
}

fn delegate_class() -> Result<Id, String> {
    static CLASS: OnceLock<Result<usize, String>> = OnceLock::new();
    CLASS
        .get_or_init(|| {
            let mut decl = ClassDecl::new(c"MoonshipAppDelegate", c"NSObject").ok_or("cannot define MoonshipAppDelegate")?;
            let should_terminate: extern "C" fn(Id, Sel, Id) -> usize = should_terminate;
            let dock_menu: extern "C" fn(Id, Sel, Id) -> Id = dock_menu;
            let dock_command: extern "C" fn(Id, Sel, Id) = dock_command;
            let reopen: extern "C" fn(Id, Sel, Id, bool) -> bool = reopen;
            let open_urls: extern "C" fn(Id, Sel, Id, Id) = open_urls;
            let open_folder: extern "C" fn(Id, Sel, Id, Id, *mut Id) = open_folder;
            let bar_command: extern "C" fn(Id, Sel, Id) = bar_command;
            let window_got_keys: extern "C" fn(Id, Sel, Id) = window_got_keys;
            if !(decl.protocol(c"NSApplicationDelegate")
                && decl.method(c"applicationShouldTerminate:", should_terminate)
                && decl.method(c"applicationDockMenu:", dock_menu)
                && decl.method(c"dockCommand:", dock_command)
                && decl.method(c"applicationShouldHandleReopen:hasVisibleWindows:", reopen)
                && decl.method(c"application:openURLs:", open_urls)
                && decl.method(c"openFolder:userData:error:", open_folder)
                && decl.method(c"command:", bar_command)
                && decl.method(c"windowGotKeys:", window_got_keys))
            {
                return Err("cannot define MoonshipAppDelegate's methods".into());
            }
            Ok(decl.register() as usize)
        })
        .clone()
        .map(|class| class as Id)
}

/// A command of the menu bar: told to the window in front.
extern "C" fn bar_command(_: Id, _: Sel, sender: Id) {
    // SAFETY: a menu item, the only sender of the action.
    let command = unsafe { tag(sender) };
    if let Some(view) = front() {
        deliver(view, Event::Command(command));
    }
}

/// A command told to the window in front as one of the menu bar is, while
/// another app has the keys.
pub(crate) fn command_in_front(command: isize) {
    if let Some(view) = front() {
        deliver(view, Event::Command(command));
    }
}

/// Some window of the application's got the keys. A page of the browser is
/// a window of its own that hangs on the one it lies in, which comes in
/// front with it and is not told itself.
extern "C" fn window_got_keys(_: Id, _: Sel, notification: Id) {
    // SAFETY: a notification of a live window, and those it hangs on.
    unsafe {
        let mut window = notification_object(notification);
        while !window.is_null() && !come_to_front(content_view(window)) {
            window = parent_window(window);
        }
    }
}

/// A quit from outside the menu follows the usual save/discard path. If
/// there is a pending decision, cancel this request. The user's response
/// can start a new quit after the last affected document has been checked.
extern "C" fn should_terminate(_: Id, _: Sel, _: Id) -> usize {
    const CANCEL: usize = 0;
    const NOW: usize = 1;
    let Some(served) = SERVED.get().filter(|served| served.view().is_some()) else { return NOW };
    match QUIT.get() {
        Quit::Approved => NOW,
        Quit::Asking => CANCEL,
        Quit::Idle => {
            QUIT.set(Quit::Asking);
            served.tell(Event::Quit);
            if QUIT.replace(Quit::Idle) == Quit::Approved { NOW } else { CANCEL }
        }
    }
}

/// The Dock's menu: made once, and kept, as AppKit asks for it each time.
extern "C" fn dock_menu(this: Id, _: Sel, _: Id) -> Id {
    static MENU: OnceLock<usize> = OnceLock::new();
    let Some(served) = SERVED.get() else { return std::ptr::null_mut() };
    *MENU.get_or_init(|| {
        let (Some(menu_class), Some(item_class)) = (objc::class(c"NSMenu"), objc::class(c"NSMenuItem")) else { return 0 };
        objc::autoreleasepool(|| {
            // SAFETY: a menu made here and kept for the life of the process,
            // and items it owns, whose target, the delegate, lives as long.
            unsafe {
                let Ok(title) = cf::string("") else { return 0 };
                let menu = init_menu(cf::alloc(menu_class), title.as_id());
                for item in served.dock {
                    match *item {
                        MenuItem::Separator => add_item(menu, separator_item(item_class)),
                        MenuItem::Command(title, command, ..) => {
                            let (Ok(title), Ok(key)) = (cf::string(title), cf::string("")) else { continue };
                            let added = add_item_with_title(menu, title.as_id(), objc::sel(c"dockCommand:"), key.as_id());
                            set_tag(added, command);
                            set_target(added, this);
                        }
                        _ => {}
                    }
                }
                menu as usize
            }
        })
    }) as Id
}

/// A command of the Dock's menu: told to the window, the application
/// brought forward first.
extern "C" fn dock_command(_: Id, _: Sel, sender: Id) {
    let Some(served) = SERVED.get() else { return };
    served.bring_forward();
    // SAFETY: a menu item, the only sender of the action.
    let command = unsafe { tag(sender) };
    served.tell(Event::Command(command));
}

/// The application was opened while it runs, as by a press on its Dock
/// icon. AppKit does what it does by itself: it brings the windows forward,
/// or the last one put into the Dock out of it.
extern "C" fn reopen(_: Id, _: Sel, _: Id, _: bool) -> bool {
    if let Some(served) = SERVED.get() {
        served.tell(Event::Reopen);
    }
    true
}

/// Files and folders opened with the application, or dropped on its Dock
/// icon.
extern "C" fn open_urls(_: Id, _: Sel, _: Id, urls: Id) {
    let Some(served) = SERVED.get() else { return };
    let mut paths = Vec::new();
    // SAFETY: AppKit's array of URLs, and their paths, read at once.
    unsafe {
        for i in 0..array_count(urls) {
            let url = array_object_at(urls, i);
            if is_file_url(url) && !url_path(url).is_null() {
                paths.push(string_of(url_path(url)));
            } else if !is_file_url(url) {
                // One of the application's own links.
                paths.push(string_of(absolute_string(url)));
            }
        }
    }
    open_paths(served, paths);
}

/// Finder's service, given the files and folders chosen, by URL or as
/// text.
extern "C" fn open_folder(_: Id, _: Sel, pasteboard: Id, _: Id, _: *mut Id) {
    let Some(served) = SERVED.get() else { return };
    // SAFETY: the pasteboard AppKit hands the service, live for the call.
    let items = objc::autoreleasepool(|| unsafe { dropped_items(pasteboard) });
    let paths = items
        .into_iter()
        .filter_map(|item| match item {
            Dropped::File(path) => Some(path),
            Dropped::Text(text) => text.starts_with('/').then(|| text.trim_end().to_owned()),
        })
        .collect();
    open_paths(served, paths);
}

fn open_paths(served: &Served, paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    served.bring_forward();
    for path in paths {
        served.tell(Event::Open(path));
    }
}

/// Opens `paths` as Finder would with the application: through its
/// delegate. For tests.
pub fn open_with_app(paths: &[&str]) -> Result<(), String> {
    let (app, url_class) = (objc::class(c"NSApplication").ok_or("no NSApplication")?, objc::class(c"NSURL").ok_or("no NSURL")?);
    let paths: Vec<_> = paths.iter().map(|path| cf::string(path)).collect::<Result<_, _>>()?;
    objc::autoreleasepool(|| {
        // SAFETY: the shared application and its delegate; URLs and an
        // array autoreleased within the pool.
        unsafe {
            let app = shared_application(app);
            let delegate = app_delegate(app);
            if delegate.is_null() {
                return Err("no delegate".into());
            }
            let mut urls: Vec<Id> = paths.iter().map(|path| file_url_with_path(url_class, path.as_id())).collect();
            let array = array_with_objects(objc::class(c"NSArray").ok_or("no NSArray")?, urls.as_mut_ptr(), urls.len());
            ask_to_open_urls(delegate, app, array);
            Ok(())
        }
    })
}

/// Opens the application while it runs, as a press on its Dock icon does:
/// through its delegate. For tests.
pub fn reopen_app() -> Result<(), String> {
    let app = objc::class(c"NSApplication").ok_or("no NSApplication")?;
    // SAFETY: the shared application and its delegate.
    unsafe {
        let app = shared_application(app);
        let delegate = app_delegate(app);
        if delegate.is_null() || !ask_to_reopen(delegate, app, true) {
            return Err("the application has nobody to ask, or was told to do nothing".into());
        }
    }
    Ok(())
}

/// Sends Finder's service a pasteboard of its own named `name` holding
/// `value` as `kind`, as Finder would with the files chosen. For tests,
/// which never touch the user's pasteboards.
pub fn serve_through(name: &str, kind: &str, value: &str) -> Result<(), String> {
    let app = objc::class(c"NSApplication").ok_or("no NSApplication")?;
    let class = objc::class(c"NSPasteboard").ok_or("no NSPasteboard")?;
    let (name, kind, value) = (cf::string(name)?, cf::string(kind)?, cf::string(value)?);
    objc::autoreleasepool(|| {
        // SAFETY: the application's delegate; a pasteboard of its own, live
        // within the pool, written, handed over and released here.
        unsafe {
            let delegate = app_delegate(shared_application(app));
            if delegate.is_null() {
                return Err("no delegate".into());
            }
            let pasteboard = pasteboard_with_name(class, name.as_id());
            if pasteboard.is_null() {
                return Err("no pasteboard".into());
            }
            clear_contents(pasteboard);
            set_string_for_type(pasteboard, value.as_id(), kind.as_id());
            open_folder(delegate, objc::sel(c"openFolder:userData:error:"), pasteboard, std::ptr::null_mut(), std::ptr::null_mut());
            release_globally(pasteboard);
            Ok(())
        }
    })
}

/// The titles of the Dock's menu, as the delegate gives it. For tests.
pub fn dock_titles() -> Vec<String> {
    dock_items().into_iter().map(|(title, _)| title).collect()
}

/// Chooses the Dock menu's item called `title`, as a click on it would.
/// For tests.
pub fn choose_in_dock(title: &str) -> Result<(), String> {
    let index = dock_items().iter().position(|(shown, _)| shown == title).ok_or("no such item in the Dock's menu")?;
    let menu = dock_items_menu().ok_or("no Dock menu")?;
    // SAFETY: the Dock's menu, kept for the life of the process.
    unsafe { perform_action_for_item_at_index(menu, index as isize) };
    Ok(())
}

fn dock_items_menu() -> Option<Id> {
    let app = objc::class(c"NSApplication")?;
    // SAFETY: the shared application and its delegate, which answers.
    unsafe {
        let app = shared_application(app);
        let delegate = app_delegate(app);
        let menu = if delegate.is_null() { std::ptr::null_mut() } else { ask_for_dock_menu(delegate, app) };
        (!menu.is_null()).then_some(menu)
    }
}

fn dock_items() -> Vec<(String, isize)> {
    let Some(menu) = dock_items_menu() else { return Vec::new() };
    // SAFETY: the Dock's menu and its items, read at once.
    unsafe { (0..number_of_items(menu)).map(|i| item_at_index(menu, i)).map(|item| (string_of(item_title(item)), tag(item))).collect() }
}

/// The menu bar's item for command `command`, in whichever of its menus
/// it is: the first, which a hidden one for the same command follows.
fn menu_item(command: isize) -> Option<Id> {
    menu_and_item(command).map(|(_, item)| item)
}

/// The menu of the menu bar that holds the item for `command`, and it.
fn menu_and_item(command: isize) -> Option<(Id, Id)> {
    let app = objc::class(c"NSApplication")?;
    // SAFETY: the application's menu bar and its menus, live while it
    // runs; each index is below the count.
    unsafe {
        let bar = main_menu(shared_application(app));
        if bar.is_null() {
            return None;
        }
        (0..number_of_items(bar)).find_map(|i| {
            let menu = submenu(item_at_index(bar, i));
            let item = if menu.is_null() { std::ptr::null_mut() } else { item_with_tag(menu, command) };
            (!item.is_null()).then_some((menu, item))
        })
    }
}

/// Whether the flag `key` of the user's defaults for the App is on: off
/// if it was never set.
pub fn remembered(key: &str) -> bool {
    let (Some(defaults), Ok(key)) = (objc::class(c"NSUserDefaults"), cf::string(key)) else { return false };
    // SAFETY: the user's defaults, and a key this side owns.
    unsafe { bool_for_key(standard_user_defaults(defaults), key.as_id()) }
}

/// Holds the keyboard's input for this process alone, or lets it go: with
/// it held, macOS gives no other process the keys typed, as a password, nor
/// lets one watch them. It holds for the whole system until let go, so it
/// is held only while the App's window has the keys.
pub fn secure_keyboard(on: bool) -> Result<(), String> {
    let hi = &os()?.hi;
    // SAFETY: HIToolbox's functions, which take nothing; each call that
    // holds is balanced by one that lets go.
    let status = unsafe { if on { (hi.EnableSecureEventInput)() } else { (hi.DisableSecureEventInput)() } };
    if status == 0 { Ok(()) } else { Err(format!("secure keyboard entry: OSStatus {status}")) }
}

/// Sets the flag `key` of the user's defaults for the App: never for a
/// test, which must leave them alone.
pub fn remember(key: &str, on: bool) {
    let (Some(defaults), Ok(key)) = (objc::class(c"NSUserDefaults"), cf::string(key)) else { return };
    // SAFETY: as above; the defaults copy the key.
    unsafe { set_bool_for_key(standard_user_defaults(defaults), on, key.as_id()) }
}

/// The number `key` of the user's defaults for the App keeps, if it keeps
/// one other than 0.
pub fn remembered_number(key: &str) -> Option<f64> {
    let (Some(defaults), Ok(key)) = (objc::class(c"NSUserDefaults"), cf::string(key)) else { return None };
    // SAFETY: the user's defaults, and a key this side owns; a key not
    // kept, or kept as no number, reads as 0.
    let number = unsafe { double_for_key(standard_user_defaults(defaults), key.as_id()) };
    (number != 0.0 && number.is_finite()).then_some(number)
}

/// Sets the number `key` of the user's defaults for the App, or takes it
/// away: never for a test, which must leave them alone.
pub fn remember_number(key: &str, number: Option<f64>) {
    let (Some(defaults), Ok(key)) = (objc::class(c"NSUserDefaults"), cf::string(key)) else { return };
    // SAFETY: as above; the defaults copy the key.
    unsafe {
        let defaults = standard_user_defaults(defaults);
        match number {
            Some(number) => set_double_for_key(defaults, number, key.as_id()),
            None => remove_object_for_key(defaults, key.as_id()),
        }
    }
}

/// Shows a menu of `items`, its top left at a pixel `at` of the view or
/// where the mouse is for the event being handled: AppKit's actions go to
/// whatever responds to them, the application's commands to `view`. It
/// returns once the menu is put away.
fn show_menu(view: Id, items: &[MenuItem], at: Option<(f64, f64)>) -> Result<(), String> {
    let app = objc::class(c"NSApplication").ok_or("no NSApplication")?;
    let menu_class = objc::class(c"NSMenu").ok_or("no NSMenu")?;
    let item_class = objc::class(c"NSMenuItem").ok_or("no NSMenuItem")?;
    objc::autoreleasepool(|| {
        // SAFETY: the menu is made and owned here, and its items belong
        // to it; the event is the application's current one, live while
        // AppKit handles it; the view is live, held by its window.
        unsafe {
            let event = current_event(shared_application(app));
            if event.is_null() && at.is_none() {
                return Err("no event to show a menu for".into());
            }
            let menu = Retained::take(init_menu(cf::alloc(menu_class), cf::string("")?.as_id())).ok_or("no menu")?;
            for item in items {
                let (title, action, tag) = match *item {
                    MenuItem::Heading(ref title) => {
                        add_item(menu.id(), section_header(item_class, cf::string(title)?.as_id()));
                        continue;
                    }
                    MenuItem::Separator => {
                        add_item(menu.id(), separator_item(item_class));
                        continue;
                    }
                    MenuItem::Action(title, action, ..) => (title, action, None),
                    MenuItem::Command(title, command, ..) => (title, c"command:", Some(command)),
                    MenuItem::Choice(ref title, command) | MenuItem::Chosen(ref title, command) => {
                        (title.as_str(), c"command:", Some(command))
                    }
                    MenuItem::Hidden(..) | MenuItem::Services => continue,
                };
                // The dim line under the title, where it has one.
                let (title, detail) = title.split_once(MENU_DETAIL).map_or((title, None), |(title, detail)| (title, Some(detail)));
                let added = add_item_with_title(menu.id(), cf::string(title)?.as_id(), objc::sel(action), cf::string("")?.as_id());
                if let Some(detail) = detail {
                    set_subtitle(added, cf::string(detail)?.as_id());
                }
                if let Some(tag) = tag {
                    set_tag(added, tag);
                    set_target(added, view);
                }
                if matches!(item, MenuItem::Chosen(..)) {
                    set_item_state(added, 1);
                }
            }
            // On a view that takes text AppKit adds its own ways to write
            // it, as AutoFill: wanted where the menu pastes, not in others.
            if at.is_none() && items.iter().any(|item| matches!(item, MenuItem::Action(..))) {
                pop_up_context_menu(menu_class, menu.id(), event, view);
                return Ok(());
            }
            set_menu_appearance(menu.id(), view_appearance(view));
            let window = view_window(view);
            let on_screen = |rect: CGRect| convert_rect_to_screen(window, rect).origin;
            let place = match at {
                Some((x, y)) => {
                    let scale = state_of(view).fixed_scale.unwrap_or(backing_scale_factor(window));
                    let point = CGRect { origin: CGPoint { x: x / scale, y: y / scale }, size: CGSize::default() };
                    on_screen(convert_rect_to_view(view, point, std::ptr::null_mut()))
                }
                None if event_window(event) == window => on_screen(CGRect { origin: location_in_window(event), size: CGSize::default() }),
                None => mouse_location(objc::class(c"NSEvent").ok_or("no NSEvent")?),
            };
            pop_up_at(menu.id(), std::ptr::null_mut(), place, std::ptr::null_mut());
            Ok(())
        }
    })
}

/// Gives the layer the view's size, and the handler too if it changed: of
/// an open window.
fn fit(view: Id) {
    let state = state_of(view);
    if !state.open.get() {
        return;
    }
    // SAFETY: a live view in a live window, and its live layer.
    let (bounds, screen) = unsafe { (bounds(view), backing_scale_factor(view_window(view))) };
    let scale = state.fixed_scale.unwrap_or(screen);
    let size = ((bounds.size.width * scale).round() as usize, (bounds.size.height * scale).round() as usize, scale);
    if size == state.size.get() {
        return;
    }
    state.size.set(size);
    // SAFETY: as above.
    unsafe {
        set_contents_scale(state.layer.id(), scale);
        set_drawable_size(state.layer.id(), CGSize { width: size.0.max(1) as f64, height: size.1.max(1) as f64 });
    }
    layout(view);
}

pub(crate) extern "C" fn browser_event(view: Id, id: u32, action: u32) {
    deliver(view, Event::Browser { id, action });
}

fn layout(view: Id) {
    let state = state_of(view);
    let (width, height, scale) = state.size.get();
    deliver(view, Event::Resized { width, height, scale });
}

/// The text of an `NSString` or an `NSAttributedString`.
///
/// # Safety
/// `string` must be nil or a live object of one of those classes.
unsafe fn string_of(string: Id) -> String {
    let attributed = objc::class(c"NSAttributedString");
    // SAFETY: the caller promises a live string, or nil.
    unsafe {
        match attributed {
            Some(class) if !string.is_null() && is_kind_of_class(string, class) => cf::text(attributed_string_text(string)),
            _ => cf::text(string),
        }
    }
}

/// A key event's fields.
///
/// # Safety
/// `event` must be a live key or flags-changed event.
unsafe fn key_of(event: Id, kind: KeyKind) -> Key {
    // SAFETY: the caller promises a live event; only key events answer the
    // character methods, so a modifier key's event is not asked them.
    unsafe {
        let (code, modifiers) = (key_code(event), modifier_flags(event));
        let mut key = Key { kind: Some(kind), code, modifiers, ..Key::default() };
        if kind != KeyKind::Modifiers {
            key.characters = cf::text(characters(event));
            key.base = cf::text(characters_by_applying_modifiers(event, 0));
            key.shifted = cf::text(characters_by_applying_modifiers(event, modifiers::SHIFT));
            key.repeat = event_type(event) == KEY_DOWN && is_a_repeat(event);
        }
        key
    }
}

/// Counts UTF-16 code units, as Cocoa does.
fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The char at which `units` UTF-16 code units of `text` end.
fn chars_in(text: &str, units: usize) -> usize {
    let mut seen = 0;
    text.chars().take_while(|c| {
        seen += c.len_utf16();
        seen <= units
    }).count()
}

macro_rules! callbacks {
    ($(
        fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? = $kind:ident $owner:literal $selector:literal;
    )*) => {
        /// The methods the view implements, for the tests to check against
        /// the declarations of the methods they implement.
        pub const CALLBACKS: &[Signature] = &[$(
            Signature {
                owner: Owner::$kind($owner),
                selector: $selector,
                declared: || <extern "C" fn(Id, Sel $(, $ty)*) $(-> $ret)? as objc::Imp>::encoding(),
            },
        )*];

        fn add_callbacks(decl: &mut ClassDecl) -> bool {
            true $(&& decl.method($selector, $name as extern "C" fn(Id, Sel $(, $ty)*) $(-> $ret)?))*
        }
    };
}

callbacks! {
    fn accepts_first_responder() -> bool = Instance c"NSResponder" c"acceptsFirstResponder";
    fn accepts_first_mouse(event: Id) -> bool = Instance c"NSView" c"acceptsFirstMouse:";
    fn is_flipped() -> bool = Instance c"NSView" c"isFlipped";
    fn mouse_down_can_move_window() -> bool = Instance c"NSView" c"mouseDownCanMoveWindow";
    fn key_down(event: Id) = Instance c"NSResponder" c"keyDown:";
    fn key_equivalent(event: Id) -> bool = Instance c"NSView" c"performKeyEquivalent:";
    fn key_up(event: Id) = Instance c"NSResponder" c"keyUp:";
    fn flags_changed(event: Id) = Instance c"NSResponder" c"flagsChanged:";
    fn insert_text(string: Id, replacement: NSRange) = Protocol c"NSTextInputClient" c"insertText:replacementRange:";
    fn do_command(selector: Sel) = Protocol c"NSTextInputClient" c"doCommandBySelector:";
    fn set_marked_text(string: Id, selected: NSRange, replacement: NSRange) = Protocol c"NSTextInputClient" c"setMarkedText:selectedRange:replacementRange:";
    fn unmark_text() = Protocol c"NSTextInputClient" c"unmarkText";
    fn selected_range() -> NSRange = Protocol c"NSTextInputClient" c"selectedRange";
    fn marked_range() -> NSRange = Protocol c"NSTextInputClient" c"markedRange";
    fn has_marked_text() -> bool = Protocol c"NSTextInputClient" c"hasMarkedText";
    fn attributed_substring(range: NSRange, actual: *mut NSRange) -> Id = Protocol c"NSTextInputClient" c"attributedSubstringForProposedRange:actualRange:";
    fn valid_attributes() -> Id = Protocol c"NSTextInputClient" c"validAttributesForMarkedText";
    fn first_rect(range: NSRange, actual: *mut NSRange) -> CGRect = Protocol c"NSTextInputClient" c"firstRectForCharacterRange:actualRange:";
    fn character_index(point: CGPoint) -> usize = Protocol c"NSTextInputClient" c"characterIndexForPoint:";
    fn window_did_resize(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidResize:";
    fn window_did_change_backing(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidChangeBackingProperties:";
    fn window_should_close(window: Id) -> bool = Protocol c"NSWindowDelegate" c"windowShouldClose:";
    fn window_did_become_key(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidBecomeKey:";
    fn window_did_resign_key(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidResignKey:";
    fn window_did_change_occlusion_state(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidChangeOcclusionState:";
    fn window_did_miniaturize(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidMiniaturize:";
    fn window_did_deminiaturize(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidDeminiaturize:";
    fn window_will_enter_full_screen(notification: Id) = Protocol c"NSWindowDelegate" c"windowWillEnterFullScreen:";
    fn window_did_enter_full_screen(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidEnterFullScreen:";
    fn window_will_exit_full_screen(notification: Id) = Protocol c"NSWindowDelegate" c"windowWillExitFullScreen:";
    fn window_did_exit_full_screen(notification: Id) = Protocol c"NSWindowDelegate" c"windowDidExitFullScreen:";
    fn window_did_fail_to_enter_full_screen(window: Id) = Protocol c"NSWindowDelegate" c"windowDidFailToEnterFullScreen:";
    fn mouse_down(event: Id) = Instance c"NSResponder" c"mouseDown:";
    fn mouse_up(event: Id) = Instance c"NSResponder" c"mouseUp:";
    fn mouse_dragged(event: Id) = Instance c"NSResponder" c"mouseDragged:";
    fn right_mouse_down(event: Id) = Instance c"NSResponder" c"rightMouseDown:";
    fn right_mouse_up(event: Id) = Instance c"NSResponder" c"rightMouseUp:";
    fn right_mouse_dragged(event: Id) = Instance c"NSResponder" c"rightMouseDragged:";
    fn other_mouse_down(event: Id) = Instance c"NSResponder" c"otherMouseDown:";
    fn other_mouse_up(event: Id) = Instance c"NSResponder" c"otherMouseUp:";
    fn other_mouse_dragged(event: Id) = Instance c"NSResponder" c"otherMouseDragged:";
    fn mouse_moved(event: Id) = Instance c"NSResponder" c"mouseMoved:";
    fn mouse_exited(event: Id) = Instance c"NSResponder" c"mouseExited:";
    fn scroll_wheel(event: Id) = Instance c"NSResponder" c"scrollWheel:";
    fn magnify(event: Id) = Instance c"NSResponder" c"magnifyWithEvent:";
    fn smart_magnify(event: Id) = Instance c"NSResponder" c"smartMagnifyWithEvent:";
    fn paste(sender: Id) = Instance c"NSTextView" c"paste:";
    fn dragging_entered(sender: Id) -> usize = Protocol c"NSDraggingDestination" c"draggingEntered:";
    fn dragging_exited(sender: Id) = Protocol c"NSDraggingDestination" c"draggingExited:";
    fn perform_drag_operation(sender: Id) -> bool = Protocol c"NSDraggingDestination" c"performDragOperation:";
    fn copy(sender: Id) = Instance c"NSTextView" c"copy:";
    fn view_did_change_effective_appearance() = Instance c"NSView" c"viewDidChangeEffectiveAppearance";
    fn read_children() -> Id = Instance c"NSView" c"accessibilityChildren";
    fn read_is_element() -> bool = Instance c"NSView" c"isAccessibilityElement";
    fn read_role() -> Id = Instance c"NSView" c"accessibilityRole";
    fn read_focused() -> Id = Instance c"NSView" c"accessibilityFocusedUIElement";
    fn read_hit(point: CGPoint) -> Id = Instance c"NSView" c"accessibilityHitTest:";
}

use crate::reader::{children as read_children, focused as read_focused, hit as read_hit, is_element as read_is_element, view_role as read_role};

/// What the view told the system of what it draws.
pub(crate) fn reader_of(view: Id) -> Rc<crate::reader::Reader> {
    state_of(view).reader.clone()
}

/// The view's class, defined the first time it is asked for.
fn view_class() -> Result<Id, String> {
    static CLASS: OnceLock<Result<usize, String>> = OnceLock::new();
    CLASS
        .get_or_init(|| {
            os()?;
            let mut decl = ClassDecl::new(c"MoonshipView", c"NSView").ok_or("cannot define MoonshipView")?;
            // The display link's target method, and Settings…'s action,
            // which no class declares.
            let step: extern "C" fn(Id, Sel, Id) = step;
            let command: extern "C" fn(Id, Sel, Id) = command;
            let moved: extern "C" fn(Id, Sel, Id) = lights_moved;
            if !(decl.pointer(c"state")
                && decl.protocol(c"NSTextInputClient")
                && decl.protocol(c"NSWindowDelegate")
                && add_callbacks(&mut decl)
                && decl.method(c"step:", step)
                && decl.method(c"command:", command)
                && decl.method(c"lightsMoved:", moved))
            {
                return Err("cannot define MoonshipView's methods".into());
            }
            Ok(decl.register() as usize)
        })
        .clone()
        .map(|class| class as Id)
}

extern "C" fn accepts_first_responder(_: Id, _: Sel) -> bool {
    true
}

// A Chromium pane is a child window. Clicking back into the parent must
// deliver the very same press to the Terminal, Sidebar or drag handle.
extern "C" fn accepts_first_mouse(this: Id, _: Sel, event: Id) -> bool {
    if !crate::browser::available() {
        return false;
    }
    let time = if event.is_null() { 0.0 } else { unsafe { event_timestamp(event) } };
    View(this).browser(&format!("first-mouse {time}")).is_ok_and(|answer| answer == "yes")
}

/// Rows count down from the top, as a terminal's do.
extern "C" fn is_flipped(_: Id, _: Sel) -> bool {
    true
}

/// A press never moves the window by itself, even under the title bar:
/// the handler moves it where it has nothing there, by `move_window`.
extern "C" fn mouse_down_can_move_window(_: Id, _: Sel) -> bool {
    false
}

/// A key event, as the view's handler is told of it.
fn read_key(this: Id, event: Id, kind: KeyKind) -> Key {
    // SAFETY: AppKit hands the view live key events.
    let mut key = unsafe { key_of(event, kind) };
    if let Some((base, shifted, _)) = state_of(this).pretended.borrow().clone()
        && kind != KeyKind::Modifiers
    {
        (key.base, key.shifted) = (base, shifted);
    }
    key
}

/// Whether AppKit's `StandardKeyBinding.dict` binds a Command key to an
/// action selector (`doCommandBySelector:`), keeping it from `keyDown:` on
/// an `NSTextInputClient` when neither `performKeyEquivalent:` nor a menu
/// took it: Command with the arrows (with or without Shift), Delete, `.`,
/// or Space (alone, with Control, or with Option).
fn standard_command_binding(key: &Key) -> bool {
    let (shift, control, option, command) = (modifiers::SHIFT, modifiers::CONTROL, modifiers::OPTION, modifiers::COMMAND);
    let held = key.modifiers & (shift | control | option | command);
    if held & command == 0 {
        return false;
    }
    match key.code {
        LEFT_KEY | RIGHT_KEY | UP_KEY | DOWN_KEY => held & !shift == command,
        DELETE_KEY => held == command,
        SPACE_KEY => held == command || held == command | control || held == command | option,
        _ => held == command && key.base == ".",
    }
}

/// AppKit asks the view about a key pressed with Command or Control before
/// the menus. It may keep Control with Return and Control with `/` from
/// `keyDown:` altogether, and it routes `StandardKeyBinding.dict` Command
/// keys (`⌘←`, `⌘→`, `⌘⌫`) to `doCommandBySelector:` instead of `keyDown:`
/// on an `NSTextInputClient` (as Ghostty documents in
/// `SurfaceView_AppKit.swift`). The view takes those Control keys (with `/`
/// wherever the layout has it), the four Command line-editing keys (`⌘←`,
/// `⌘→`, `⌘⌫`, `⌘⌦`) and the keys for text alone here as keys typed, leaving
/// menu shortcuts and every other key to the menus and `keyDown:`.
extern "C" fn key_equivalent(this: Id, sel: Sel, event: Id) -> bool {
    // SAFETY: AppKit hands the view live events.
    if unsafe { event_type(event) } != KEY_DOWN {
        return false;
    }
    let key = read_key(this, event, KeyKind::Down);
    let (shift, control, option, command) = (modifiers::SHIFT, modifiers::CONTROL, modifiers::OPTION, modifiers::COMMAND);
    let held = key.modifiers & (shift | control | option | command);
    let every = state_of(this).every_key.get() || state_of(this).held_keys.borrow().contains(&(key.code, held));
    let taken = held & control != 0
        && held & command == 0
        && (key.code == RETURN_KEY || held == control && key.base == "/" || held == control | shift && key.shifted == "/" && key.base != "/")
        || held == command && matches!(key.code, LEFT_KEY | RIGHT_KEY | DELETE_KEY | FORWARD_DELETE_KEY)
        || for_text(&key);
    // A page in the view that has the keys gets these, as any other the menus
    // have no use for.
    let taken = every || taken && crate::web::with_keys(View(this)).is_none();
    if taken {
        key_down(this, sel, event);
    }
    taken
}

extern "C" fn key_down(this: Id, _: Sel, event: Id) {
    let state = state_of(this);
    let mut key = read_key(this, event, KeyKind::Down);
    let was_composing = !state.marked.borrow().is_empty();
    // Option as Alt keeps the key from input methods, which would type its
    // Option character or begin composing with it, as Option and E does.
    if key.modifiers & modifiers::OPTION != 0 && !was_composing && option_is_alt(this, &state, key.modifiers) {
        deliver(this, Event::Key(key));
        return;
    }
    *state.typed.borrow_mut() = Some(String::new());
    state.composed.set(false);
    // SAFETY: a live view; an autoreleased array of the live event. Input
    // methods answer through the text input methods below.
    unsafe {
        if let Some(array) = objc::class(c"NSArray") {
            interpret_key_events(this, array_with_object(array, event));
        }
    }
    key.text = state.typed.borrow_mut().take().unwrap_or_default();
    key.composing = was_composing || state.composed.get() || !state.marked.borrow().is_empty();
    deliver(this, Event::Key(key));
}

fn option_is_alt(view: Id, state: &State, held: usize) -> bool {
    match state.option.get() {
        OptionKey::Types => false,
        OptionKey::Alt => true,
        OptionKey::LeftAlt => held & modifiers::LEFT_OPTION != 0,
        OptionKey::RightAlt => held & modifiers::RIGHT_OPTION != 0,
        OptionKey::AltOnUsLayouts => {
            if let Some(layout) = state.layout.borrow().as_deref() {
                return US_LAYOUTS.contains(&layout);
            }
            objc::autoreleasepool(|| {
                // SAFETY: a live view; its input context and the input
                // source's name, autoreleased, are read within the pool.
                unsafe {
                    let context = input_context(view);
                    let layout = if context.is_null() { std::ptr::null_mut() } else { selected_keyboard_input_source(context) };
                    !layout.is_null() && US_LAYOUTS.contains(&cf::text(layout).as_str())
                }
            })
        }
    }
}

extern "C" fn key_up(this: Id, _: Sel, event: Id) {
    deliver(this, Event::Key(read_key(this, event, KeyKind::Up)));
}

extern "C" fn flags_changed(this: Id, _: Sel, event: Id) {
    deliver(this, Event::Key(read_key(this, event, KeyKind::Modifiers)));
}

extern "C" fn insert_text(this: Id, _: Sel, string: Id, _: NSRange) {
    let state = state_of(this);
    // SAFETY: input methods insert strings.
    let text = unsafe { string_of(string) };
    if !state.marked.borrow().is_empty() {
        state.marked.borrow_mut().clear();
        state.composed.set(true);
        deliver(this, Event::Marked { text: String::new(), selected: 0 });
    }
    let mut typed = state.typed.borrow_mut();
    match typed.as_mut() {
        Some(typed) => typed.push_str(&text),
        None => {
            drop(typed);
            deliver(this, Event::Text(text));
        }
    }
}

/// Keys are encoded by the handler, which knows what the program asked
/// for; answering here also keeps AppKit from beeping.
extern "C" fn do_command(_: Id, _: Sel, _: Sel) {}

extern "C" fn set_marked_text(this: Id, _: Sel, string: Id, selected: NSRange, _: NSRange) {
    let state = state_of(this);
    // SAFETY: input methods mark strings.
    let text = unsafe { string_of(string) };
    let selected = chars_in(&text, selected.location);
    state.composed.set(true);
    state.marked.borrow_mut().clone_from(&text);
    deliver(this, Event::Marked { text, selected });
}

extern "C" fn unmark_text(this: Id, _: Sel) {
    let state = state_of(this);
    state.marked.borrow_mut().clear();
    state.composed.set(true);
    deliver(this, Event::Marked { text: String::new(), selected: 0 });
}

extern "C" fn selected_range(_: Id, _: Sel) -> NSRange {
    NSRange { location: NOT_FOUND, length: 0 }
}

extern "C" fn marked_range(this: Id, _: Sel) -> NSRange {
    match utf16_len(&state_of(this).marked.borrow()) {
        0 => NSRange { location: NOT_FOUND, length: 0 },
        length => NSRange { location: 0, length },
    }
}

extern "C" fn has_marked_text(this: Id, _: Sel) -> bool {
    !state_of(this).marked.borrow().is_empty()
}

extern "C" fn attributed_substring(_: Id, _: Sel, _: NSRange, _: *mut NSRange) -> Id {
    std::ptr::null_mut()
}

extern "C" fn valid_attributes(_: Id, _: Sel) -> Id {
    // SAFETY: an autoreleased empty array.
    objc::class(c"NSArray").map_or(std::ptr::null_mut(), |class| unsafe { empty_array(class) })
}

/// Where the text cursor is on the screen, for an input method's
/// candidates.
extern "C" fn first_rect(this: Id, _: Sel, _: NSRange, actual: *mut NSRange) -> CGRect {
    if !actual.is_null() {
        // SAFETY: the caller's range, to be told which range the rectangle
        // is for.
        unsafe { *actual = marked_range(this, objc::sel(c"markedRange")) };
    }
    let cursor = state_of(this).cursor.get();
    // SAFETY: a live view in a live window.
    unsafe {
        let window = view_window(this);
        convert_rect_to_screen(window, convert_rect_to_view(this, cursor, std::ptr::null_mut()))
    }
}

extern "C" fn character_index(_: Id, _: Sel, _: CGPoint) -> usize {
    NOT_FOUND
}

extern "C" fn window_did_resize(this: Id, _: Sel, _: Id) {
    place_lights(this);
    fit(this);
}

extern "C" fn window_did_change_backing(this: Id, _: Sel, _: Id) {
    fit(this);
}

extern "C" fn window_should_close(this: Id, _: Sel, _: Id) -> bool {
    // The window must remain visible while a decision is pending. The
    // handler closes it, or quits, itself when it is safe to do so.
    deliver(this, Event::Close);
    false
}

extern "C" fn command(this: Id, _: Sel, sender: Id) {
    // SAFETY: a menu item, the only sender of the action.
    let command = unsafe { tag(sender) };
    deliver(this, Event::Command(command));
}

extern "C" fn view_did_change_effective_appearance(this: Id, _: Sel) {
    deliver(this, Event::Appearance);
}

extern "C" fn window_did_become_key(this: Id, _: Sel, _: Id) {
    place_lights(this);
    come_to_front(this);
    deliver(this, Event::Focus(true));
}

extern "C" fn window_did_resign_key(this: Id, _: Sel, _: Id) {
    deliver(this, Event::Focus(false));
}

extern "C" fn window_did_change_occlusion_state(this: Id, _: Sel, _: Id) {
    deliver(this, Event::Visible(View(this).on_screen()));
}

// AppKit may say that none of it shows any more, or some again, while the
// window is on its way into the Dock or out of it: so it is told once more.
extern "C" fn window_did_miniaturize(this: Id, _: Sel, _: Id) {
    deliver(this, Event::Visible(View(this).on_screen()));
}

extern "C" fn window_did_deminiaturize(this: Id, _: Sel, _: Id) {
    deliver(this, Event::Visible(View(this).on_screen()));
}

extern "C" fn window_will_enter_full_screen(this: Id, _: Sel, _: Id) {
    deliver(this, Event::FullScreen(true));
}

extern "C" fn window_did_enter_full_screen(this: Id, _: Sel, _: Id) {
    deliver(this, Event::FullScreen(true));
    fit(this);
}

extern "C" fn window_will_exit_full_screen(this: Id, _: Sel, _: Id) {
    deliver(this, Event::FullScreen(false));
}

extern "C" fn window_did_exit_full_screen(this: Id, _: Sel, _: Id) {
    place_lights(this);
    deliver(this, Event::FullScreen(false));
    fit(this);
    if state_of(this).goes.replace(false) {
        // SAFETY: a live view's live window.
        unsafe { order_out(view_window(this), std::ptr::null_mut()) }
    }
}

extern "C" fn window_did_fail_to_enter_full_screen(this: Id, _: Sel, _: Id) {
    deliver(this, Event::FullScreen(false));
}

extern "C" fn mouse_down(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Down);
}

extern "C" fn mouse_up(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Up);
}

extern "C" fn mouse_dragged(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Dragged);
}

extern "C" fn right_mouse_down(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Down);
}

extern "C" fn right_mouse_up(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Up);
}

extern "C" fn right_mouse_dragged(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Dragged);
}

extern "C" fn other_mouse_down(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Down);
}

extern "C" fn other_mouse_up(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Up);
}

extern "C" fn other_mouse_dragged(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Dragged);
}

extern "C" fn mouse_moved(this: Id, _: Sel, event: Id) {
    mouse(this, event, MouseKind::Moved);
}

extern "C" fn mouse_exited(this: Id, _: Sel, _: Id) {
    deliver(this, Event::Left);
}

/// A mouse event's fields, as the view's pixels. What comes of a press that
/// went to a page in the view is the page's.
fn mouse(view: Id, event: Id, kind: MouseKind) {
    if crate::web::led(event, kind) {
        return;
    }
    let scale = state_of(view).size.get().2;
    // SAFETY: a live mouse event sent to a live view; only presses and
    // releases are asked their clicks.
    let mouse = unsafe {
        let point = convert_point_from_view(view, location_in_window(event), std::ptr::null_mut());
        let clicks = if matches!(kind, MouseKind::Down | MouseKind::Up) { click_count(event).max(0) as usize } else { 0 };
        Mouse { kind, button: button_number(event).max(0) as usize, x: point.x * scale, y: point.y * scale, modifiers: modifier_flags(event), clicks }
    };
    crate::web::handling(event, || deliver(view, Event::Mouse(mouse)));
}

/// AppKit's words for where a scroll is: of the fingers, and of what goes on
/// without them. Ended or given up (8, 16) is the end of the first.
fn glide(phase: usize, momentum: usize) -> Glide {
    match (phase, momentum) {
        (0, 0) => Glide::Wheel,
        (0, _) => Glide::Alone,
        (phase, _) if phase & 24 != 0 => Glide::Left,
        _ => Glide::Held,
    }
}

extern "C" fn scroll_wheel(this: Id, _: Sel, event: Id) {
    let scale = state_of(this).size.get().2;
    // SAFETY: a live scroll event sent to a live view.
    let scroll = unsafe {
        let point = convert_point_from_view(this, location_in_window(event), std::ptr::null_mut());
        Scroll {
            dx: scrolling_delta_x(event),
            dy: scrolling_delta_y(event),
            precise: has_precise_scrolling_deltas(event),
            glide: glide(scroll_phase(event), scroll_momentum(event)),
            x: point.x * scale,
            y: point.y * scale,
            modifiers: modifier_flags(event),
        }
    };
    deliver(this, Event::Scroll(scroll));
}

extern "C" fn magnify(this: Id, _: Sel, event: Id) {
    // SAFETY: a live magnification event sent to a live view.
    let by = 1. + unsafe { magnification(event) };
    pinched(this, event, Some(by));
}

extern "C" fn smart_magnify(this: Id, _: Sel, event: Id) {
    pinched(this, event, None);
}

fn pinched(this: Id, event: Id, by: Option<f64>) {
    let scale = state_of(this).size.get().2;
    // SAFETY: a live event of the trackpad sent to a live view.
    let point = unsafe { convert_point_from_view(this, location_in_window(event), std::ptr::null_mut()) };
    deliver(this, Event::Pinch(Pinch { by, x: point.x * scale, y: point.y * scale }));
}

/// Whether some HTML is a picture and not a word beside it, as a browser
/// copies one: the text that goes with that is only its address.
fn is_a_picture_alone(html: &str) -> bool {
    let (mut rest, mut pictures) = (html, false);
    while let Some(at) = rest.find('<') {
        let (words, tag) = rest.split_at(at);
        if !words.replace("&nbsp;", "").trim().is_empty() {
            return false;
        }
        let end = if tag.starts_with("<!--") { tag.find("-->").map(|end| end + 3) } else { tag.find('>').map(|end| end + 1) };
        let Some(end) = end else { return false };
        pictures |= tag.get(..4).is_some_and(|tag| tag.eq_ignore_ascii_case("<img"));
        rest = &tag[end..];
    }
    pictures && rest.replace("&nbsp;", "").trim().is_empty()
}

extern "C" fn paste(this: Id, _: Sel, _: Id) {
    let html = View(this).pasteboard().ok().and_then(|pasteboard| text_of(pasteboard, &cf::string(HTML).ok()?));
    if html.is_some_and(|html| is_a_picture_alone(&html))
        && let Some(path) = View(this).pasted_picture()
    {
        deliver(this, Event::Picture(path));
    } else if let Some(text) = View(this).pasteboard_text() {
        deliver(this, Event::Paste(text));
    } else if let files = View(this).pasteboard_files()
        && !files.is_empty()
    {
        deliver(this, Event::Paste(files.join("\n")));
    } else if let Some(path) = View(this).pasted_picture() {
        deliver(this, Event::Picture(path));
    }
}

extern "C" fn copy(this: Id, _: Sel, _: Id) {
    deliver(this, Event::Copy);
}

/// The pasteboard type of a file's URL, as AppKit names it.
const FILE_URL: &str = "public.file-url";

/// `NSDragOperationCopy`: what is dropped is copied, the pointer says.
const DRAG_COPY: usize = 1;

extern "C" fn dragging_entered(this: Id, _: Sel, sender: Id) -> usize {
    // SAFETY: a live dragging session, whose pasteboard is read within the
    // pool.
    let items = objc::autoreleasepool(|| unsafe { dropped_items(dragging_pasteboard(sender)) });
    crate::drag::hold(items.iter().filter(|item| matches!(item, Dropped::File(_))).count());
    View(this).request_frame();
    DRAG_COPY
}

extern "C" fn dragging_exited(this: Id, _: Sel, _: Id) {
    crate::drag::hold(0);
    View(this).request_frame();
}

/// Takes what is dropped: each item a file, by its path, or text.
extern "C" fn perform_drag_operation(this: Id, _: Sel, sender: Id) -> bool {
    crate::drag::hold(0);
    View(this).request_frame();
    let scale = state_of(this).size.get().2;
    // SAFETY: a live dragging session, whose pasteboard and location are
    // read within the pool; the view is live.
    let (items, point) = objc::autoreleasepool(|| unsafe {
        let point = convert_point_from_view(this, dragging_location(sender), std::ptr::null_mut());
        (dropped_items(dragging_pasteboard(sender)), point)
    });
    if items.is_empty() {
        return false;
    }
    deliver(this, Event::Drop { items, x: point.x * scale, y: point.y * scale });
    true
}

/// The words a pasteboard has of a kind.
fn text_of(pasteboard: Id, kind: &cf::Cf) -> Option<String> {
    objc::autoreleasepool(|| {
        // SAFETY: a live pasteboard; the string it returns is autoreleased,
        // read within the pool.
        unsafe {
            let text = string_for_type(pasteboard, kind.as_id());
            (!text.is_null()).then(|| cf::text(text))
        }
    })
}

/// What a pasteboard holds, as a drop gives it: each item a file, by its
/// path, or text, in order.
///
/// # Safety
/// `pasteboard` is a live pasteboard, or null; called within an
/// autorelease pool, which takes the objects it makes.
unsafe fn dropped_items(pasteboard: Id) -> Vec<Dropped> {
    let (Ok(file_url), Ok(text), Some(url_class)) = (cf::string(FILE_URL), cf::string(PLAIN_TEXT), objc::class(c"NSURL")) else { return Vec::new() };
    if pasteboard.is_null() {
        return Vec::new();
    }
    // SAFETY: a live pasteboard's items, and the strings and URLs they
    // give, each null or live.
    unsafe {
        let items = pasteboard_items(pasteboard);
        if items.is_null() {
            return Vec::new();
        }
        let mut dropped = Vec::new();
        for i in 0..array_count(items) {
            let item = array_object_at(items, i);
            let url = item_string_for_type(item, file_url.as_id());
            let url = if url.is_null() { url } else { url_with_string(url_class, url) };
            if !url.is_null() && is_file_url(url) && !url_path(url).is_null() {
                dropped.push(Dropped::File(string_of(url_path(url))));
            } else if let Some(string) = Some(item_string_for_type(item, text.as_id())).filter(|s| !s.is_null()) {
                dropped.push(Dropped::Text(string_of(string)));
            }
        }
        dropped
    }
}

/// Puts `value` as `kind` (a pasteboard type, such as `public.file-url`)
/// on a pasteboard of its own named `name`, then reads it back as a drop of
/// it would, and lets the pasteboard go: for tests, which never touch the
/// user's clipboard.
pub fn dropped_through(name: &str, kind: &str, value: &str) -> Result<Vec<Dropped>, String> {
    let class = objc::class(c"NSPasteboard").ok_or("no NSPasteboard")?;
    let (name, kind, value) = (cf::string(name)?, cf::string(kind)?, cf::string(value)?);
    objc::autoreleasepool(|| {
        // SAFETY: a pasteboard of its own, live within the pool, written,
        // read and released here.
        unsafe {
            let pasteboard = pasteboard_with_name(class, name.as_id());
            if pasteboard.is_null() {
                return Err("no pasteboard".to_string());
            }
            clear_contents(pasteboard);
            let put = set_string_for_type(pasteboard, value.as_id(), kind.as_id());
            let dropped = dropped_items(pasteboard);
            release_globally(pasteboard);
            if put { Ok(dropped) } else { Err("the pasteboard took nothing".into()) }
        }
    })
}
/// The pasteboard's type for plain text, `NSPasteboardTypeString`.
const PLAIN_TEXT: &str = "public.utf8-plain-text";
const HTML: &str = "public.html";

/// A CGEvent-backed NSEvent for menu matching when the host keyboard layout
/// maps `key.code` to `unmodified` (or `key.base`), so `NSMenu` enforces Shift
/// as on a real keyboard while tests simulating another layout keep the
/// synthetic event. Where the host types the character on another key (an
/// AZERTY "ç" on a Turkish Q Mac), the menus are handed that key with the same
/// modifiers, as this Mac's keyboard sends the character: on the synthetic
/// event AppKit would ignore Shift, and ⌘ç would be taken for ⇧⌘. there.
///
/// # Safety
/// `class` is `NSEvent`; called within an autorelease pool.
unsafe fn cg_menu_event(class: Id, key: &Key, unmodified: &str) -> Option<Id> {
    let os = os().ok()?;
    // SAFETY: keyboard CGEvents this side owns, wrapped in autoreleased
    // NSEvents within the caller's pool.
    let typed_by = |code: u16| unsafe {
        let cg = Cf::take((os.cg.CGEventCreateKeyboardEvent)(std::ptr::null(), code, true))?;
        (os.cg.CGEventSetFlags)(cg.as_ptr(), key.modifiers as u64);
        let event = event_with_cg_event(class, cg.as_ptr());
        // A modifier key's code makes a flagsChanged event, which has no
        // characters to ask for (AppKit raises).
        if event.is_null() || event_type(event) != KEY_DOWN {
            return None;
        }
        let unmod = cf::text(characters_ignoring_modifiers(event));
        let base = cf::text(characters_by_applying_modifiers(event, 0));
        // Where Shift is held, and makes another character of the key, that
        // is what counts: "/" on a Turkish 7, where a U.S. one has "&", and
        // no other key that has "/" without Shift, as the keypad's.
        let turned = key.modifiers & modifiers::SHIFT != 0 && key.base != key.shifted;
        let same = if turned { unmod == unmodified && base != unmod } else { unmod == unmodified || base == key.base };
        same.then_some(event)
    };
    typed_by(key.code).or_else(|| (0..0x80).filter(|&code| code != key.code).find_map(typed_by))
}

/// Formats a menu item's key equivalent without raw control or function
/// characters, for `View::menus`.
fn format_key(key: &str) -> String {
    let mut out = String::new();
    for c in key.chars() {
        if c.is_control() || ('\u{f700}'..='\u{f7ff}').contains(&c) {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// A frame for a window not on the screen.
extern "C" fn frame_now(view: *mut c_void) {
    let (view, state) = (view.cast::<objc::Object>(), state_of(view.cast()));
    state.dispatched.set(false);
    if state.wanted.replace(false) {
        deliver(view, Event::Frame);
    }
}

/// The display refreshed: a frame if one was asked for, then rest until
/// another is.
extern "C" fn step(this: Id, _: Sel, link: Id) {
    let state = state_of(this);
    if state.wanted.replace(false) {
        deliver(this, Event::Frame);
    }
    if !state.wanted.get() {
        // SAFETY: the live display link that called.
        unsafe { set_paused(link, true) }
    }
}

#[cfg(test)]
mod tests {
    use super::is_a_picture_alone;

    #[test]
    fn a_picture_copied_in_a_browser_is_no_address_and_words_stay_words() {
        for (html, alone) in [
            ("<meta charset='utf-8'><img src=\"https://example.com/a.png\" alt=\"A plan\"/>", true),
            ("<html><body><!--StartFragment--><IMG src=\"a.png\">&nbsp;<!--EndFragment--></body></html>", true),
            ("<p>As in <img src=\"a.png\"></p>", false),
            ("<p>Only words</p>", false),
            ("", false),
            ("<img src=\"a.png\"", false),
        ] {
            assert_eq!(is_a_picture_alone(html), alone, "{html}");
        }
    }
}
