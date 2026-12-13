//! The video editor shown in the Edit tab (from the Video-Editor project, "Cutline").
#![allow(dead_code, float_literal_f32_fallback, unknown_lints)]
pub mod app;
pub mod audio;
pub mod captions;
pub mod export;
pub mod icons;
pub mod media;
pub mod model;
pub mod panels;
pub mod player;
pub mod raster;
pub mod theme;
pub mod timeline;
pub mod tt;

pub use app::App as Editor;
