//! System and fallback font loading for the picker.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

use crcbl_ui::font::Font;

use crate::ui::font_lookup::{
    self,
    Lookup,
};

/// The system fonts the picker draws in: the theme's face read and parsed
/// now, the fallbacks only once a glyph needs one.
pub(super) struct Fonts {
    /// The face the theme names, or the system's sans-serif when the theme's
    /// family is not installed.
    pub(super) theme: anyhow::Result<Font>,
    /// The system's fallbacks for the theme's family, in order, for the chars
    /// its face has no glyph for: emoji, CJK, symbols.
    pub(super) fallbacks: Vec<Font>,
}

/// Sends the fonts to `ready`, from the lookup kept at `kept` when there is
/// one and its theme face still reads, else from asking the system. Then,
/// when it answered from the kept lookup, asks the system anyway and keeps
/// the answer if it changed, for the next launch.
pub(super) fn load_fonts(family: &str, kept: Option<PathBuf>, ready: &mpsc::Sender<Fonts>) {
    let started = Instant::now();
    let saved = kept
        .as_deref()
        .and_then(|path| font_lookup::load(path, family));
    let theme = saved.as_ref().map(|saved| {
        Font::from_system(&saved.theme).inspect_err(|e| {
            tracing::debug!(path = %saved.theme.path.display(), "kept theme face unreadable: {e}");
        })
    });
    let (fonts, saved) = match (saved, theme) {
        (Some(saved), Some(Ok(theme))) => (fonts_of(Ok(theme), &saved), Some(saved)),
        _ => match font_lookup::find(family) {
            Ok(found) => {
                let theme = Font::from_system(&found.theme).map_err(anyhow::Error::from);
                let fonts = fonts_of(theme, &found);
                if fonts.theme.is_ok()
                    && let Some(path) = &kept
                {
                    font_lookup::save(path, family, &found);
                }
                (fonts, None)
            }
            Err(e) => (
                Fonts {
                    theme: Err(e),
                    fallbacks: Vec::new(),
                },
                None,
            ),
        },
    };
    tracing::debug!(
        elapsed_us = started.elapsed().as_micros(),
        fallbacks = fonts.fallbacks.len(),
        kept = saved.is_some(),
        "startup fonts loaded"
    );
    // A closed channel means the window gave up waiting; nothing is lost.
    let _ = ready.send(fonts);
    if let (Some(saved), Some(path)) = (saved, kept)
        && let Ok(found) = font_lookup::find(family)
        && found != saved
    {
        font_lookup::save(&path, family, &found);
    }
}

/// `lookup`'s fallbacks, each read once a glyph needs it, beside `theme`.
fn fonts_of(theme: anyhow::Result<Font>, lookup: &Lookup) -> Fonts {
    Fonts {
        theme,
        fallbacks: lookup
            .fallbacks
            .iter()
            .cloned()
            .map(Font::from_system_lazy)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A launch reads no fallback face for text its theme face draws, and
    /// for a char it lacks only the faces up to the first that has it. Needs
    /// a system font with CJK glyphs; CI installs one on Linux.
    #[test]
    fn fallback_faces_are_read_only_when_a_glyph_needs_one() {
        use crcbl_ui::font::fallback::cluster_face;

        let (ready, fonts) = mpsc::channel();
        load_fonts("sans-serif", None, &ready);
        let fonts = fonts.recv().unwrap();
        let font = fonts
            .theme
            .expect("a sans-serif font")
            .with_fallback(&fonts.fallbacks);
        let read = |font: &Font| font.fallback().iter().filter(|f| f.is_loaded()).count();
        assert!(!font.fallback().is_empty(), "no system fallback fonts");
        assert_eq!(read(&font), 0, "a fallback face was read before any text");

        assert_eq!(cluster_face(&font, "a"), 0);
        assert_eq!(read(&font), 0, "Latin text read a fallback face");

        let face = cluster_face(&font, "日");
        assert_ne!(face, 0, "no fallback face draws 日");
        assert!(font.face(face).is_loaded());
        let after = &font.fallback()[usize::from(face)..];
        assert!(
            after.iter().all(|f| !f.is_loaded()),
            "a face after the one that draws 日 was read"
        );
    }

    fn fonts_from(kept: &std::path::Path) -> Fonts {
        let (ready, fonts) = mpsc::channel();
        load_fonts("sans-serif", Some(kept.to_owned()), &ready);
        fonts.recv().unwrap()
    }

    fn gone(dir: &std::path::Path) -> crcbl_ui::font::system::crcbl_font::FontMatch {
        crcbl_ui::font::system::crcbl_font::FontMatch {
            path: dir.join("gone.ttf"),
            index: 0,
            family: "Gone".to_owned(),
            weight: 400,
            style: Default::default(),
        }
    }

    /// A first launch keeps what the system found; a later one draws with
    /// the kept lookup, then keeps the system's answer when it changed.
    #[test]
    fn a_kept_font_lookup_is_used_then_refreshed() {
        let found = font_lookup::find("sans-serif").expect("a sans-serif font");
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("fonts.toml");

        assert!(fonts_from(&kept).theme.is_ok());
        assert_eq!(font_lookup::load(&kept, "sans-serif"), Some(found.clone()));

        let stale = Lookup {
            theme: found.theme.clone(),
            fallbacks: vec![gone(dir.path())],
        };
        font_lookup::save(&kept, "sans-serif", &stale);
        let fonts = fonts_from(&kept);
        assert!(fonts.theme.is_ok());
        assert_eq!(fonts.fallbacks.len(), 1, "the kept lookup was not used");
        assert_eq!(font_lookup::load(&kept, "sans-serif"), Some(found));
    }

    /// A kept theme face that no longer reads is passed over for the
    /// system's answer, which replaces it.
    #[test]
    fn a_kept_theme_face_that_is_gone_is_looked_up_again() {
        let found = font_lookup::find("sans-serif").expect("a sans-serif font");
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("fonts.toml");
        let stale = Lookup {
            theme: gone(dir.path()),
            fallbacks: Vec::new(),
        };
        font_lookup::save(&kept, "sans-serif", &stale);
        let fonts = fonts_from(&kept);
        assert!(fonts.theme.is_ok());
        assert_eq!(fonts.fallbacks.len(), found.fallbacks.len());
        assert_eq!(font_lookup::load(&kept, "sans-serif"), Some(found));
    }
}
