//! What ReelNotes and a **tab plugin** share.
//!
//! A tab plugin is a library (`.dll` on Windows, `.dylib` on a Mac) that ReelNotes loads and
//! that draws its own tab inside ReelNotes' window, next to *Review* and *Edit*, with
//! ReelNotes' library on the left. The plugin's source stays its own: only this small crate
//! is shared. See docs/PLUGINS.md.
//!
//! Both sides must be built with the same compiler and the same UI library (this crate pins
//! it). `FINGERPRINT` records both; ReelNotes refuses a plugin whose fingerprint differs from
//! its own, so a mismatch shows a message instead of crashing.
//!
//! A plugin implements [`Plugin`] and exports it with [`export_plugin!`]:
//!
//! ```ignore
//! fn create(ctx: &egui::Context, host: &mut dyn Host) -> Box<dyn Plugin> { Box::new(MyTab::new(ctx, host)) }
//! reelnotes_plugin_api::export_plugin!(create);
//! ```

pub use egui;
use std::path::{Path, PathBuf};

/// This API's version (the major version of this crate).
pub const API_VERSION: u32 = 2;

/// Compiler, target and shared library versions of this build (see build.rs).
pub const FINGERPRINT: &str = env!("RN_PLUGIN_FINGERPRINT");

/// The exported names a plugin library must have.
pub const FINGERPRINT_SYMBOL: &[u8] = b"reelnotes_plugin_fingerprint\0";
pub const CREATE_SYMBOL: &[u8] = b"reelnotes_plugin_create\0";

/// `reelnotes_plugin_fingerprint`: a C string (no Rust types until the fingerprint matches).
pub type FingerprintFn = unsafe extern "C" fn() -> *const std::ffi::c_char;
/// `reelnotes_plugin_create`: called only when the fingerprints are identical.
pub type CreateFn = fn(ctx: &egui::Context, host: &mut dyn Host) -> Box<dyn Plugin>;

/// What ReelNotes offers a plugin while it draws or handles files.
pub trait Host {
    /// ReelNotes is in English (otherwise Icelandic).
    fn english(&self) -> bool;
    /// The name the user writes notes under.
    fn user_name(&self) -> String;
    /// ReelNotes' version.
    fn host_version(&self) -> String;
    /// The folder open in ReelNotes' library (None: "This PC" or nothing).
    fn library_folder(&self) -> Option<PathBuf>;
    /// Files selected in the library, in the library's order.
    fn selected_files(&self) -> Vec<PathBuf>;
    /// Files being dragged from the library right now (to show where they can be dropped).
    fn dragged_files(&self) -> Option<Vec<PathBuf>>;
    /// The files dragged from the library, taken: call when they are dropped on the plugin.
    fn take_dragged_files(&mut self) -> Option<Vec<PathBuf>>;
    /// Open this file in ReelNotes' Review tab.
    fn open_in_review(&mut self, path: &Path);
    /// Show this file or folder in ReelNotes' library.
    fn show_in_library(&mut self, path: &Path);
    /// A short notice at the bottom of ReelNotes' window.
    fn toast(&mut self, text: &str, error: bool);
    /// The folder the plugin is installed in (its other files, e.g. helper programs).
    fn plugin_dir(&self) -> PathBuf;
    /// A folder for the plugin's own settings and caches (kept through updates).
    fn data_dir(&self) -> PathBuf;
    /// Shows a video file with ReelNotes' own player in `rect`, at `time` seconds from its start,
    /// playing (with sound) while `playing` is true: the plugin's own timeline drives it, so there
    /// are no controls. `key` keeps the player between frames (one per place it is shown); a player
    /// that isn't drawn in a frame is paused. Returns the video's length in seconds once known.
    fn video_frame(&mut self, ui: &mut egui::Ui, key: &str, path: &Path, rect: egui::Rect, time: f64, playing: bool) -> Option<f64>;
    /// ReelNotes' parking lot: the plugin's copy of parking_lot_core must forward to it (see
    /// [`HostParkingLot`]), or a thread can wait forever for a lock and the program freezes.
    fn parking_lot(&self) -> *const HostParkingLot;
}

