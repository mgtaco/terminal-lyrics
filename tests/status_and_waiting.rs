use std::time::Duration;

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use terminal_lyrics::render::font;
use terminal_lyrics::render::title::{PER_CHAR, status_row, typewriter};
use terminal_lyrics::render::{HelpRow, Screen, Theme, help, render};
use unicode_width::UnicodeWidthStr;

const OLD: &str = "Daft Punk — Digital Love";
const NEW: &str = "Radiohead — Karma Police";

fn chars(n: u32) -> Duration {
    PER_CHAR * n
}

#[test]
fn the_new_name_types_over_the_old_from_the_left() {
    assert_eq!(typewriter(OLD, NEW, chars(0)), OLD);
    assert_eq!(typewriter(OLD, NEW, chars(3)), "Radt Punk — Digital Love");
    assert_eq!(typewriter(OLD, NEW, chars(24)), NEW);
    assert_eq!(typewriter(OLD, NEW, chars(100)), NEW);
}

#[test]
fn a_longer_name_types_in_ahead_of_the_old_one() {
    assert_eq!(typewriter("Short", "Longer name", chars(0)), "      Short");
    assert_eq!(typewriter("Short", "Longer name", chars(3)), "Lon   Short");
    assert_eq!(typewriter("Short", "Longer name", chars(7)), "Longer hort");
    assert_eq!(typewriter("Short", "Longer name", chars(11)), "Longer name");
}

#[test]
fn a_shorter_name_wipes_the_old_one_from_the_left() {
    assert_eq!(typewriter("Longer name", "Short", chars(3)), "   ger name");
    assert_eq!(typewriter("Longer name", "Short", chars(8)), "      Shame");
    assert_eq!(typewriter("Longer name", "Short", chars(11)), "Short");
}

#[test]
fn the_old_name_never_moves() {
    for (from, to) in [
        ("Short", NEW),
        (NEW, "Short"),
        ("", NEW),
        ("宇多田ヒカル — First Love", NEW),
        (OLD, "宇多田ヒカル — First Love"),
    ] {
        let width = from.width().max(to.width());
        for n in 0..40 {
            let s = typewriter(from, to, chars(n));
            if s != to {
                assert_eq!(s.width(), width, "{from} → {to} after {n}: {s:?}");
            }
        }
    }
    assert_eq!(typewriter("", "Song", chars(2)), "So  ");
    assert_eq!(typewriter("", "", chars(0)), "");
}

fn row(left: &str, middle: &str, right: &str, width: usize) -> String {
    status_row(left, Line::raw(middle.to_string()), right, width).to_string()
}

#[test]
fn the_status_row_puts_the_name_on_the_right() {
    let r = row("lrclib", "", "Song", 20);
    assert_eq!(r, " lrclib        Song ");
    assert_eq!(r.width(), 20);
    assert_eq!(row("", "", "Song", 10), "     Song ");
    assert_eq!(row("lrclib", "", "", 20), " lrclib");
    assert_eq!(row("", "", "", 20), "");
}

#[test]
fn the_name_gives_way_when_the_row_is_too_narrow() {
    let r = row("lrclib", "", OLD, 20);
    assert_eq!(r, " lrclib  Daft Punk… ");
    assert_eq!(r.width(), 20);
    assert_eq!(row("lrclib", "", "Song", 9), " lrclib");
    let wide = row("", "", "宇多田ヒカル", 9);
    assert!(wide.width() <= 9, "{wide}");
    assert!(wide.ends_with("… "), "{wide}");
}

#[test]
fn the_middle_sits_in_the_middle_of_the_free_space() {
    assert_eq!(
        row("lrclib", "new", "Song", 30),
        " lrclib       new        Song "
    );
    let r = row("lrclib", "new", "A much longer song title", 50);
    assert_eq!(r.find("new"), Some(14), "not the window's centre, 23");
    assert_eq!(r.width(), 50);
    assert_eq!(row("", "hi", "", 10), "    hi");
}

#[test]
fn the_middle_is_kept_clear_of_the_left() {
    assert_eq!(row("lrclib", "new", "Song", 20), " lrclib  new   Song ");
    assert_eq!(row("lrclib", "new", "", 13), " lrclib  new");
}

#[test]
fn the_name_gives_way_to_the_middle() {
    let r = row("lrclib", "0.7.0 is out", OLD, 30);
    assert!(r.contains("0.7.0 is out"), "{r}");
    assert!(r.ends_with("… "), "{r}");
    assert_eq!(r.width(), 30);
}

#[test]
fn a_middle_that_does_not_fit_is_left_out_whole() {
    assert_eq!(
        row("lrclib", "update available", "Song", 16),
        " lrclib    Song "
    );
}

