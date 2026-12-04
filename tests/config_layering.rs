//! Defaults < config file < flags, field by field, so a flag that is parsed but
//! not wired up fails here rather than in someone's terminal.

use std::path::PathBuf;

use clap::Parser;
use terminal_lyrics::cli::Cli;
use terminal_lyrics::config::{ColorSource, Config, ConfigFile, Dimmed, LineStyle};
use terminal_lyrics::lyrics::Provider;
use terminal_lyrics::render::Case;

fn from_args(args: &[&str]) -> Cli {
    let mut full = vec!["lyrics"];
    full.extend_from_slice(args);
    Cli::try_parse_from(full).expect("args should parse")
}

fn resolve(file_toml: &str, args: &[&str]) -> Config {
    let file = ConfigFile::parse(file_toml).expect("fixture toml should parse");
    Config::resolve(file, &from_args(args))
}

const FULL_FILE: &str = r##"
player = "file-player"
font = "file-font"
case = "upper"
offset_ms = 111
lrc_dir = "/file/lrc"
network = false
line_style = "brighten"
color_source = "fixed:#ff6600"
dim_color = "#8888aa"
dimmed = ["background_vocals"]
word_by_word = false
overlapping_voices = false
visualizer = true
show_source = false
tick_ms = 77
resync_threshold_ms = 333
providers = ["kugou", "lrclib"]
"##;

#[test]
fn defaults_apply_with_no_file_and_no_flags() {
    let cfg = resolve("", &[]);
    assert_eq!(cfg, Config::default());
    assert_eq!(cfg.font, "block");
    assert_eq!(cfg.case, Case::Lower, "lowercase unless asked for capitals");
    assert_eq!(cfg.offset_ms, 0);
    assert!(cfg.network);
    assert_eq!(cfg.line_style, LineStyle::Highlight);
    assert_eq!(
        cfg.dimmed,
        [Dimmed::Visualizer, Dimmed::StatusBar],
        "background vocals are as bright as the line"
    );
    assert_eq!(
        cfg.color_source,
        ColorSource::Terminal,
        "the palette follows the terminal until told otherwise"
    );
    assert!(
        cfg.word_by_word,
        "word-timed lyrics show one word at a time"
    );
    assert!(
        cfg.overlapping_voices,
        "two voices at once are stacked, not hidden"
    );
    assert_eq!(
        cfg.providers,
        Provider::DEFAULT_ORDER.to_vec(),
        "all seven providers, in the documented order"
    );
}

#[test]
fn file_overrides_every_default() {
    let cfg = resolve(FULL_FILE, &[]);
    let d = Config::default();
    assert_eq!(cfg.player.as_deref(), Some("file-player"));
    assert_eq!(cfg.font, "file-font");
    assert_eq!(cfg.case, Case::Upper);
    assert_eq!(cfg.offset_ms, 111);
    assert_eq!(cfg.lrc_dir, Some(PathBuf::from("/file/lrc")));
    assert!(!cfg.network);
    assert_eq!(cfg.line_style, LineStyle::Brighten);
    assert_eq!(cfg.color_source, ColorSource::Fixed([0xff, 0x66, 0x00]));
    assert_eq!(cfg.dim_color, Some([0x88, 0x88, 0xaa]));
    assert_eq!(cfg.dimmed, [Dimmed::BackgroundVocals]);
    assert!(!cfg.word_by_word);
    assert!(!cfg.overlapping_voices);
    assert!(cfg.visualizer);
    assert!(!cfg.show_source);
    assert_eq!(cfg.tick_ms, 77);
    assert_eq!(cfg.resync_threshold_ms, 333);
    assert_eq!(cfg.providers, vec![Provider::KuGou, Provider::LrcLib]);
    // Nothing above silently matched the default and passed by luck.
    assert_ne!(cfg.font, d.font);
    assert_ne!(cfg.case, d.case);
    assert_ne!(cfg.tick_ms, d.tick_ms);
    assert_ne!(cfg.line_style, d.line_style);
    assert_ne!(cfg.color_source, d.color_source);
    assert_ne!(cfg.dim_color, d.dim_color);
    assert_ne!(cfg.dimmed, d.dimmed);
    assert_ne!(cfg.word_by_word, d.word_by_word);
    assert_ne!(cfg.overlapping_voices, d.overlapping_voices);
    assert_ne!(cfg.visualizer, d.visualizer);
    assert_ne!(cfg.show_source, d.show_source);
    assert_ne!(cfg.network, d.network);
    assert_ne!(cfg.providers, d.providers);
}

