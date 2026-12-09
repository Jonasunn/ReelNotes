//! Tungumál viðmótsins: íslenska (sjálfgefið) eða enska.
//!
//! `t("íslenska", "English")` velur texta eftir völdu tungumáli og
//! `tf!("… {x} …", "… {x} …")` gerir það sama með sniðnum texta.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    Is,
    En,
}

impl Lang {
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Is => "Íslenska",
            Lang::En => "English",
        }
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(lang: Lang) {
    ENGLISH.store(lang == Lang::En, Ordering::Relaxed);
}

pub fn en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Velur texta eftir tungumáli.
pub fn t(is: &'static str, en_text: &'static str) -> &'static str {
    if en() {
        en_text
    } else {
        is
    }
}

/// Sniðinn texti á réttu tungumáli: `tf!("{n} opnar", "{n} open")`.
#[macro_export]
macro_rules! tf {
    ($is:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::en() {
            format!($en $(, $arg)*)
        } else {
            format!($is $(, $arg)*)
        }
    };
}