#[test]
fn the_middle_keeps_its_colours() {
    let bright = Style::new().fg(Color::Cyan);
    let middle = Line::from(vec![
        Span::raw("run "),
        Span::styled("lyrics update", bright),
    ]);
    let line = status_row("lrclib", middle, "Song", 40);
    let command = line
        .spans
        .iter()
        .find(|s| s.content == "lyrics update")
        .expect("the command is its own span");
    assert_eq!(command.style, bright);
}

#[test]
fn the_key_overlay_lines_up_its_columns() {
    let rows = [
        HelpRow {
            keys: "f",
            action: "font",
            value: "block".into(),
        },
        HelpRow {
            keys: "",
            action: "",
            value: String::new(),
        },
        HelpRow {
            keys: "space",
            action: "play / pause",
            value: String::new(),
        },
    ];
    let text = help(&rows, 60, 20, Theme::default());
    let lines: Vec<String> = text.lines.iter().map(|l| l.to_string()).collect();
    let font = lines.iter().find(|l| l.contains("font")).unwrap();
    let play = lines.iter().find(|l| l.contains("play")).unwrap();
    assert_eq!(font.find("font"), play.find("play"), "{font:?} / {play:?}");
    assert!(font.trim_end().ends_with("block"));
    assert!(lines.iter().any(|l| l.contains("? or Esc to close")));
}

fn dots_text(elapsed: f64, total: f64, font: &font::Font) -> ratatui::text::Text<'static> {
    render(
        &Screen::Waiting { elapsed, total },
        font,
        60,
        20,
        Theme::default(),
    )
}

fn dots(elapsed: f64, total: f64, font: &font::Font) -> Vec<String> {
    dots_text(elapsed, total, font)
        .lines
        .iter()
        .map(|l| l.to_string())
        .filter(|l| !l.trim().is_empty())
        .collect()
}

fn faint_dots(elapsed: f64, total: f64) -> usize {
    dots_text(elapsed, total, &font::block())
        .lines
        .iter()
        .flat_map(|l| &l.spans)
        .filter(|s| s.content == " ▄▄ " && s.style == Theme::default().dim)
        .count()
}

#[test]
fn the_dots_grow_one_after_another() {
    let block = font::block();
    let early = dots(4.0, 30.0, &block);
    assert_eq!(early.len(), 2, "two rows of dots");
    assert_eq!(early[0].matches(" ▄▄ ").count(), 3, "{early:?}");
    assert_eq!(faint_dots(4.0, 30.0), 2, "{early:?}");

    let first_full = dots(11.0, 30.0, &block);
    assert_eq!(first_full[0].matches("▄██▄").count(), 1, "{first_full:?}");
    assert_eq!(
        faint_dots(11.0, 30.0),
        2,
        "the next waits for the last to be full: {first_full:?}"
    );
    let width = |rows: &[String]| rows.iter().map(|r| r.width()).collect::<Vec<_>>();

    let late = dots(22.0, 30.0, &block);
    assert_eq!(late[0].matches("▄██▄").count(), 2, "{late:?}");
    assert_eq!(late[0].matches(" ▄▄ ").count(), 1, "{late:?}");
    assert_eq!(
        width(&early),
        width(&late),
        "the dots stay put as they grow"
    );

    let full = dots(26.0, 30.0, &block);
    assert_eq!(full[0].matches("▄██▄").count(), 3, "the last is seen full");
}

#[test]
fn the_dots_start_faint_and_clear_before_the_words() {
    let block = font::block();
    let start = dots(0.0, 30.0, &block);
    assert_eq!(start[0].matches(" ▄▄ ").count(), 3, "{start:?}");
    assert_eq!(faint_dots(0.0, 30.0), 3, "{start:?}");
    assert!(
        dots(27.5, 30.0, &block).is_empty(),
        "the last tenth is blank"
    );
    assert!(dots(30.0, 30.0, &block).is_empty());
    let mini = dots(13.0, 30.0, &font::mini());
    assert_eq!(mini.len(), 1);
    assert_eq!(mini[0].matches('●').count(), 1, "{mini:?}");
    assert_eq!(mini[0].matches('•').count(), 1, "{mini:?}");
    assert_eq!(mini[0].matches('·').count(), 1, "{mini:?}");
}

#[test]
fn the_dots_use_only_glyphs_every_font_has() {
    for elapsed in [0.0, 4.0, 11.0, 22.0, 26.0] {
        let rows = dots(elapsed, 30.0, &font::block());
        assert!(
            rows.iter()
                .flat_map(|r| r.chars())
                .all(|c| c == ' ' || ('\u{2580}'..='\u{259F}').contains(&c)),
            "{rows:?}"
        );
    }
}
