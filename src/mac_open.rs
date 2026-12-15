//! Mac: „Opna með → ReelNotes“ í Finder. Finder sendir skrárnar sem Apple-atburð („odoc“,
//! ekki á skipanalínunni). ReelNotes setur sinn eigin móttakara fyrir þann atburð um leið og
//! forritið er að klára að ræsast (þá berast líka skrárnar sem það var ræst með).
//!
//! ATH: hér má EKKI skipta um umsjónarmann forritsins (`NSApp.delegate`). winit (gluggasafnið)
//! notar sinn eigin og stöðvar forritið ef honum er skipt út – það gerði útgáfa 0.5.9, sem
//! lokaðist þá strax á Mac. Apple-atburðamóttakari kemur ekki nálægt honum.
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{declare_class, msg_send, msg_send_id, mutability, sel, ClassType, DeclaredClass};
use objc2_app_kit::NSApplicationWillFinishLaunchingNotification;
use objc2_foundation::{MainThreadMarker, NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSObjectProtocol};

/// Skrár (sem `file://`-slóðir) sem Finder bað um að opna.
static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

const K_CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const K_AE_OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const TYPE_FILE_URL: u32 = u32::from_be_bytes(*b"furl");

declare_class!(
    struct OpenHandler;

    unsafe impl ClassType for OpenHandler {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "ReelNotesOpenHandler";
    }

    impl DeclaredClass for OpenHandler {}

    unsafe impl NSObjectProtocol for OpenHandler {}

    unsafe impl OpenHandler {
        /// Forritið er að klára að ræsast: AppKit hefur sett sína móttakara, svo okkar kemur í
        /// stað þess sem tekur við „opna skrár“.
        #[method(reelnotesWillFinishLaunching:)]
        fn will_finish(&self, _n: &NSNotification) {
            unsafe {
                let m = NSAppleEventManager::sharedAppleEventManager();
                let _: () = msg_send![&*m, setEventHandler: self, andSelector: sel!(reelnotesOpen:withReply:), forEventClass: K_CORE_EVENT_CLASS, andEventID: K_AE_OPEN_DOCUMENTS];
            }
        }

        /// Finder: „Opna með → ReelNotes“, eða skrá dregin á táknið í Dock.
        #[method(reelnotesOpen:withReply:)]
        fn open(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let list: Option<Retained<NSAppleEventDescriptor>> = unsafe { msg_send_id![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT] };
            let Some(list) = list else { return };
            let n = unsafe { list.numberOfItems() };
            for i in 1..=n {
                let Some(item) = (unsafe { list.descriptorAtIndex(i) }) else { continue };
                let url: Option<Retained<NSAppleEventDescriptor>> = unsafe { msg_send_id![&*item, coerceToDescriptorType: TYPE_FILE_URL] };
                let Some(url) = url else { continue };
                if let Some(s) = unsafe { url.stringValue() } {
                    OPENED.lock().unwrap().push(s.to_string());
                }
            }
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
        }
    }
);

/// Kallað í `main` áður en glugginn er búinn til (á aðalþræðinum).
pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let d: Retained<OpenHandler> = unsafe { msg_send_id![super(mtm.alloc::<OpenHandler>().set_ivars(())), init] };
    let center = unsafe { NSNotificationCenter::defaultCenter() };
    unsafe { center.addObserver_selector_name_object(&d, sel!(reelnotesWillFinishLaunching:), Some(NSApplicationWillFinishLaunchingNotification), None) };
    // lifir jafn lengi og forritið
    std::mem::forget(d);
}

/// Svo nýjar skrár veki gluggann strax.
pub fn set_ctx(ctx: &eframe::egui::Context) {
    let _ = CTX.set(ctx.clone());
}

/// Skrár sem Finder bað um að opna síðan síðast (slóðir á skrárnar).
pub fn take() -> Vec<PathBuf> {
    std::mem::take(&mut *OPENED.lock().unwrap()).into_iter().map(|u| PathBuf::from(crate::library::clean_pasted(&u))).collect()
}