#[test]
fn flag_beats_file_for_the_provider_list() {
    let cfg = resolve(FULL_FILE, &["--providers", "lrclib,betterlyrics"]);
    assert_eq!(
        cfg.providers,
        vec![Provider::LrcLib, Provider::BetterLyrics]
    );
    // The list is an order, not a set: the flag's order is the one used.
    assert_ne!(
        cfg.providers,
        vec![Provider::BetterLyrics, Provider::LrcLib]
    );
}

#[test]
fn settings_for_removed_providers_still_load() {
    // A config written for the lrcmux era must not stop the program starting.
    let file = r#"
lyricsplus_url = "https://lp.file"
lrcmux_url = "https://mux.file"
lrcmux_sources = ["musixmatch", "ytmusic"]
"#;
    assert_eq!(resolve(file, &[]), Config::default());
}

#[test]
fn a_removed_provider_name_says_it_was_removed() {
    let err = ConfigFile::parse(r#"providers = ["lrcmux", "lrclib"]"#)
        .expect_err("a removed provider must not load silently");
    let full = format!("{err:#}");
    assert!(full.contains("removed"), "the message says why: {full}");
}

#[test]
fn an_unknown_provider_name_is_rejected_and_the_valid_ones_are_named() {
    // A typo'd provider would otherwise be indistinguishable from that
    // provider simply never having anything to offer.
    let err = ConfigFile::parse(r#"providers = ["lrclub"]"#)
        .expect_err("a misspelled provider must not load");
    // `{:#}` so the TOML parser's own message, which carries ours, is included
    // rather than just the context line wrapped around it.
    let full = format!("{err:#}");
    assert!(
        full.contains("lrclub"),
        "the message names the typo: {full}"
    );
    for valid in [
        "lrcred",
        "betterlyrics",
        "unison",
        "lyricsplus",
        "netease",
        "deezer",
        "kugou",
        "lrclib",
        "youtubemusic",
    ] {
        assert!(full.contains(valid), "the message names {valid}: {full}");
    }

    assert!(Cli::try_parse_from(["lyrics", "--providers", "lrclub"]).is_err());
}

#[test]
fn an_empty_provider_list_is_allowed_and_means_no_network_sources() {
    // Equivalent to --no-network for the lookup, but leaves the cache alone.
    let cfg = resolve("providers = []", &[]);
    assert!(cfg.providers.is_empty());
}

#[test]
fn flag_beats_file_for_player() {
    let cfg = resolve(FULL_FILE, &["--player", "flag-player"]);
    assert_eq!(cfg.player.as_deref(), Some("flag-player"));
}

#[test]
fn flag_beats_file_for_font() {
    let cfg = resolve(FULL_FILE, &["--font", "flag-font"]);
    assert_eq!(cfg.font, "flag-font");
}

#[test]
fn flag_beats_file_for_case() {
    assert_eq!(resolve(FULL_FILE, &["--case", "lower"]).case, Case::Lower);
    assert_eq!(
        resolve(FULL_FILE, &["--case", "original"]).case,
        Case::Original
    );
    assert_eq!(
        ConfigFile::parse("case = \"original\"").unwrap().case,
        Some(Case::Original)
    );
    assert!(Cli::try_parse_from(["lyrics", "--case", "title"]).is_err());
    assert!(ConfigFile::parse("case = \"title\"").is_err());
}

#[test]
fn flag_beats_file_for_offset_including_negatives_and_zero() {
    assert_eq!(resolve(FULL_FILE, &["--offset-ms", "-250"]).offset_ms, -250);
    // Zero is a real value, not "unset". An `or`-on-falsy merge would throw
    // this away and fall back to 111.
    assert_eq!(resolve(FULL_FILE, &["--offset-ms", "0"]).offset_ms, 0);
}

#[test]
fn flag_beats_file_for_lrc_dir() {
    let cfg = resolve(FULL_FILE, &["--lrc-dir", "/flag/lrc"]);
    assert_eq!(cfg.lrc_dir, Some(PathBuf::from("/flag/lrc")));
}

#[test]
fn no_network_flag_wins_and_its_absence_defers_to_the_file() {
    assert!(!resolve("network = true", &["--no-network"]).network);
    assert!(resolve("network = true", &[]).network);
    assert!(!resolve("network = false", &[]).network);
}

#[test]
fn the_line_style_flag_overrides_the_file() {
    let style = |file: &str, args: &[&str]| resolve(file, args).line_style;
    assert_eq!(
        style(r#"line_style = "plain""#, &["--line-style", "reveal"]),
        LineStyle::Reveal
    );
    assert_eq!(style(r#"line_style = "plain""#, &[]), LineStyle::Plain);
    assert_eq!(
        style("", &["--line-style", "Brighten"]),
        LineStyle::Brighten
    );
    assert!(Cli::try_parse_from(["lyrics", "--line-style", "sweep"]).is_err());
}

#[test]
fn an_unknown_line_style_is_rejected() {
    assert!(ConfigFile::parse(r#"line_style = "sweep""#).is_err());
    assert!(ConfigFile::parse("line_style = true").is_err());
}

#[test]
fn a_config_from_before_line_styles_still_loads() {
    // `h` used to save `sweep`, so it is in plenty of config files.
    for old in [r#"sweep = "auto""#, r#"sweep = "never""#, "sweep = true"] {
        assert_eq!(resolve(old, &[]), Config::default(), "{old}");
    }
}

#[test]
fn the_h_key_cycles_through_every_line_style() {
    let mut seen = vec![LineStyle::Highlight];
    while seen.len() < 5 {
        seen.push(seen.last().unwrap().next());
    }
    assert_eq!(
        seen,
        [
            LineStyle::Highlight,
            LineStyle::Reveal,
            LineStyle::Brighten,
            LineStyle::Plain,
            LineStyle::Highlight
        ]
    );
    for style in &seen {
        assert_eq!(style.label().parse(), Ok(*style));
    }
}

#[test]
fn nothing_or_an_unknown_element_can_be_dimmed() {
    assert!(resolve("dimmed = []", &[]).dimmed.is_empty());
    assert!(ConfigFile::parse(r#"dimmed = ["lyrics"]"#).is_err());
}

#[test]
fn word_by_word_flags_override_the_file() {
    assert!(resolve("word_by_word = false", &["--word-by-word"]).word_by_word);
    assert!(!resolve("word_by_word = true", &["--whole-lines"]).word_by_word);
    assert!(!resolve("word_by_word = false", &[]).word_by_word);
    // Last flag wins.
    assert!(!resolve("", &["--word-by-word", "--whole-lines"]).word_by_word);
    assert!(resolve("", &["--whole-lines", "--word-by-word"]).word_by_word);
}

#[test]
fn overlapping_voice_flags_override_the_file() {
    let on = |c: terminal_lyrics::config::Config| c.overlapping_voices;
    assert!(on(resolve(
        "overlapping_voices = false",
        &["--overlapping-voices"]
    )));
    assert!(!on(resolve(
        "overlapping_voices = true",
        &["--single-voice"]
    )));
    assert!(!on(resolve("overlapping_voices = false", &[])));
    // Last flag wins.
    assert!(!on(resolve(
        "",
        &["--overlapping-voices", "--single-voice"]
    )));
    assert!(on(resolve("", &["--single-voice", "--overlapping-voices"])));
}

#[test]
fn visualizer_flags_override_the_file() {
    assert!(!resolve("", &[]).visualizer, "the bars are opt-in");
    assert!(resolve("visualizer = true", &[]).visualizer);
    assert!(resolve("visualizer = false", &["--visualizer"]).visualizer);
    assert!(!resolve("visualizer = true", &["--no-visualizer"]).visualizer);
    assert!(!resolve("visualizer = false", &[]).visualizer);
    assert!(!resolve("", &["--visualizer", "--no-visualizer"]).visualizer);
}

#[test]
fn the_two_display_settings_are_independent() {
    let words = resolve("", &["--line-style", "reveal", "--word-by-word"]);
    assert_eq!(words.line_style, LineStyle::Reveal);
    assert!(words.word_by_word);

    let lines = resolve("", &["--line-style", "plain", "--whole-lines"]);
    assert_eq!(lines.line_style, LineStyle::Plain);
    assert!(!lines.word_by_word);
}

#[test]
fn out_of_range_file_values_are_clamped_not_obeyed() {
    let cfg = resolve("tick_ms = 0\nresync_threshold_ms = 999999", &[]);
    assert_eq!(cfg.tick_ms, 10);
    assert_eq!(cfg.resync_threshold_ms, 5000);
}

#[test]
fn unknown_config_keys_are_an_error_not_a_silent_no_op() {
    // A typo'd key must not look like it worked.
    assert!(ConfigFile::parse("fnot = \"block\"").is_err());
}

#[test]
fn a_partial_file_leaves_other_fields_at_their_defaults() {
    let cfg = resolve("font = \"compact\"", &[]);
    assert_eq!(cfg.font, "compact");
    assert_eq!(cfg.offset_ms, Config::default().offset_ms);
    assert_eq!(cfg.tick_ms, Config::default().tick_ms);
}

#[test]
fn flag_beats_file_for_the_colour_source() {
    assert_eq!(
        resolve(
            r#"color_source = "pywal""#,
            &["--color-source", "fixed:#00ff00"]
        )
        .color_source,
        ColorSource::Fixed([0x00, 0xff, 0x00])
    );
    // And with no flag the file still wins over the default.
    assert_eq!(
        resolve(r#"color_source = "pywal""#, &[]).color_source,
        ColorSource::Pywal
    );
}

#[test]
fn an_unknown_colour_source_is_rejected_by_the_config_file_too() {
    // The flag and the file share one parser, so a typo fails the same way in
    // both rather than being silently ignored in one of them.
    assert!(ConfigFile::parse(r#"color_source = "pywall""#).is_err());
    assert!(ConfigFile::parse(r#"color_source = "fixed:#zzz""#).is_err());
    assert!(ConfigFile::parse("color_source = 4").is_err());
}

#[test]
fn flag_beats_file_for_the_dim_colour() {
    let file = r##"dim_color = "#8888aa""##;
    assert_eq!(
        resolve(file, &["--dim-color", "#445566"]).dim_color,
        Some([0x44, 0x55, 0x66])
    );
    assert_eq!(resolve(file, &[]).dim_color, Some([0x88, 0x88, 0xaa]));
    assert_eq!(resolve("", &[]).dim_color, None, "faint by default");
}

#[test]
fn a_malformed_dim_colour_is_rejected_rather_than_never_drawn() {
    assert!(ConfigFile::parse(r#"dim_color = "grey""#).is_err());
    assert!(ConfigFile::parse(r##"dim_color = "#888""##).is_err());
    assert!(ConfigFile::parse("dim_color = 8").is_err());
}

#[test]
fn source_flags_override_the_file() {
    assert!(
        resolve("", &[]).show_source,
        "the source is named by default"
    );
    assert!(!resolve("show_source = false", &[]).show_source);
    assert!(resolve("show_source = false", &["--show-source"]).show_source);
    assert!(!resolve("show_source = true", &["--hide-source"]).show_source);
    assert!(!resolve("", &["--show-source", "--hide-source"]).show_source);
}

#[test]
fn title_flags_override_the_file() {
    assert!(resolve("", &[]).show_title, "the song is named by default");
    assert!(!resolve("show_title = false", &[]).show_title);
    assert!(resolve("show_title = false", &["--show-title"]).show_title);
    assert!(!resolve("show_title = true", &["--hide-title"]).show_title);
}
