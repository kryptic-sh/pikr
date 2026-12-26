//! Entry icons: XDG icon-theme lookup and decoding, both cached.
//!
//! drun entries carry an `Icon=` value that's either an absolute path or a
//! freedesktop name (e.g. `"firefox"`). The view asks for an entry's icon only
//! as its row is built, so startup pays nothing for entries the user never
//! scrolls to.

use std::{
    collections::HashMap,
    path::{
        Path,
        PathBuf,
    },
    sync::Arc,
    time::Duration,
};

#[cfg(unix)]
use std::collections::HashSet;
#[cfg(unix)]
use std::ffi::OsString;

use crcbl_image::theme::{
    FileVersion,
    IconThemes,
    SearchPath,
};
use crcbl_image::{
    ImageError,
    Limits,
    Rgba8Image,
};

/// Conventional generic-application icon names tried in order when an
/// entry's `Icon=` is missing or doesn't resolve. Hicolor + most theme
/// inheritances ship at least one of these.
pub const GENERIC_FALLBACK_NAMES: &[&str] = &[
    "application-x-executable",
    "applications-other",
    "application-x-generic",
    "applications-system",
    "exec",
];

/// Themes searched, in order, after `hicolor` misses. Some minimal systems
/// (headless sway, fresh installs) ship only hicolor, which doesn't carry
/// the conventional `application-x-executable` / `applications-other`
/// generic icons; Adwaita and Papirus do, and `breeze` is the KDE
/// equivalent.
const FALLBACK_THEMES: &[&str] = &["Adwaita", "Papirus", "breeze"];

/// How long a missed name stays cached before it is looked up again — so an
/// icon theme installed while pikr runs is picked up without waiting for a
/// restart, while a persistently-missing name isn't re-resolved on every row
/// rebuild. Hits are served for the session.
const MISS_RELOOKUP: Duration = Duration::from_secs(60);

/// Bounds on one decoded icon. `Icon=` paths come from user-writable
/// `.desktop` files, so the file is untrusted; no real icon is larger.
const ICON_LIMITS: Limits = Limits {
    max_width: 1024,
    max_height: 1024,
    max_bytes: 1024 * 1024 * 4,
};

/// The largest icon file read at all, before decoding bounds it by
/// [`ICON_LIMITS`]: an `Icon=` naming a disc image must not be loaded whole.
/// Far above any real icon (the largest on a desktop with Adwaita, Breeze
/// and Papirus is under 3 MB, cursors and resource bundles aside).
const MAX_ICON_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// One decoded file, at one size, as it was when read.
struct Decoded {
    version: FileVersion,
    size: u32,
    /// `None` when the file could not be decoded, so a broken icon is not
    /// re-read on every row rebuild either.
    image: Option<Arc<Rgba8Image>>,
}

/// Per-process icon cache: theme lookups through [`IconThemes`] (which caches
/// hits, and misses for [`MISS_RELOOKUP`]), and decoded images keyed by file
/// version, so a file replaced on disk while pikr runs is decoded again.
pub struct IconCache {
    themes: IconThemes,
    decoded: HashMap<PathBuf, Decoded>,
}

impl IconCache {
    /// Lookups in `chosen` ([`icon_theme::chosen`](super::icon_theme::chosen)),
    /// in order, then [`FALLBACK_THEMES`], then `hicolor`.
    pub fn new(chosen: &[String]) -> Self {
        let (theme, rest) = chosen
            .split_first()
            .map_or(("hicolor", &[][..]), |(first, rest)| (first.as_str(), rest));
        let fallbacks = rest
            .iter()
            .cloned()
            .chain(FALLBACK_THEMES.iter().map(|t| (*t).to_owned()));
        let themes = IconThemes::new(search_path(), theme, MISS_RELOOKUP)
            .with_fallback_themes(fallbacks)
            .with_generic_names(GENERIC_FALLBACK_NAMES.iter().map(|n| (*n).to_owned()));
        Self {
            themes,
            decoded: HashMap::new(),
        }
    }

