//! App wiring — turns CLI + config into a running picker window.

use std::sync::{
    Arc,
    mpsc,
};
use std::time::Instant;

use crate::cli::{
    Cli,
    ModeKind,
};
use crate::config::Config;
use crate::modes;
use crate::picker::app_state::{
    AppState,
    AppStateOptions,
};
use crate::picker::session::Session;
use crate::picker::state::PickerState;
use crate::ui::run::{
    Content,
    MESSAGE_HEIGHT,
    WindowSpec,
};
use crate::ui::view::{
    VISIBLE_ROWS,
    password_window_height,
    window_height,
};
use anyhow::Result;

/// The window width when `--width` doesn't set one.
const DEFAULT_WIDTH: u32 = 720;

struct CollectedEntries {
    entries: Vec<Arc<modes::Entry>>,
    pending: Option<mpsc::Receiver<modes::dmenu::LoadedEntries>>,
    redraws: Option<mpsc::Receiver<()>>,
}

pub fn run(mut cli: Cli, startup_started: Instant) -> Result<()> {
    let phase_started = Instant::now();
    let cfg = Config::load(cli.config.as_deref())?;
    tracing::debug!(
        phase_us = phase_started.elapsed().as_micros(),
        elapsed_us = startup_started.elapsed().as_micros(),
        "startup config loaded"
    );
    tracing::debug!(?cfg, "config loaded");

    // ── Message modal path ─────────────────────────────────────────────────
    // When --message is given we skip all picker logic and render a simple
    // non-interactive overlay. Esc dismisses it.
    if let Some(msg) = cli.message.take() {
        return crate::ui::run::run(
            window_spec(cli.width, MESSAGE_HEIGHT, &cfg),
            Content::Message(msg),
            startup_started,
        );
    }

    // ── Normal picker path ─────────────────────────────────────────────────

    let chosen_mode = cli.chosen_mode();
    tracing::info!(?chosen_mode, "pikr starting");

    // Asking the system for calc's separators switches the C locale on unix,
    // which is not thread-safe, so it runs at startup before any thread starts
    // (before `--loading` reads stdin and before `mode.collect` starts calc's
    // exchange-rate refresh) — unconditionally so switching to `:calc` later
    // still has the locale and `[calc]` config separators.
    let calc_separators =
        crate::modes::calc::separators(cfg.calc.decimal_separator, cfg.calc.thousands_separator);

    let loading = cli.loading.take();
    let collected = collect_entries(
        chosen_mode,
        loading.as_deref(),
        cli.bare_prompt(),
        startup_started,
    )?;
    let width = cli.width;
    let app = build_app_state(cli, &cfg, chosen_mode, collected.entries, calc_separators);
    let (height, content) = picker_content(
        app,
        loading,
        collected.pending,
        collected.redraws,
        startup_started,
    );

    crate::ui::run::run(window_spec(width, height, &cfg), content, startup_started)
}

fn collect_entries(
    chosen_mode: ModeKind,
    loading: Option<&str>,
    bare_prompt: bool,
    startup_started: Instant,
) -> Result<CollectedEntries> {
    let mut mode = modes::build(chosen_mode);

    let phase_started = Instant::now();
    // --loading: open now, read stdin on a thread; rows arrive later.
    let pending = match (loading, chosen_mode) {
        // `Cli::validate` refuses --loading with -P.
        (Some(_), ModeKind::Dmenu) => Some(modes::dmenu::read_stdin_in_background()?),
        _ => None,
    };
    // -P and --lines 0 are bare prompts: no rows, and stdin is left unread.
    let entries: Vec<Arc<modes::Entry>> = if pending.is_some() || bare_prompt {
        Vec::new()
    } else {
        mode.collect()?.into_iter().map(Arc::new).collect()
    };
    let redraws = mode.redraws();
    tracing::debug!(
        phase_us = phase_started.elapsed().as_micros(),
        elapsed_us = startup_started.elapsed().as_micros(),
        count = entries.len(),
        "startup entries collected"
    );

    Ok(CollectedEntries {
        entries,
        pending,
        redraws,
    })
}

fn build_app_state(
    cli: Cli,
    cfg: &Config,
    chosen_mode: ModeKind,
    entries: Vec<Arc<modes::Entry>>,
    calc_separators: modes::calc::Separators,
) -> AppState {
    // --filter: pre-fill the query and position the cursor at the end before
    // the first rerank.
    let (query, query_cursor) = match cli.filter {
        Some(text) => {
            let cursor = text.chars().count();
            (text, cursor)
        }
        None => (String::new(), 0),
    };
    let picker = PickerState {
        query,
        query_cursor,
        vim_mode: cli.vim_mode,
        ..PickerState::default()
    };

    let calc_rates = if chosen_mode == ModeKind::Calc {
        crate::modes::calc::load_rates()
    } else {
        crate::modes::calc::Rates::default()
    };

    AppState::new(
        chosen_mode,
        entries,
        AppStateOptions {
            picker,
            prompt: cli.prompt.unwrap_or_default(),
            max_results: cfg.max_results,
            case_sensitive: cfg.case_sensitive,
            password: cli.password,
            rows: cli.lines.unwrap_or(VISIBLE_ROWS),
            usage: crate::picker::frecency::Usage::load(),
            history: crate::picker::history::History::load(),
            calc_separators,
            calc_rates,
            kb_custom: cli.kb_custom,
        },
    )
}

fn picker_content(
    app: AppState,
    loading: Option<String>,
    pending: Option<mpsc::Receiver<modes::dmenu::LoadedEntries>>,
    redraws: Option<mpsc::Receiver<()>>,
    startup_started: Instant,
) -> (f64, Content) {
    let height = if app.password {
        password_window_height()
    } else {
        window_height(app.rows)
    };
    let loading = pending.as_ref().and(loading);
    let session = Session::new(app, loading);
    tracing::debug!(
        elapsed_us = startup_started.elapsed().as_micros(),
        "startup state ranked"
    );
    (
        height,
        Content::Picker {
            session: Box::new(session),
            pending,
            redraws,
        },
    )
}

fn window_spec(width: Option<u32>, height: f64, cfg: &Config) -> WindowSpec {
    WindowSpec {
        width: f64::from(width.unwrap_or(DEFAULT_WIDTH)),
        height,
        stylesheet: crate::ui::theme_css::stylesheet_source(&cfg.theme),
        font_family: cfg.theme.font.clone(),
        font_size: cfg.theme.font_size,
        icon_theme: cfg.theme.icon_theme.clone(),
    }
}
