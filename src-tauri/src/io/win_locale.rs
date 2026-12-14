#[cfg(windows)]
use windows::Win32::Globalization::GetUserDefaultUILanguage;

const LANG_POLISH_PRIMARY_ID: u16 = 0x0015;

/// Maps a Win32 primary language identifier to a supported UI locale tag.
pub fn primary_lang_to_locale(primary_id: u16) -> &'static str {
    match primary_id {
        LANG_POLISH_PRIMARY_ID => "pl",
        _ => "en",
    }
}

/// Detects the current Windows display UI locale (`"pl"` or `"en"`).
pub fn detect_windows_ui_locale() -> String {
    #[cfg(windows)]
    {
        // SAFETY: `GetUserDefaultUILanguage` returns a LANGID scalar with no pointer parameters.
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        let primary_id = lang_id & 0x03FF;
        primary_lang_to_locale(primary_id).to_string()
    }

    #[cfg(not(windows))]
    {
        "en".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_polish_and_english_primary_language_ids() {
        assert_eq!(primary_lang_to_locale(0x0415 & 0x03FF), "pl");
        assert_eq!(primary_lang_to_locale(0x0409 & 0x03FF), "en");
    }
}