    /// The file for an entry's `Icon=` value at `size` × `scale` pixels: an
    /// absolute path that exists, or a theme icon. A missing or unresolvable
    /// name falls back through [`GENERIC_FALLBACK_NAMES`], so the row still
    /// gets the generic application icon. Off Linux and the BSDs there are no
    /// theme directories, so only absolute paths resolve.
    pub fn resolve(&mut self, icon: Option<&str>, size: u32, scale: u32) -> Option<PathBuf> {
        let name = icon
            .filter(|name| !name.is_empty())
            .unwrap_or(GENERIC_FALLBACK_NAMES[0]);
        self.themes.lookup(name, size, scale)
    }

    /// `path` decoded to fit a `size` × `size` square, cached per file
    /// version. `None` when the file can't be read or decoded — including an
    /// SVG that uses something crcbl's renderer does not draw, which it
    /// refuses rather than drawing it partly.
    pub fn image(&mut self, path: &Path, size: u32) -> Option<Arc<Rgba8Image>> {
        let version = FileVersion::of(path)?;
        if let Some(cached) = self.decoded.get(path)
            && cached.version == version
            && cached.size == size
        {
            return cached.image.clone();
        }
        let image = read_capped(path, MAX_ICON_FILE_BYTES)
            .map_err(|e| e.to_string())
            .and_then(|bytes| decode(&bytes, size).map_err(|e| e.to_string()))
            .inspect_err(|e| tracing::debug!(path = %path.display(), "icon not drawn: {e}"))
            .ok()
            .map(Arc::new);
        self.decoded.insert(
            path.to_path_buf(),
            Decoded {
                version,
                size,
                image: image.clone(),
            },
        );
        image
    }

    /// Number of decoded files cached. Used in tests.
    #[cfg(test)]
    fn decoded_len(&self) -> usize {
        self.decoded.len()
    }
}

/// The icon search path, with the Flatpak installations' exported `icons`
/// roots placed after the user's own roots and before the data dirs' roots,
/// so a flatpak app's icon is found without letting flatpak theme roots win
/// over a theme the user installed themselves. Each root appears once.
#[cfg(unix)]
fn search_path() -> SearchPath {
    search_path_from(SearchPath::from_environment(), |var| std::env::var_os(var))
}

/// [`search_path`] with the environment read through `var`, so tests need not
/// mutate the process environment.
#[cfg(unix)]
fn search_path_from(search: SearchPath, var: impl Fn(&str) -> Option<OsString>) -> SearchPath {
    let flatpak_roots = crate::flatpak::export_share_dirs_from(&var)
        .into_iter()
        .map(|share| share.join("icons"));
    with_flatpak_roots(search, flatpak_roots, var)
}

#[cfg(not(unix))]
fn search_path() -> SearchPath {
    SearchPath::from_environment()
}

/// How many leading theme roots [`SearchPath::from_environment`] derives from
/// the user's own directories: `$XDG_DATA_HOME/icons` (or
/// `~/.local/share/icons` when it is unset) and, when `$HOME` is set,
/// `~/.icons`. `var` reads the environment, and an empty value counts as
/// unset, as the Base Directory specification has it.
///
/// This mirrors crcbl-image 0.22.0's private `SearchPath::from_variables`; an
/// upgrade that changes how that derivation orders or counts roots must
/// re-check this count against it.
#[cfg(unix)]
fn user_root_count(var: impl Fn(&str) -> Option<OsString>) -> usize {
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    let home = set("HOME");
    usize::from(home.is_some() || set("XDG_DATA_HOME").is_some()) + usize::from(home.is_some())
}

/// `search` with `flatpak_roots` placed after its user-level roots and before
/// every other root, each path appearing once. `SearchPath::prepend` would put
/// them ahead of the user's own theme directories, which is the wrong
/// precedence.
///
/// The boundary is the count of roots that come from the user's own
/// directories ([`user_root_count`]), not a match on their values: a
/// `$XDG_DATA_DIRS` entry that repeats a user root must not move the flatpak
/// roots ahead of it. A flatpak root the search path already holds is moved up
/// to that position rather than duplicated, so a theme tree is walked once.
///
/// Relies on `search` having been built from the same environment `var` reads,
/// as [`search_path_from`] does, since the boundary is a count rather than a
/// check on the roots' values. It also relies on crcbl-image 0.22.0's private
/// `SearchPath::from_variables` putting the user's roots first in the order
/// [`user_root_count`] counts; an upgrade that changes either must re-check the
/// derivation.
#[cfg(unix)]
fn with_flatpak_roots(
    search: SearchPath,
    flatpak_roots: impl IntoIterator<Item = PathBuf>,
    var: impl Fn(&str) -> Option<OsString>,
) -> SearchPath {
    let at = user_root_count(&var).min(search.theme_roots.len());
    let mut roots: Vec<PathBuf> = Vec::new();
    roots.extend(search.theme_roots[..at].iter().cloned());
    roots.extend(flatpak_roots);
    roots.extend(search.theme_roots[at..].iter().cloned());
    let mut seen = HashSet::new();
    roots.retain(|root| seen.insert(root.clone()));
    SearchPath {
        theme_roots: roots,
        bare_roots: search.bare_roots,
    }
}

