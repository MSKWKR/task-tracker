//! Pure domain rules, kept free of framework/DB types so the offline
//! regression suite can exercise them without network or database.

pub const TITLE_MAX: usize = 120;
pub const NOTES_MAX: usize = 2000;
pub const TASK_CAP: u64 = 1000;
pub const ARCHIVE_AFTER_DAYS: i64 = 7;

/// Returns the trimmed title. Control characters are refused: PostgreSQL
/// cannot store NUL at all, and the rest have no meaning in a one-line title.
pub fn validate_title(raw: &str) -> Result<String, &'static str> {
    let title = raw.trim();
    if title.is_empty() {
        return Err("The title field is required.");
    }
    if title.chars().count() > TITLE_MAX {
        return Err("The title must be at most 120 characters.");
    }
    if title.chars().any(char::is_control) {
        return Err("The title contains characters that cannot be saved.");
    }
    Ok(title.to_string())
}

/// Notes keep newlines and tabs; only NUL is refused, because PostgreSQL
/// `text` cannot hold it and the insert would fail with a server error.
pub fn validate_notes(raw: &str) -> Result<String, &'static str> {
    if raw.chars().count() > NOTES_MAX {
        return Err("The notes must be at most 2000 characters.");
    }
    if raw.contains('\0') {
        return Err("The notes contain characters that cannot be saved.");
    }
    Ok(raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_notes_caps() {
        assert_eq!(validate_title("  hello  ").as_deref(), Ok("hello"));
        assert!(validate_title("   ").is_err());
        assert!(validate_title(&"a".repeat(TITLE_MAX)).is_ok());
        assert!(validate_title(&"a".repeat(TITLE_MAX + 1)).is_err());
        assert!(validate_notes("").is_ok());
        assert!(validate_notes(&"n".repeat(NOTES_MAX)).is_ok());
        assert!(validate_notes(&"n".repeat(NOTES_MAX + 1)).is_err());
    }

    #[test]
    fn caps_count_characters_not_bytes() {
        assert!(validate_title(&"任".repeat(TITLE_MAX)).is_ok());
        assert!(validate_title(&"任".repeat(TITLE_MAX + 1)).is_err());
        assert!(validate_notes(&"😀".repeat(NOTES_MAX)).is_ok());
    }

    #[test]
    fn unstorable_characters_are_refused() {
        assert!(validate_title("a\0b").is_err());
        assert!(validate_title("two\nlines").is_err());
        assert!(validate_notes("a\0b").is_err());
        assert!(validate_notes("two\n\tlines").is_ok());
    }
}
