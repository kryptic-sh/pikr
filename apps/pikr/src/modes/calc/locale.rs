//! The separators the system's locale writes numbers with, and how the
//! config's `[calc]` keys override them.
//!
//! Windows asks `GetLocaleInfoEx` for the user's locale; unix asks
//! `localeconv()` under the environment's `LC_NUMERIC` (from `LC_ALL`,
//! `LC_NUMERIC` or `LANG`). Verified on Windows only; the unix path is
//! exercised by CI's Linux and macOS test runs, which check that it answers.

use super::format::Separators;

/// Characters calc reads as operators, digits' neighbours or brackets, so
/// none of them can be a separator.
const RESERVED: &[char] = &[
    '+', '-', '−', '*', '×', '·', '/', '÷', '^', '%', '!', '(', ')', ';', '√', '°',
];

/// The separators to use: the config's where it sets them, else the
/// system's, else `.` and `,`.
///
/// On unix this switches the process's `LC_NUMERIC` for the duration of the
/// query, which is not thread-safe: call it while no other thread uses the C
/// locale. pikr calls it before it starts any thread, and nothing else in
/// pikr (or its tests) touches the C locale.
pub fn separators(decimal: Option<char>, group: Option<char>) -> Separators {
    resolve(system(), decimal, group)
}

/// Checks a config override, so a bad one fails the config load with a
/// message rather than silently misreading numbers.
pub fn validate(decimal: Option<char>, group: Option<char>) -> Result<(), String> {
    if let Some(d) = decimal
        && d != '.'
        && d != ','
    {
        return Err(format!(
            "calc.decimal_separator must be \".\" or \",\", not {d:?}"
        ));
    }
    if let Some(g) = group
        && (g.is_alphanumeric() || RESERVED.contains(&g))
    {
        return Err(format!(
            "calc.thousands_separator {g:?} is a digit, letter or operator"
        ));
    }
    if let (Some(d), Some(g)) = (decimal, group)
        && d == g
    {
        return Err(format!(
            "calc.decimal_separator and calc.thousands_separator are both {d:?}"
        ));
    }
    Ok(())
}

/// What the system's locale answered: its decimal mark, and its group
/// separator when it has one (the C locale has none).
type System = Option<(char, Option<char>)>;

fn resolve(system: System, decimal: Option<char>, group: Option<char>) -> Separators {
    let system_decimal = system.map(|(d, _)| d).filter(|d| *d == '.' || *d == ',');
    let decimal = decimal.or(system_decimal).unwrap_or('.');
    let system_group = system
        .and_then(|(_, g)| g)
        .filter(|g| !g.is_alphanumeric() && !RESERVED.contains(g));
    let group = group
        .or(system_group)
        .filter(|g| *g != decimal)
        .unwrap_or(if decimal == ',' { '.' } else { ',' });
    Separators { decimal, group }
}

/// The text as a separator, when it is exactly one character.
fn one_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "queries the Win32 user locale via GetLocaleInfoEx"
)]
fn system() -> System {
    use windows::Win32::Globalization::{
        GetLocaleInfoEx,
        LOCALE_SDECIMAL,
        LOCALE_STHOUSAND,
    };
    use windows::core::PCWSTR;

    let read = |kind: u32| -> Option<char> {
        // The documented limit for both values is four characters plus the
        // terminating NUL.
        let mut buffer = [0u16; 8];
        // SAFETY: a null locale name is `LOCALE_NAME_USER_DEFAULT`, and the
        // call writes at most `buffer.len()` UTF-16 units into the slice it is
        // given, returning how many it wrote (NUL included) or 0 on failure.
        let written = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(&mut buffer)) };
        let len = usize::try_from(written).ok()?.checked_sub(1)?;
        one_char(&String::from_utf16(buffer.get(..len)?).ok()?)
    };
    Some((read(LOCALE_SDECIMAL)?, read(LOCALE_STHOUSAND)))
}

