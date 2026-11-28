//! Every option is `Option<T>` so "not passed" differs from "passed the
//! default"; `Config::resolve` merges them with the file and the defaults.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::config::{ColorSource, Sweep};
use crate::lyrics::Provider;
use crate::render::Case;
use crate::update::Version;

#[derive(Parser, Debug, Default)]
#[command(
    name = "lyrics",
    version,
    about = "Giant block lyrics in your terminal, synced to whatever is playing"
)]
pub struct Cli {
    /// Path to a config file (default: $XDG_CONFIG_HOME/terminal-lyrics/config.toml)
    #[arg(long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// MPRIS player to follow, e.g. `spotify`. Default: first player found.
    #[arg(long, value_name = "NAME")]
    pub player: Option<String>,

    /// Font used for the big letters.
    #[arg(long, value_name = "NAME")]
    pub font: Option<String>,

    /// Letter case: `upper` or `lower` (the default).
    #[arg(long, value_name = "CASE", value_parser = parse_case)]
    pub case: Option<Case>,

    /// Shift lyrics in milliseconds; positive shows them later.
    #[arg(long, value_name = "MS", allow_negative_numbers = true)]
    pub offset_ms: Option<i64>,

    /// Look for `Artist - Title.lrc` here before querying the network.
    #[arg(long, value_name = "DIR")]
    pub lrc_dir: Option<PathBuf>,

    /// Disable every network lookup and use only `--lrc-dir` and the cache.
    #[arg(long)]
    pub no_network: bool,

    /// Lyrics providers to consult, in priority order, comma-separated.
    /// Valid names: lrcred, betterlyrics, unison, lyricsplus, netease, deezer,
    /// lrclib, youtubemusic, kugou.
    #[arg(long, value_name = "LIST", value_delimiter = ',', value_parser = parse_provider)]
    pub providers: Option<Vec<Provider>>,

    /// Where the accent colour comes from: `terminal` (the default, which
    /// follows your terminal's own scheme), `pywal`, `fixed:#rrggbb`, or
    /// `file:PATH` to read any pywal-shaped palette.
    #[arg(long, value_name = "SOURCE", value_parser = parse_color_source)]
    pub color_source: Option<ColorSource>,

    /// Draw background vocals and the status lines in this `#rrggbb` colour,
    /// instead of the lyric colour made faint by the terminal.
    #[arg(long, value_name = "#RRGGBB", value_parser = parse_hex)]
    pub dim_color: Option<[u8; 3]>,

    /// Always highlight words as they are sung, even when the timings are
    /// interpolated or a single word is on screen. By default the highlight
    /// appears only for whole lines of lyrics that carry real per-word
    /// timestamps.
    #[arg(long, overrides_with = "no_sweep")]
    pub sweep: bool,

    /// Never highlight words; show each line in one colour.
    #[arg(long, overrides_with = "sweep")]
    pub no_sweep: bool,

    /// Show one word at a time when the lyrics carry real word timings.
    /// This is the default; `--whole-lines` turns it off.
    #[arg(long, overrides_with = "whole_lines")]
    pub word_by_word: bool,

    /// Always show the full lyric line, even when word timings are available.
    #[arg(long, overrides_with = "word_by_word")]
    pub whole_lines: bool,

    /// Stack a second voice above the line when two are singing at once — a
    /// background vocal, or the other half of a duet. This is the default;
    /// `--single-voice` turns it off.
    #[arg(long, overrides_with = "single_voice")]
    pub overlapping_voices: bool,

    /// Never stack; show one lyric line at a time.
    #[arg(long, overrides_with = "overlapping_voices")]
    pub single_voice: bool,

    /// Draw spectrum bars from `cava` under the lyrics, reaching halfway up
    /// from the status line. Needs cava installed.
    #[arg(long, overrides_with = "no_visualizer")]
    pub visualizer: bool,

    /// No spectrum bars. This is the default.
    #[arg(long, overrides_with = "visualizer")]
    pub no_visualizer: bool,

    /// Name the lyrics source in the bottom-left corner. This is the
    /// default; `--hide-source` turns it off.
    #[arg(long, overrides_with = "hide_source")]
    pub show_source: bool,

    /// Leave the bottom-left corner empty, except for the brief message after
    /// a keypress.
    #[arg(long, overrides_with = "show_source")]
    pub hide_source: bool,

    /// Name the song in the bottom-right corner. This is the default;
    /// `--hide-title` turns it off.
    #[arg(long, overrides_with = "hide_title")]
    pub show_title: bool,

    /// Leave the bottom-right corner empty.
    #[arg(long, overrides_with = "show_title")]
    pub hide_title: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Command {
    /// Print the resolved player, track and lyrics source, then exit.
    Status,
    /// Fetch lyrics for one track and print the LRC to stdout.
    Fetch {
        #[arg(long)]
        artist: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        album: Option<String>,
        /// Track length in seconds; greatly improves match accuracy.
        #[arg(long)]
        duration: Option<f64>,
        /// Print the provider's answer as JSON instead of LRC.
        #[arg(long)]
        json: bool,
    },
    /// Print the paths this build reads and writes.
    Paths,
    /// Replace this binary with the latest release, or with VERSION.
    Update {
        #[arg(value_name = "VERSION")]
        version: Option<Version>,
    },
}

/// Shared with the config file, so a typo gets the same message in both.
fn parse_provider(raw: &str) -> Result<Provider, String> {
    raw.parse()
}

fn parse_case(raw: &str) -> Result<Case, String> {
    raw.parse()
}

fn parse_color_source(raw: &str) -> Result<ColorSource, String> {
    raw.parse()
}

fn parse_hex(raw: &str) -> Result<[u8; 3], String> {
    crate::config::parse_hex(raw)
}

impl Cli {
    /// `--word-by-word` / `--whole-lines` as an override, or `None` to defer
    /// to the config file and then the default.
    pub fn word_by_word_choice(&self) -> Option<bool> {
        match (self.word_by_word, self.whole_lines) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }

    /// `--overlapping-voices` / `--single-voice` as an override, or `None` to
    /// defer to the config file and then the default.
    pub fn overlapping_voices_choice(&self) -> Option<bool> {
        match (self.overlapping_voices, self.single_voice) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }

    /// `--visualizer` / `--no-visualizer` as an override, or `None` to defer
    /// to the config file and then the default.
    pub fn visualizer_choice(&self) -> Option<bool> {
        match (self.visualizer, self.no_visualizer) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }

    /// `--show-source` / `--hide-source` as an override, or `None` to defer
    /// to the config file and then the default.
    pub fn show_source_choice(&self) -> Option<bool> {
        match (self.show_source, self.hide_source) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }

    /// `--show-title` / `--hide-title` as an override, or `None` to defer to
    /// the config file and then the default.
    pub fn show_title_choice(&self) -> Option<bool> {
        match (self.show_title, self.hide_title) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }

    /// `--sweep` / `--no-sweep` as an override, or `None` to defer to the
    /// config file and then the default.
    pub fn sweep_choice(&self) -> Option<Sweep> {
        match (self.sweep, self.no_sweep) {
            (true, false) => Some(Sweep::Always),
            (false, true) => Some(Sweep::Never),
            _ => None,
        }
    }
}
