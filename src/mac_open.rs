//! Mac: „Opna með → ReelNotes“ í Finder. Finder sendir skrárnar sem Apple-atburð (ekki á
//! skipanalínunni), og hann berst til umsjónarmanns forritsins (`NSApplicationDelegate`).
//! winit skráir engan slíkan, svo ReelNotes skráir sinn eigin rétt áður en forritið klárar
//! að ræsast (þá berast líka skrár sem forritið var ræst með). Skrárnar bíða hér þar til
//! glugginn sækir þær í næsta ramma.
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{declare_class, msg_send_id, mutability, sel, ClassType, DeclaredClass};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSApplicationWillFinishLaunchingNotification};
use objc2_foundation::{MainThreadMarker, NSArray, NSNotification, NSNotificationCenter, NSObjectProtocol, NSURL};

static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

declare_class!(
    struct OpenDelegate;

    unsafe impl ClassType for OpenDelegate {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "ReelNotesOpenDelegate";
    }

    impl DeclaredClass for OpenDelegate {}

    unsafe impl NSObjectProtocol for OpenDelegate {}

    unsafe impl NSApplicationDelegate for OpenDelegate {
        /// Finder: „Opna með → ReelNotes“, eða skrá dregin á táknið í Dock.
        #[method(application:openURLs:)]
        fn application_open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
            for u in urls.iter() {
                if let Some(p) = unsafe { u.path() } {
                    OPENED.lock().unwrap().push(PathBuf::from(p.to_string()));
                }
            }
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
        }
    }

    unsafe impl OpenDelegate {
        /// Forritið er að klára að ræsast: gerast umsjónarmaður þess (fyrir fyrstu skrárnar).
        #[method(reelnotesWillFinishLaunching:)]
        fn will_finish(&self, _n: &NSNotification) {
            let mtm = MainThreadMarker::from(self);
            let app = NSApplication::sharedApplication(mtm);
            app.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
    }
);

/// Kallað í `main` áður en glugginn er búinn til (á aðalþræðinum).
pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let d: Retained<OpenDelegate> = unsafe { msg_send_id![super(mtm.alloc::<OpenDelegate>().set_ivars(())), init] };
    let center = unsafe { NSNotificationCenter::defaultCenter() };
    unsafe { center.addObserver_selector_name_object(&d, sel!(reelnotesWillFinishLaunching:), Some(NSApplicationWillFinishLaunchingNotification), None) };
    // lifir jafn lengi og forritið
    std::mem::forget(d);
}

/// Svo nýjar skrár veki gluggann strax.
pub fn set_ctx(ctx: &eframe::egui::Context) {
    let _ = CTX.set(ctx.clone());
}

/// Skrár sem Finder bað um að opna síðan síðast.
pub fn take() -> Vec<PathBuf> {
    std::mem::take(&mut *OPENED.lock().unwrap())
}
