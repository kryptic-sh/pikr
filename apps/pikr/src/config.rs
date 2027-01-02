//! TOML config loader. In-memory defaults; never auto-writes a default file.

use anyhow::{
    Context,
    Result,
};
use serde::{
    Deserialize,
    Serialize,
};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub max_results: usize,
    pub case_sensitive: bool,
    pub theme: Theme,
    pub calc: CalcConfig,
}

/// `[calc]`: how calc mode reads and writes numbers. Each separator unset
/// follows the system's locale.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CalcConfig {
    /// `"."` or `","`.
    pub decimal_separator: Option<char>,
    /// Between groups of three digits, such as `","`, `"."`, `"'"` or `" "`.
    pub thousands_separator: Option<char>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub bg: String,
    pub fg: String,
    pub accent: String,
    pub muted: String,
    pub selected_bg: String,
    pub font: String,
    pub font_size: f32,
    /// The icon theme drun icons come from first. Unset, KDE's and then
    /// GTK's setting are used (`picker::icon_theme`).
    pub icon_theme: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_results: 256,
            case_sensitive: false,
            theme: Theme::default(),
            calc: CalcConfig::default(),
        }
    }
}

fn default_font() -> String {
    #[cfg(target_os = "windows")]
    {
        // Cascadia Mono ships with Windows 10 2004+, Windows 11.
        // Consolas is the legacy fallback for older Windows builds.
        // Both render the picker text legibly even without Nerd Font
        // glyphs; the Scoop manifest depends on nerd-fonts/Hack-NF for
        // users who want the full glyph coverage.
        "Cascadia Mono".into()
    }
    #[cfg(not(target_os = "windows"))]
    {
        "Hack Nerd Font Mono".into()
    }
}

impl Default for Theme {
    fn default() -> Self {
        // Tokyonight-night palette to match the user's rofi reference.
        Self {
            bg: "#292E42".into(),
            fg: "#C0CAF5".into(),
            accent: "#21D1D3".into(),
            muted: "#979FC2".into(),
            selected_bg: "#3E4153".into(),
            font: default_font(),
            font_size: 14.0,
            icon_theme: None,
        }
    }
}

impl Config {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let path = match path {
            Some(p) => p.to_path_buf(),
            None => match default_path() {
                Some(p) => p,
                None => return Ok(Self::default()),
            },
        };
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("read config {}", path.display()))?;
        let cfg: Self =
            toml::from_str(&text).with_context(|| format!("parse config {}", path.display()))?;
        Self::validate(cfg).map_err(|e| anyhow::anyhow!("config {}: {e}", path.display()))
    }

    /// The checks every parsed config goes through, whichever loader read it.
    fn validate(mut cfg: Self) -> Result<Self> {
        // TOML accepts `font_size = nan` / `= inf`; a non-finite value would
        // flow into every layout / text-measurement call unverified, so
        // reject it back to the default.
        if !cfg.theme.font_size.is_finite() {
            tracing::warn!(
                font_size = cfg.theme.font_size,
                "non-finite font_size in config — falling back to the default"
            );
            cfg.theme.font_size = Self::default().theme.font_size;
        }
        crate::modes::calc::validate_separators(
            cfg.calc.decimal_separator,
            cfg.calc.thousands_separator,
        )?;
        Ok(cfg)
    }
}

impl std::str::FromStr for Config {
    type Err = anyhow::Error;

    /// Parse a config document. The file loader's in-memory half: no
    /// filesystem, no environment.
    fn from_str(text: &str) -> Result<Self> {
        let cfg: Self = toml::from_str(text)?;
        Self::validate(cfg)
    }
}

/// The config file read when `--config` is not given:
/// `$XDG_CONFIG_HOME/pikr/config.toml` on unix (macOS included), and
/// `%APPDATA%\pikr\config.toml` on Windows. `None` when the platform has no
/// config directory.
fn default_path() -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        xdg::BaseDirectories::with_prefix("pikr")
            .place_config_file("config.toml")
            .ok()
    }
    #[cfg(not(unix))]
    {
        dirs::config_dir().map(|dir| dir.join("pikr").join("config.toml"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every shipped platform must have a config location; a `None` here
    /// silently ignores the user's config file.
    #[test]
    fn default_path_resolves_under_a_pikr_dir() {
        let path = default_path().expect("config dir must resolve");
        assert!(path.is_absolute(), "got {}", path.display());
        assert!(path.ends_with("pikr/config.toml"), "got {}", path.display());
    }

    fn load_with(config_toml: &str) -> Config {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, config_toml).unwrap();
        Config::load(Some(&path)).unwrap()
    }

    /// The fuzz targets' seam: text in, parsed config out, no file involved.
    #[test]
    fn from_str_parses_text_without_a_file() {
        let cfg: Config = "[calc]\ndecimal_separator = \",\"\n".parse().unwrap();
        assert_eq!(cfg.calc.decimal_separator, Some(','));
        assert_eq!(cfg.max_results, 256);

        assert!("not toml [".parse::<Config>().is_err());
        let err = "[calc]
decimal_separator = \",\"
thousands_separator = \",\"
"
        .parse::<Config>()
        .unwrap_err();
        assert!(err.to_string().contains("both"), "got: {err}");
    }

    /// The file loader names the path it could not parse; the fuzz seam has no
    /// path to report, so the wording lives here.
    #[test]
    fn load_reports_parse_config_with_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "not toml [").unwrap();
        let err = Config::load(Some(&path)).unwrap_err();
        let rendered = format!("{err:#}");
        assert!(
            rendered.contains(&format!("parse config {}", path.display())),
            "got: {rendered}"
        );
    }

    #[test]
    fn calc_separators_load_and_bad_ones_are_refused() {
        let cfg = load_with(
            "[calc]
decimal_separator = \",\"
thousands_separator = \".\"
",
        );
        assert_eq!(cfg.calc.decimal_separator, Some(','));
        assert_eq!(cfg.calc.thousands_separator, Some('.'));
        assert_eq!(load_with("").calc.decimal_separator, None);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "[calc]
decimal_separator = \",\"
thousands_separator = \",\"
",
        )
        .unwrap();
        let err = Config::load(Some(&path)).unwrap_err();
        assert!(err.to_string().contains("both"), "got: {err}");
    }

    #[test]
    fn non_finite_font_size_falls_back_to_default() {
        // TOML parses `nan` / `inf` as floats; a non-finite font_size would
        // flow into every layout call — it must be rejected back to 14.0.
        for bad in ["nan", "inf", "-inf"] {
            let cfg = load_with(&format!("[theme]\nfont_size = {bad}\n"));
            assert_eq!(cfg.theme.font_size, 14.0, "font_size = {bad}");
        }
    }

    #[test]
    fn finite_font_size_respected() {
        let cfg = load_with("[theme]\nfont_size = 18.5\n");
        assert_eq!(cfg.theme.font_size, 18.5);
    }

    #[test]
    fn missing_config_returns_defaults() {
        let cfg = Config::load(Some(std::path::Path::new(
            "/tmp/definitely-not-a-pikr-config.toml",
        )))
        .unwrap();
        assert_eq!(cfg.theme.font_size, 14.0);
        assert_eq!(cfg.max_results, 256);
    }
}
