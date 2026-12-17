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
}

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
