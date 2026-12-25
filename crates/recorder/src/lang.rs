//! The language setting, and the few texts the recorder process shows itself:
//! the tray menu and the in-game popup. The windows are translated in ui/i18n.js.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    /// The one Windows is in, if it's one of these.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "zh-TW")]
    TraditionalChinese,
}

/// Taiwan, Hong Kong and Macau. Mainland China and Singapore read Simplified.
fn is_traditional(langid: u16) -> bool {
    matches!(langid, 0x0404 | 0x0C04 | 0x1404)
}

impl Language {
    /// Never `Auto`.
    pub fn resolve(self) -> Self {
        match self {
            Self::Auto if is_traditional(unsafe { GetUserDefaultUILanguage() }) => Self::TraditionalChinese,
            Self::Auto => Self::English,
            chosen => chosen,
        }
    }
}

static CHINESE: AtomicBool = AtomicBool::new(false);

pub(crate) fn set(language: Language) {
    CHINESE.store(language.resolve() == Language::TraditionalChinese, Ordering::Relaxed);
}

pub(crate) fn is_chinese() -> bool {
    CHINESE.load(Ordering::Relaxed)
}

/// Whichever of the two the settings ask for.
pub fn tr(english: &'static str, chinese: &'static str) -> &'static str {
    if is_chinese() {
        chinese
    } else {
        english
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_language_wins_over_windows() {
        assert_eq!(Language::English.resolve(), Language::English);
        assert_eq!(Language::TraditionalChinese.resolve(), Language::TraditionalChinese);
        assert_ne!(Language::Auto.resolve(), Language::Auto);
    }

    #[test]
    fn only_traditional_chinese_windows_counts() {
        assert!([0x0404, 0x0C04, 0x1404].into_iter().all(is_traditional));
        assert!(![0x0409, 0x0804, 0x1004, 0x0411].into_iter().any(is_traditional));
    }

    #[test]
    fn names_match_the_ui() {
        let names = [Language::Auto, Language::English, Language::TraditionalChinese].map(|l| serde_json::to_string(&l).unwrap());
        assert_eq!(names, ["\"auto\"", "\"en\"", "\"zh-TW\""]);
    }
}