#[cfg(unix)]
#[expect(
    unsafe_code,
    reason = "queries the C locale via setlocale and localeconv"
)]
fn system() -> System {
    use std::ffi::CStr;

    // SAFETY: passing a null locale only queries the current `LC_NUMERIC`
    // setting; no other thread uses the C locale (see `separators`).
    let current = unsafe { libc::setlocale(libc::LC_NUMERIC, std::ptr::null()) };
    let previous = (!current.is_null()).then(|| {
        // SAFETY: `current` is non-null and points to a NUL-terminated string
        // returned by `setlocale`, copied before the next `setlocale` call.
        unsafe { CStr::from_ptr(current) }.to_owned()
    });
    // SAFETY: `c"".as_ptr()` is a valid NUL-terminated static string, and no
    // other thread reads or mutates the C locale.
    if unsafe { libc::setlocale(libc::LC_NUMERIC, c"".as_ptr()) }.is_null() {
        return None;
    }
    // SAFETY: `localeconv` reads the current C locale with no concurrent
    // locale callers.
    let conv = unsafe { libc::localeconv() };
    let read = |field: *const libc::c_char| -> Option<char> {
        if field.is_null() {
            return None;
        }
        // SAFETY: `field` is a non-null NUL-terminated string from `lconv` and
        // stays valid until `setlocale` restores `previous` below.
        let text = unsafe { CStr::from_ptr(field) }.to_str().ok()?;
        one_char(text)
    };
    let answer = if conv.is_null() {
        None
    } else {
        // SAFETY: `conv` is non-null and points to `localeconv`'s static
        // `lconv` struct, valid until the next `setlocale` call.
        let (decimal_point, thousands_sep) =
            unsafe { ((*conv).decimal_point, (*conv).thousands_sep) };
        read(decimal_point).map(|d| (d, read(thousands_sep)))
    };
    if let Some(previous) = &previous {
        // SAFETY: `previous` is a NUL-terminated C string copied from the
        // initial `setlocale` query, and no other thread uses the C locale.
        unsafe {
            libc::setlocale(libc::LC_NUMERIC, previous.as_ptr());
        }
    }
    answer
}

#[cfg(not(any(unix, windows)))]
fn system() -> System {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seps(decimal: char, group: char) -> Separators {
        Separators { decimal, group }
    }

    #[test]
    fn the_system_answer_is_used_as_given() {
        assert_eq!(resolve(Some(('.', Some(','))), None, None), seps('.', ','));
        assert_eq!(resolve(Some((',', Some('.'))), None, None), seps(',', '.'));
        assert_eq!(
            resolve(Some((',', Some('\u{202f}'))), None, None),
            seps(',', '\u{202f}')
        );
    }

    #[test]
    fn a_missing_or_unusable_answer_falls_back() {
        assert_eq!(resolve(None, None, None), seps('.', ','));
        // The C locale has a decimal point and no grouping.
        assert_eq!(resolve(Some(('.', None)), None, None), seps('.', ','));
        assert_eq!(resolve(Some((',', None)), None, None), seps(',', '.'));
        // A decimal mark calc cannot read is replaced, not trusted.
        assert_eq!(resolve(Some(('٫', Some('٬'))), None, None), seps('.', '٬'));
    }

    #[test]
    fn the_config_wins_and_never_collides() {
        let german = Some((',', Some('.')));
        assert_eq!(resolve(german, Some('.'), None), seps('.', ','));
        assert_eq!(resolve(german, None, Some(' ')), seps(',', ' '));
        assert_eq!(resolve(None, Some(','), Some('\'')), seps(',', '\''));
    }

    #[test]
    fn bad_overrides_are_refused() {
        assert!(validate(Some('.'), Some(',')).is_ok());
        assert!(validate(None, None).is_ok());
        assert!(validate(Some(';'), None).is_err());
        assert!(validate(None, Some('5')).is_err());
        assert!(validate(None, Some('-')).is_err());
        assert!(validate(Some(','), Some(',')).is_err());
    }

    #[test]
    fn the_system_answers() {
        // Whatever this machine's locale is, the query must work and give
        // separators calc can use.
        let found = separators(None, None);
        assert_ne!(found.decimal, found.group);
        assert!(found.decimal == '.' || found.decimal == ',');
    }
}
