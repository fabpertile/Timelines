//! macOS: receive the "open documents" Apple Event. Finder sends it when files are dropped on the
//! app's icon in the Dock or in Finder, or opened with "Open With", whether or not the app is
//! already running. winit does not pass these on, so the app installs its own handler.
//!
//! NSApplication installs its own handler while launching, so ours goes in when the app posts
//! "will finish launching": after that, and before the event that launched the app is delivered.

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{define_class, msg_send, sel, AnyThread};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSString};
use std::path::PathBuf;
use std::ptr::NonNull;

const K_CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const K_AE_OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "OMFAAFViewerOpenHandler"]
    struct OpenHandler;

    impl OpenHandler {
        #[unsafe(method(handleOpenDocuments:withReplyEvent:))]
        fn handle_open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            crate::opened::push(files_in(event));
        }
    }
);

/// The file paths in an "open documents" event (its direct object is a list of files).
fn files_in(event: &NSAppleEventDescriptor) -> Vec<PathBuf> {
    let list: Option<Retained<NSAppleEventDescriptor>> =
        unsafe { msg_send![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT] };
    let Some(list) = list else { return Vec::new() };
    let n = list.numberOfItems();
    let items: Vec<Retained<NSAppleEventDescriptor>> = if n > 0 {
        (1..=n).filter_map(|i| list.descriptorAtIndex(i)).collect()
    } else {
        vec![list]
    };
    items
        .iter()
        .filter_map(|d| d.fileURLValue())
        .filter_map(|u| u.path())
        .map(|p| PathBuf::from(p.to_string()))
        .collect()
}

fn install_handler() {
    let handler: Retained<OpenHandler> = unsafe { msg_send![OpenHandler::alloc(), init] };
    unsafe {
        let _: () = msg_send![
            &*NSAppleEventManager::sharedAppleEventManager(),
            setEventHandler: &*handler,
            andSelector: sel!(handleOpenDocuments:withReplyEvent:),
            forEventClass: K_CORE_EVENT_CLASS,
            andEventID: K_AE_OPEN_DOCUMENTS
        ];
    }
    // The Apple Event manager does not keep the handler alive; it lives for the whole run.
    std::mem::forget(handler);
}

/// Call before the event loop starts.
pub fn install() {
    let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
    let block = block2::RcBlock::new(|_n: NonNull<NSNotification>| install_handler());
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
    };
    std::mem::forget(observer);
}