// ---------------------------------------------------------------------------------------------
// One parking lot for the whole program.
//
// egui's locks (parking_lot) put a thread that must wait in a table of parked threads, and an
// unlock wakes it from that table. ReelNotes and a plugin library each have their own copy of
// that code, and so their own table: a thread parked through one copy is never woken by an
// unlock through the other, and the program freezes. ReelNotes therefore hands its parking lot
// to the plugin (`Host::parking_lot`), and the plugin's copy of parking_lot_core forwards every
// park and unpark to it (BrightIdea: vendor/parking_lot_core, `set_host`).
// ---------------------------------------------------------------------------------------------

/// ReelNotes' parking lot as plain functions. UnparkResult travels as
/// `[unparked, requeued, have_more (0/1), be_fair (0/1)]`, ParkResult as `(0, token)` unparked /
/// `(1, 0)` invalid / `(2, 0)` timed out, RequeueOp and FilterOp as their position in the enum.
#[repr(C)]
#[allow(clippy::type_complexity)]
pub struct HostParkingLot {
    pub park: unsafe fn(usize, &mut dyn FnMut() -> bool, &mut dyn FnMut(), &mut dyn FnMut(usize, bool), usize, Option<std::time::Instant>) -> (u8, usize),
    pub unpark_one: unsafe fn(usize, &mut dyn FnMut([usize; 4]) -> usize) -> [usize; 4],
    pub unpark_all: unsafe fn(usize, usize) -> usize,
    pub unpark_requeue: unsafe fn(usize, usize, &mut dyn FnMut() -> u8, &mut dyn FnMut(u8, [usize; 4]) -> usize) -> [usize; 4],
    pub unpark_filter: unsafe fn(usize, &mut dyn FnMut(usize) -> u8, &mut dyn FnMut([usize; 4]) -> usize) -> [usize; 4],
}

mod host_lot {
    use parking_lot_core as plc;

    fn raw(r: plc::UnparkResult) -> [usize; 4] {
        [r.unparked_threads, r.requeued_threads, r.have_more_threads as usize, r.be_fair as usize]
    }

    fn requeue(op: u8) -> plc::RequeueOp {
        match op {
            1 => plc::RequeueOp::UnparkOneRequeueRest,
            2 => plc::RequeueOp::RequeueAll,
            3 => plc::RequeueOp::UnparkOne,
            4 => plc::RequeueOp::RequeueOne,
            _ => plc::RequeueOp::Abort,
        }
    }

    fn requeue_num(op: plc::RequeueOp) -> u8 {
        match op {
            plc::RequeueOp::Abort => 0,
            plc::RequeueOp::UnparkOneRequeueRest => 1,
            plc::RequeueOp::RequeueAll => 2,
            plc::RequeueOp::UnparkOne => 3,
            plc::RequeueOp::RequeueOne => 4,
        }
    }

    pub unsafe fn park(key: usize, validate: &mut dyn FnMut() -> bool, before_sleep: &mut dyn FnMut(), timed_out: &mut dyn FnMut(usize, bool), token: usize, timeout: Option<std::time::Instant>) -> (u8, usize) {
        match plc::park(key, validate, before_sleep, timed_out, plc::ParkToken(token), timeout) {
            plc::ParkResult::Unparked(t) => (0, t.0),
            plc::ParkResult::Invalid => (1, 0),
            plc::ParkResult::TimedOut => (2, 0),
        }
    }

    pub unsafe fn unpark_one(key: usize, callback: &mut dyn FnMut([usize; 4]) -> usize) -> [usize; 4] {
        raw(plc::unpark_one(key, |r| plc::UnparkToken(callback(raw(r)))))
    }

    pub unsafe fn unpark_all(key: usize, token: usize) -> usize {
        plc::unpark_all(key, plc::UnparkToken(token))
    }

    pub unsafe fn unpark_requeue(from: usize, to: usize, validate: &mut dyn FnMut() -> u8, callback: &mut dyn FnMut(u8, [usize; 4]) -> usize) -> [usize; 4] {
        raw(plc::unpark_requeue(from, to, || requeue(validate()), |op, r| plc::UnparkToken(callback(requeue_num(op), raw(r)))))
    }

