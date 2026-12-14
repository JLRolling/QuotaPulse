/// Maps a POSIX locale tag (e.g. `pl_PL.UTF-8`, `en_US.UTF-8`) to `"pl"` or `"en"`.
pub fn parse_posix_locale(raw: &str) -> &'static str {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("c")
        || trimmed.eq_ignore_ascii_case("posix")
    {
        return "en";
    }
    let primary = trimmed
        .split(['.', '@', '_', '-'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if primary == "pl" {
        "pl"
    } else {
        "en"
    }
}

/// Detects the active Linux UI locale from `LC_ALL`, `LC_MESSAGES`, and `LANG`.
pub fn detect_linux_ui_locale() -> String {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return parse_posix_locale(trimmed).to_string();
            }
        }
    }
    "en".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_posix_locale_tags_to_supported_ui_locales() {
        assert_eq!(parse_posix_locale("pl_PL.UTF-8"), "pl");
        assert_eq!(parse_posix_locale("pl"), "pl");
        assert_eq!(parse_posix_locale("en_US.UTF-8"), "en");
        assert_eq!(parse_posix_locale("C.UTF-8"), "en");
        assert_eq!(parse_posix_locale(""), "en");
    }
}