/// `path`'s bytes, or an error for a file larger than `cap` bytes, read no
/// further than one byte past it.
fn read_capped(path: &Path, cap: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(cap + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > cap {
        return Err(std::io::Error::other(format!("larger than {cap} bytes")));
    }
    Ok(bytes)
}

/// `bytes` decoded by their format's signature, then scaled down to fit a
/// `size` × `size` square. SVG has no signature; anything unrecognised is
/// tried as SVG, which rejects what is not.
fn decode(bytes: &[u8], size: u32) -> Result<Rgba8Image, ImageError> {
    use crcbl_image::{
        bmp,
        ico,
        jpeg,
        png,
        resize,
        svg,
        webp,
        xpm,
    };
    let image = if bytes.starts_with(b"\x89PNG") {
        png::decode(bytes, &ICON_LIMITS)?
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg::decode(bytes, &ICON_LIMITS)?
    } else if bytes.starts_with(b"BM") {
        bmp::decode(bytes, &ICON_LIMITS)?
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        ico::decode(bytes, size, &ICON_LIMITS)?
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp::decode(bytes, &ICON_LIMITS)?
    } else if bytes.trim_ascii_start().starts_with(b"/* XPM */") || bytes.starts_with(b"! XPM2") {
        xpm::decode(bytes, &ICON_LIMITS)?
    } else {
        // Rendered straight at the target size: nothing to scale.
        return svg::decode(bytes, size, 1, &ICON_LIMITS);
    };
    let (width, height) = resize::shrink_to_fit((image.width(), image.height()), (size, size));
    resize::resize(&image, width, height, &ICON_LIMITS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED_SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
    const GREEN_SQUARE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#00ff00"/></svg>"##;

    fn pin_mtime(path: &Path, t: std::time::SystemTime) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    /// The first pixel's RGBA.
    fn first_pixel(image: &Rgba8Image) -> [u8; 4] {
        image.pixels()[..4].try_into().unwrap()
    }

    #[test]
    fn absolute_path_that_exists_resolves_to_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("icon.svg");
        std::fs::write(&path, RED_SQUARE).unwrap();
        let mut cache = IconCache::new(&[]);
        let name = path.to_string_lossy();
        assert_eq!(cache.resolve(Some(&name), 24, 1), Some(path.clone()));
    }

    #[test]
    fn read_capped_refuses_a_file_over_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("icon.svg");
        std::fs::write(&path, [0u8; 11]).unwrap();
        assert_eq!(read_capped(&path, 11).unwrap().len(), 11);
        assert!(read_capped(&path, 10).is_err());
    }

    #[test]
    fn svg_decodes_at_the_requested_size() {
        let image = decode(RED_SQUARE.as_bytes(), 24).expect("decode");
        assert_eq!((image.width(), image.height()), (24, 24));
        assert_eq!(first_pixel(&image), [0xff, 0, 0, 0xff]);
    }

    #[test]
    fn zero_size_svg_is_refused() {
        let zero = br#"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0"/>"#;
        assert!(decode(zero, 24).is_err());
    }

    #[test]
    fn garbage_is_refused() {
        assert!(decode(b"\x89PNG not-really-a-png", 24).is_err());
        assert!(decode(b"not an image at all", 24).is_err());
    }

    #[test]
    fn missing_file_is_none_and_not_cached() {
        let mut cache = IconCache::new(&[]);
        let dir = tempfile::tempdir().unwrap();
        assert!(cache.image(&dir.path().join("nope.png"), 24).is_none());
        assert_eq!(cache.decoded_len(), 0);
    }

    #[test]
    fn decode_is_cached_per_file_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("icon.svg");
        std::fs::write(&path, RED_SQUARE).unwrap();
        let mut cache = IconCache::new(&[]);
        let first = cache.image(&path, 24).expect("decode");
        let again = cache.image(&path, 24).expect("cache hit");
        assert!(
            Arc::ptr_eq(&first, &again),
            "same version must not re-decode"
        );

        // Same length, different content: only the pinned mtime moves.
        let t0 = std::time::SystemTime::now();
        std::fs::write(&path, GREEN_SQUARE).unwrap();
        pin_mtime(&path, t0 + Duration::from_millis(1));
        let second = cache.image(&path, 24).expect("re-decode");
        assert_eq!(first_pixel(&second), [0, 0xff, 0, 0xff]);
        assert_eq!(cache.decoded_len(), 1, "entry replaced, not duplicated");
    }

    #[test]
    fn xpm_is_decoded_by_its_signature() {
        const XPM: &[u8] = b"/* XPM */
static char *icon[] = {
\"2 2 1 1\",
\". c #0000ff\",
\"..\",
\"..\"
};
";
        let image = decode(XPM, 24).expect("decode");
        assert_eq!(image.width(), 2);
        assert_eq!(first_pixel(&image), [0, 0, 0xff, 0xff]);
    }

    /// Needs a system sans-serif face for the glyph; without one crcbl
    /// refuses the text by name.
    #[test]
    fn svg_text_is_drawn() {
        let text = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><text x="0" y="10" font-family="sans-serif" font-size="14" fill="#0000ff">W</text></svg>"##;
        let image = decode(text, 24).expect("decode");
        assert!(
            image.pixels().as_chunks::<4>().0.iter().any(|p| p[3] > 0),
            "the glyph must cover some pixel"
        );
    }

    #[test]
    fn a_new_size_decodes_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("icon.svg");
        std::fs::write(&path, RED_SQUARE).unwrap();
        let mut cache = IconCache::new(&[]);
        assert_eq!(cache.image(&path, 24).unwrap().width(), 24);
        assert_eq!(cache.image(&path, 48).unwrap().width(), 48);
    }

    #[test]
    fn generic_fallback_names_starts_with_application_x_executable() {
        assert_eq!(GENERIC_FALLBACK_NAMES[0], "application-x-executable");
    }

    #[test]
    #[ignore = "requires system icon theme; run with --ignored on a dev machine"]
    fn name_lookup_returns_some_for_common_icon() {
        let mut cache = IconCache::new(&[]);
        // "utilities-terminal" is present in virtually every hicolor theme.
        assert!(cache.resolve(Some("utilities-terminal"), 24, 1).is_some());
    }

    /// The environment `with_flatpak_roots` and `search_path_from` read, from
    /// `vars` pairs rather than the process environment.
    #[cfg(unix)]
    fn vars<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    #[cfg(unix)]
    fn user_root_count_counts_the_user_data_home_and_dot_icons() {
        // $XDG_DATA_HOME and ~/.icons.
        assert_eq!(
            user_root_count(vars(&[
                ("HOME", "/home/u"),
                ("XDG_DATA_HOME", "/home/u/.local/share"),
            ])),
            2
        );
        // The data home defaults to ~/.local/share when $XDG_DATA_HOME is unset.
        assert_eq!(user_root_count(vars(&[("HOME", "/home/u")])), 2);
        // No $HOME: only the explicitly-set data home contributes.
        assert_eq!(user_root_count(vars(&[("XDG_DATA_HOME", "/data")])), 1);
        assert_eq!(user_root_count(vars(&[])), 0);
    }

    #[test]
    #[cfg(unix)]
    fn user_root_count_treats_empty_values_as_unset() {
        // The Base Directory specification, as crcbl-image reads it: an empty
        // value is unset, so the data home falls back to ~/.local/share.
        assert_eq!(
            user_root_count(vars(&[("HOME", "/home/u"), ("XDG_DATA_HOME", "")])),
            2
        );
        assert_eq!(user_root_count(vars(&[("HOME", "")])), 0);
        assert_eq!(user_root_count(vars(&[("XDG_DATA_HOME", "")])), 0);
    }

    #[test]
    #[cfg(unix)]
    fn flatpak_roots_sit_between_the_user_and_data_dir_roots() {
        let search = SearchPath {
            theme_roots: [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/usr/local/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
            .to_vec(),
            bare_roots: Vec::new(),
        };
        let search = with_flatpak_roots(
            search,
            [PathBuf::from(
                "/home/u/.local/share/flatpak/exports/share/icons",
            )],
            vars(&[("HOME", "/home/u")]),
        );
        assert_eq!(
            search.theme_roots,
            [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/home/u/.local/share/flatpak/exports/share/icons",
                "/usr/local/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    #[cfg(unix)]
    fn flatpak_roots_go_before_the_first_data_dir_root() {
        let search = SearchPath {
            theme_roots: [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/opt/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
            .to_vec(),
            bare_roots: Vec::new(),
        };
        let search = with_flatpak_roots(
            search,
            [PathBuf::from("/flatpak/exports/share/icons")],
            vars(&[
                ("HOME", "/home/u"),
                ("XDG_DATA_DIRS", "/opt/share:/usr/share"),
            ]),
        );
        assert_eq!(
            search.theme_roots,
            [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/flatpak/exports/share/icons",
                "/opt/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    #[cfg(unix)]
    fn flatpak_roots_already_in_xdg_data_dirs_are_not_duplicated() {
        // The login-shell environment: flatpak's profile script prepends the
        // exports to $XDG_DATA_DIRS, so the search path already holds them.
        let search = SearchPath {
            theme_roots: [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/home/u/.local/share/flatpak/exports/share/icons",
                "/var/lib/flatpak/exports/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
            .to_vec(),
            bare_roots: Vec::new(),
        };
        let flatpak_roots = [
            "/home/u/.local/share/flatpak/exports/share/icons",
            "/var/lib/flatpak/exports/share/icons",
        ]
        .map(PathBuf::from);
        let search = with_flatpak_roots(
            search,
            flatpak_roots.clone(),
            vars(&[
                ("HOME", "/home/u"),
                ("XDG_DATA_HOME", "/home/u/.local/share"),
                (
                    "XDG_DATA_DIRS",
                    "/home/u/.local/share/flatpak/exports/share:\
                     /var/lib/flatpak/exports/share:/usr/share",
                ),
            ]),
        );
        assert_eq!(
            search.theme_roots,
            [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/home/u/.local/share/flatpak/exports/share/icons",
                "/var/lib/flatpak/exports/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
        );
        for root in &flatpak_roots {
            assert_eq!(
                search
                    .theme_roots
                    .iter()
                    .filter(|held| *held == root)
                    .count(),
                1,
                "{root:?} must be searched once"
            );
        }
    }

    /// The search path below is the four-root shape `SearchPath::from_variables`
    /// (crcbl-image 0.22.0) derives for `HOME=/home/u`,
    /// `XDG_DATA_HOME=/home/u/.local/share` and `XDG_DATA_DIRS` repeating that
    /// data home: `$XDG_DATA_HOME/icons`, `~/.icons`, the repeated user root,
    /// then `/usr/share/icons`. It is spelled out because that derivation is
    /// private to the crate: `with_flatpak_roots` reads only `HOME` and
    /// `XDG_DATA_HOME`, so the fixture supplies the search path the real
    /// derivation would produce.
    #[test]
    #[cfg(unix)]
    fn a_repeated_user_data_dir_does_not_move_flatpak_roots_ahead_of_the_user_root() {
        let search = SearchPath {
            theme_roots: [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/home/u/.local/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
            .to_vec(),
            bare_roots: Vec::new(),
        };
        let search = with_flatpak_roots(
            search,
            [
                PathBuf::from("/home/u/.local/share/flatpak/exports/share/icons"),
                PathBuf::from("/var/lib/flatpak/exports/share/icons"),
            ],
            vars(&[
                ("HOME", "/home/u"),
                ("XDG_DATA_HOME", "/home/u/.local/share"),
                ("XDG_DATA_DIRS", "/home/u/.local/share:/usr/share"),
            ]),
        );
        // The boundary is the two user roots, not the first root matching the
        // user's data home: the repeated root must end up after the flatpak
        // roots and collapse into the user root already there.
        assert_eq!(
            search.theme_roots,
            [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/home/u/.local/share/flatpak/exports/share/icons",
                "/var/lib/flatpak/exports/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
        );
    }

    /// The mirror of the test above: here the repeated data-home root comes
    /// after a data-dir root, so a boundary found by matching the *last* root
    /// equal to `$XDG_DATA_HOME/icons` would put the flatpak roots past
    /// `/usr/share/icons`. The boundary is the two user roots either way.
    #[test]
    #[cfg(unix)]
    fn a_repeated_user_data_dir_after_a_data_dir_root_keeps_the_flatpak_roots_in_place() {
        let search = SearchPath {
            theme_roots: [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/usr/share/icons",
                "/home/u/.local/share/icons",
            ]
            .map(PathBuf::from)
            .to_vec(),
            bare_roots: Vec::new(),
        };
        let search = with_flatpak_roots(
            search,
            [
                PathBuf::from("/home/u/.local/share/flatpak/exports/share/icons"),
                PathBuf::from("/var/lib/flatpak/exports/share/icons"),
            ],
            vars(&[
                ("HOME", "/home/u"),
                ("XDG_DATA_HOME", "/home/u/.local/share"),
                ("XDG_DATA_DIRS", "/usr/share:/home/u/.local/share"),
            ]),
        );
        assert_eq!(
            search.theme_roots,
            [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/home/u/.local/share/flatpak/exports/share/icons",
                "/var/lib/flatpak/exports/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from),
            "the flatpak roots must sit after the two user roots, not after a \
             later repeat of the data home"
        );
    }

    #[test]
    #[cfg(unix)]
    fn search_path_from_splices_the_flatpak_roots_into_the_environment_path() {
        let vars = |name: &str| match name {
            "HOME" => Some(OsString::from("/home/u")),
            "XDG_DATA_HOME" => Some(OsString::from("/home/u/.local/share")),
            "XDG_DATA_DIRS" => Some(OsString::from("/usr/local/share:/usr/share")),
            _ => None,
        };
        // What `SearchPath::from_variables` derives from those values.
        let search = SearchPath {
            theme_roots: [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/usr/local/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from)
            .to_vec(),
            bare_roots: vec![PathBuf::from("/usr/share/pixmaps")],
        };
        let search = search_path_from(search, vars);
        assert_eq!(
            search.theme_roots,
            [
                "/home/u/.local/share/icons",
                "/home/u/.icons",
                "/home/u/.local/share/flatpak/exports/share/icons",
                "/var/lib/flatpak/exports/share/icons",
                "/usr/local/share/icons",
                "/usr/share/icons",
            ]
            .map(PathBuf::from),
            "both flatpak roots must sit between the user and data-dir roots"
        );
        assert_eq!(search.bare_roots, [PathBuf::from("/usr/share/pixmaps")]);
    }

    #[test]
    #[cfg(unix)]
    fn an_icon_exported_by_flatpak_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let share = dir.path().join("exports/share");
        let hicolor = share.join("icons/hicolor");
        std::fs::create_dir_all(hicolor.join("128x128/apps")).unwrap();
        std::fs::write(
            hicolor.join("index.theme"),
            "[Icon Theme]\nDirectories=128x128/apps\n\n[128x128/apps]\nSize=128\nType=Fixed\n",
        )
        .unwrap();
        let icon = hicolor.join("128x128/apps/dev.goats.xivlauncher.png");
        // The lookup indexes directory listings; the contents are never read.
        std::fs::write(&icon, b"").unwrap();

        let mut themes = IconThemes::new(
            with_flatpak_roots(SearchPath::default(), [share.join("icons")], vars(&[])),
            "hicolor",
            MISS_RELOOKUP,
        );
        assert_eq!(
            themes.lookup("dev.goats.xivlauncher", 128, 1),
            Some(icon),
            "the flatpak root must supply the icon"
        );

        // Negative control: without the flatpak root the same lookup misses.
        let mut without = IconThemes::new(SearchPath::default(), "hicolor", MISS_RELOOKUP);
        assert_eq!(without.lookup("dev.goats.xivlauncher", 128, 1), None);
    }
}