    pub unsafe fn unpark_filter(key: usize, filter: &mut dyn FnMut(usize) -> u8, callback: &mut dyn FnMut([usize; 4]) -> usize) -> [usize; 4] {
        let f = |t: plc::ParkToken| match filter(t.0) {
            0 => plc::FilterOp::Unpark,
            1 => plc::FilterOp::Skip,
            _ => plc::FilterOp::Stop,
        };
        raw(plc::unpark_filter(key, f, |r| plc::UnparkToken(callback(raw(r)))))
    }
}

/// ReelNotes' own parking lot (what `Host::parking_lot` returns in ReelNotes).
pub static HOST_PARKING_LOT: HostParkingLot = HostParkingLot {
    park: host_lot::park,
    unpark_one: host_lot::unpark_one,
    unpark_all: host_lot::unpark_all,
    unpark_requeue: host_lot::unpark_requeue,
    unpark_filter: host_lot::unpark_filter,
};

/// A tab plugin.
pub trait Plugin {
    /// Draws the plugin's tab: the area right of ReelNotes' library.
    fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn Host);
    /// A right-click action from ReelNotes' library (`actions` in plugin.json).
    fn action(&mut self, _action: &str, _files: Vec<PathBuf>, _host: &mut dyn Host) {}
    /// Called every frame, also while another tab is open (background work, messages).
    fn tick(&mut self, _ctx: &egui::Context, _host: &mut dyn Host) {}
    /// ReelNotes is closing: save what must survive.
    fn save(&mut self) {}
    /// Why the plugin stopped working (it panicked), if it did.
    fn failed(&self) -> Option<String> {
        None
    }
}

/// Wraps a plugin so a panic inside it is caught on the plugin's own side (where it
/// happened) and the plugin is switched off instead of taking ReelNotes down.
pub struct Guarded {
    inner: Box<dyn Plugin>,
    failed: Option<String>,
}

impl Guarded {
    pub fn new(inner: Box<dyn Plugin>) -> Guarded {
        Guarded { inner, failed: None }
    }
    fn run(&mut self, f: impl FnOnce(&mut dyn Plugin)) {
        if self.failed.is_some() {
            return;
        }
        let inner = &mut self.inner;
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(inner.as_mut()))) {
            let msg = e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into());
            self.failed = Some(msg);
        }
    }
}

impl Plugin for Guarded {
    fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn Host) {
        self.run(|p| p.ui(ui, host));
    }
    fn action(&mut self, action: &str, files: Vec<PathBuf>, host: &mut dyn Host) {
        self.run(|p| p.action(action, files, host));
    }
    fn tick(&mut self, ctx: &egui::Context, host: &mut dyn Host) {
        self.run(|p| p.tick(ctx, host));
    }
    fn save(&mut self) {
        self.run(|p| p.save());
    }
    fn failed(&self) -> Option<String> {
        self.failed.clone()
    }
}

/// Exports a plugin: `export_plugin!(create)` where `create` is a [`CreateFn`].
#[macro_export]
macro_rules! export_plugin {
    ($create:path) => {
        #[no_mangle]
        pub extern "C" fn reelnotes_plugin_fingerprint() -> *const ::std::ffi::c_char {
            static FP: ::std::sync::OnceLock<::std::ffi::CString> = ::std::sync::OnceLock::new();
            FP.get_or_init(|| ::std::ffi::CString::new($crate::FINGERPRINT).unwrap_or_default()).as_ptr()
        }

        #[no_mangle]
        pub fn reelnotes_plugin_create(ctx: &$crate::egui::Context, host: &mut dyn $crate::Host) -> ::std::boxed::Box<dyn $crate::Plugin> {
            let created = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| $create(ctx, host)));
            match created {
                Ok(p) => ::std::boxed::Box::new($crate::Guarded::new(p)),
                Err(_) => {
                    struct Broken;
                    impl $crate::Plugin for Broken {
                        fn ui(&mut self, _ui: &mut $crate::egui::Ui, _host: &mut dyn $crate::Host) {}
                        fn failed(&self) -> Option<String> {
                            Some("the plugin failed to start".into())
                        }
                    }
                    ::std::boxed::Box::new(Broken)
                }
            }
        }
    };
}
