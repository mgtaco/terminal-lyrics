//! Wrapping and centring. The load-bearing property is that no character is
//! ever dropped, however narrow the terminal gets.

use ratatui::style::{Color, Modifier, Style};
use terminal_lyrics::config::LineStyle;
use terminal_lyrics::render::layout::{Layout, layout, layout_fitting};
use terminal_lyrics::render::{LINE_GAP, Screen, SecondVoice, Theme, font, render};

/// Every source character that is not whitespace must survive layout.
fn assert_no_loss(text: &str, l: &Layout) {
    let mut got: Vec<usize> = l
        .lines
        .iter()
        .flat_map(|line| line.cells.iter().map(|c| c.src))
        .collect();
    got.sort_unstable();
    got.dedup();

    let want: Vec<usize> = text
        .char_indices()
        .enumerate()
        .filter(|(_, (_, c))| !c.is_whitespace())
        .map(|(i, _)| i)
        .collect();

    for idx in want {
        assert!(
            got.contains(&idx),
            "character {idx} ({:?}) was dropped from {text:?}",
            text.chars().nth(idx).unwrap()
        );
    }
}

#[test]
fn a_short_line_stays_on_one_row_of_glyphs() {
    let f = font::block();
    let l = layout("HI", &f, 100);
    assert_eq!(l.lines.len(), 1);
    assert_eq!(l.lines[0].height, 5);
    assert_no_loss("HI", &l);
}

#[test]
fn a_long_line_wraps_instead_of_being_cut() {
    let f = font::block();
    let text = "NEVER GONNA GIVE YOU UP NEVER GONNA LET YOU DOWN";
    let l = layout(text, &f, 60);
    assert!(l.lines.len() > 1, "should have wrapped");
    for line in &l.lines {
        assert!(line.width <= 60, "line of width {} exceeds 60", line.width);
    }
    assert_no_loss(text, &l);
}

#[test]
fn wrapping_prefers_word_boundaries() {
    let f = font::mini();
    // "hello world" needs 11 columns; at 10 the two words must separate,
    // and the break must fall between them rather than mid-word.
    let l = layout("hello world", &f, 10);
    assert_eq!(l.lines.len(), 2);
    let first: String = l.lines[0].cells.iter().map(|c| c.rows[0].clone()).collect();
    assert_eq!(first.trim(), "hello");
}

#[test]
fn a_word_wider_than_the_terminal_is_broken_not_discarded() {
    let f = font::block();
    let text = "SUPERCALIFRAGILISTIC";
    let l = layout(text, &f, 30);
    assert!(l.lines.len() > 1);
    for line in &l.lines {
        assert!(line.width <= 30);
    }
    assert_no_loss(text, &l);
}

#[test]
fn source_indices_survive_wrapping_so_the_highlight_stays_aligned() {
    let f = font::mini();
    let text = "one two three";
    let l = layout(text, &f, 7);
    // The 't' of "three" is at index 8 in the source; whichever visual line it
    // lands on, it must still say 8, or the highlight would jump.
    let found = l
        .lines
        .iter()
        .flat_map(|line| line.cells.iter())
        .find(|c| c.src == 8);
    assert!(found.is_some());
    assert_no_loss(text, &l);
}

#[test]
fn the_font_steps_down_before_anything_is_lost() {
    // Five rows of block art cannot fit in four; the fitter must pick a
    // shorter font rather than clip the glyphs.
    let block = font::block();
    let (l, used) = layout_fitting("HELLO THERE", &block, 40, 4, LINE_GAP);
    assert!(
        used.height <= 4,
        "chose {} with height {}",
        used.name,
        used.height
    );
    assert!(l.rows(LINE_GAP) <= 4);
    assert_no_loss("HELLO THERE", &l);
}

#[test]
fn a_roomy_terminal_keeps_the_preferred_font() {
    let block = font::block();
    let (_, used) = layout_fitting("HELLO", &block, 200, 40, LINE_GAP);
    assert_eq!(used.name, "block");
}

#[test]
fn rendering_fills_exactly_the_area_it_was_given() {
    let f = font::block();
    let text = render(
        &Screen::Lyric {
            text: "HELLO",
            sung: None,
            reveal: 5,
            style: LineStyle::Highlight,
            second: None,
        },
        &f,
        80,
        24,
        Theme::default(),
    );
    assert!(text.lines.len() <= 24, "overflowed the viewport");
    for line in &text.lines {
        let w: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
        assert!(w <= 80, "line is {w} columns wide, viewport is 80");
    }
}

#[test]
fn the_highlight_splits_the_line_at_the_right_character() {
    let f = font::mini();
    let theme = Theme::default();
    let text = render(
        &Screen::Lyric {
            text: "abcdef",
            sung: Some(3),
            reveal: 6,
            style: LineStyle::Highlight,
            second: None,
        },
        &f,
        20,
        3,
        theme,
    );
    let row = text
        .lines
        .iter()
        .find(|l| l.spans.iter().any(|s| s.content.contains('a')))
        .expect("should have rendered the text");
    let sung: String = row
        .spans
        .iter()
        .filter(|s| s.style.fg == Some(theme.sung))
        .map(|s| s.content.to_string())
        .collect();
    assert_eq!(sung, "abc");
}

/// Every inked character in plain text, with the style it was drawn in.
fn cells(screen: &Screen<'_>, theme: Theme) -> Vec<(char, Style)> {
    render(screen, &font::mini(), 20, 10, theme)
        .lines
        .iter()
        .flat_map(|l| l.spans.iter())
        .flat_map(|s| {
            s.content
                .chars()
                .filter(|c| !c.is_whitespace())
                .map(|c| (c, s.style))
        })
        .collect()
}

fn line_in(style: LineStyle, sung: Option<usize>) -> Vec<(char, Style)> {
    cells(
        &Screen::Lyric {
            text: "abcdef",
            sung,
            reveal: 6,
            style,
            second: None,
        },
        Theme::default(),
    )
}

#[test]
fn each_line_style_marks_the_sung_words_its_own_way() {
    let theme = Theme::default();
    let lit = Style::default().fg(theme.unsung);
    let bold = Style::default().fg(theme.sung).add_modifier(Modifier::BOLD);
    let styled = |text: &str, style: Style| text.chars().map(|c| (c, style)).collect::<Vec<_>>();
    let join = |a: Vec<(char, Style)>, b: Vec<(char, Style)>| [a, b].concat();

    assert_eq!(
        line_in(LineStyle::Highlight, Some(3)),
        join(styled("abc", bold), styled("def", lit))
    );
    assert_eq!(
        line_in(LineStyle::Brighten, Some(3)),
        join(styled("abc", lit), styled("def", theme.dim))
    );
    assert_eq!(line_in(LineStyle::Reveal, Some(3)), styled("abc", lit));
    assert_eq!(line_in(LineStyle::Plain, Some(3)), styled("abcdef", lit));
}

#[test]
fn nothing_is_marked_without_word_timings() {
    let lit = Style::default().fg(Theme::default().unsung);
    for style in [
        LineStyle::Highlight,
        LineStyle::Reveal,
        LineStyle::Brighten,
        LineStyle::Plain,
    ] {
        let drawn = line_in(style, None);
        assert_eq!(drawn.len(), 6, "{style:?} hid something");
        assert!(drawn.iter().all(|(_, s)| *s == lit), "{style:?}: {drawn:?}");
    }
}

/// The backing vocal's characters, `xyz` over a line `abc` sung to `a`.
fn backing_in(style: LineStyle, theme: Theme) -> Vec<(char, Style)> {
    let screen = Screen::Lyric {
        text: "abc",
        sung: Some(3),
        reveal: 3,
        style,
        second: Some(SecondVoice {
            text: "xyz",
            background: true,
            sung: Some(1),
            reveal: 3,
        }),
    };
    cells(&screen, theme)
        .into_iter()
        .filter(|(c, _)| "xyz".contains(*c))
        .collect()
}

#[test]
fn a_background_vocal_takes_the_line_style_like_the_line() {
    let theme = Theme::default();
    let lit = theme.lit();
    let bold = Style::default().fg(theme.sung).add_modifier(Modifier::BOLD);
    assert_eq!(
        backing_in(LineStyle::Highlight, theme),
        [('x', bold), ('y', lit), ('z', lit)]
    );
    assert_eq!(
        backing_in(LineStyle::Brighten, theme),
        [('x', lit), ('y', theme.dim), ('z', theme.dim)]
    );
    assert_eq!(backing_in(LineStyle::Reveal, theme), [('x', lit)]);
}

#[test]
fn a_dimmed_background_vocal_takes_only_the_reveal_style() {
    let theme = dim_backing();
    let dim = theme.dim;
    assert_eq!(backing_in(LineStyle::Reveal, theme), [('x', dim)]);
    for style in [LineStyle::Highlight, LineStyle::Brighten, LineStyle::Plain] {
        assert_eq!(
            backing_in(style, theme),
            [('x', dim), ('y', dim), ('z', dim)],
            "{style:?}"
        );
    }
}

#[test]
fn a_duet_partner_without_word_timings_is_drawn_whole() {
    let lit = Theme::default().lit();
    let drawn = cells(
        &Screen::Lyric {
            text: "abc",
            sung: Some(1),
            reveal: 3,
            style: LineStyle::Reveal,
            second: Some(SecondVoice {
                text: "xyz",
                background: false,
                sung: None,
                reveal: 3,
            }),
        },
        Theme::default(),
    );
    assert_eq!(drawn, [('x', lit), ('y', lit), ('z', lit), ('a', lit)]);
}

#[test]
fn a_blank_lyric_line_renders_nothing() {
    let f = font::block();
    let text = render(
        &Screen::Lyric {
            text: "   ",
            sung: None,
            reveal: 3,
            style: LineStyle::Highlight,
            second: None,
        },
        &f,
        80,
        24,
        Theme::default(),
    );
    assert!(text.lines.is_empty());
}

#[test]
fn a_one_column_terminal_does_not_panic() {
    let f = font::block();
    let l = layout("HELLO WORLD", &f, 1);
    assert_no_loss("HELLO WORLD", &l);
    let _ = render(
        &Screen::Lyric {
            text: "HELLO WORLD",
            sung: Some(2),
            reveal: 11,
            style: LineStyle::Highlight,
            second: None,
        },
        &f,
        1,
        1,
        Theme::default(),
    );
}

/// One rendered row flattened back into the characters on screen.
fn row_text(line: &ratatui::text::Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn a_partly_revealed_word_holds_the_place_of_the_whole_one() {
    // A syllable-timed word is laid out whole, or it would crawl sideways as it
    // filled in.
    let f = font::mini();
    let theme = Theme::default();
    let whole = render(
        &Screen::Lyric {
            text: "believe",
            sung: None,
            reveal: 7,
            style: LineStyle::Highlight,
            second: None,
        },
        &f,
        40,
        3,
        theme,
    );
    let part = render(
        &Screen::Lyric {
            text: "believe",
            sung: None,
            reveal: 2,
            style: LineStyle::Highlight,
            second: None,
        },
        &f,
        40,
        3,
        theme,
    );

    assert_eq!(whole.lines.len(), part.lines.len(), "same rows");
    let mut inked_whole = 0usize;
    let mut inked_part = 0usize;
    for (w, p) in whole.lines.iter().zip(part.lines.iter()) {
        let (w, p) = (row_text(w), row_text(p));
        assert_eq!(w.len(), p.len(), "the row changed width as the word filled");
        for (col, (a, b)) in w.chars().zip(p.chars()).enumerate() {
            inked_whole += usize::from(!a.is_whitespace());
            inked_part += usize::from(!b.is_whitespace());
            if !b.is_whitespace() {
                assert_eq!(a, b, "column {col} moved");
            }
        }
    }
    assert!(inked_part > 0, "the sung syllable must be drawn");
    assert!(inked_part < inked_whole, "the rest must be held back");
}

/// The rows a rendered screen actually inked, as `(row index, styles used)`.
fn inked(text: &ratatui::text::Text<'_>) -> Vec<(usize, Vec<Style>)> {
    text.lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.spans.iter().any(|s| s.content.trim() != ""))
        .map(|(i, l)| {
            let mut colours: Vec<_> = l
                .spans
                .iter()
                .filter(|s| s.content.trim() != "")
                .map(|s| s.style)
                .collect();
            colours.dedup();
            (i, colours)
        })
        .collect()
}

/// Drawn at full strength in `colour`: a background vocal shares the colour and
/// differs only in being faint.
fn drawn_in(styles: &[Style], colour: Color) -> bool {
    styles
        .iter()
        .any(|s| s.fg == Some(colour) && !s.add_modifier.contains(Modifier::DIM))
}

fn dim_backing() -> Theme {
    Theme::default().with_dim_backing(true)
}

fn lyric<'a>(text: &'a str, second: Option<SecondVoice<'a>>) -> Screen<'a> {
    Screen::Lyric {
        text,
        sung: None,
        reveal: text.chars().count(),
        style: LineStyle::Highlight,
        second,
    }
}

#[test]
fn the_second_voice_is_drawn_above_the_main_line() {
    let f = font::block();
    let out = render(
        &lyric(
            "LOVE",
            Some(SecondVoice {
                text: "OOH",
                background: true,
                sung: None,
                reveal: usize::MAX,
            }),
        ),
        &f,
        80,
        24,
        dim_backing(),
    );
    let rows = inked(&out);
    let first_dim = rows
        .iter()
        .position(|(_, c)| c.contains(&dim_backing().dim))
        .expect("the backing vocal is on screen");
    let first_lit = rows
        .iter()
        .position(|(_, c)| drawn_in(c, dim_backing().unsung))
        .expect("the line is on screen");
    assert!(
        first_dim < first_lit,
        "the second voice sits above the line"
    );
}

#[test]
fn a_background_voice_leaves_the_line_where_it_would_be_alone() {
    let f = font::block();
    let lit_rows = |second| {
        let out = render(&lyric("LOVE", second), &f, 80, 24, dim_backing());
        inked(&out)
            .into_iter()
            .filter(|(_, c)| drawn_in(c, dim_backing().unsung))
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let backed = lit_rows(Some(SecondVoice {
        text: "OOH",
        background: true,
        sung: None,
        reveal: usize::MAX,
    }));
    assert_eq!(backed, lit_rows(None));
}

#[test]
fn a_background_voice_keeps_its_place_once_the_line_is_not_inked() {
    let theme = dim_backing();
    let backing_rows = |reveal| {
        let out = render(
            &Screen::Lyric {
                text: "LOVE",
                sung: None,
                reveal,
                style: LineStyle::Highlight,
                second: Some(SecondVoice {
                    text: "OOH",
                    background: true,
                    sung: None,
                    reveal: usize::MAX,
                }),
            },
            &font::block(),
            80,
            24,
            theme,
        );
        inked(&out)
            .into_iter()
            .filter(|(_, c)| c.contains(&theme.dim))
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let over_the_line = backing_rows(4);
    assert!(!over_the_line.is_empty());
    assert_eq!(backing_rows(0), over_the_line);
}

#[test]
fn a_background_voice_stays_put_when_either_voice_brings_an_accent_or_a_descender() {
    let f = font::block();
    // Capitals first in both, so the top inked row is the cap line.
    let backing_top = |main: &str, backing: &str| {
        let out = render(
            &lyric(
                main,
                Some(SecondVoice {
                    text: backing,
                    background: true,
                    sung: None,
                    reveal: usize::MAX,
                }),
            ),
            &f,
            80,
            24,
            dim_backing(),
        );
        inked(&out)
            .into_iter()
            .find(|(_, c)| c.contains(&dim_backing().dim))
            .map(|(i, _)| i)
            .expect("the backing vocal is on screen")
    };
    let plain = backing_top("LOVE", "HOH");
    assert_eq!(backing_top("LOVE", "HOy"), plain, "its descender moved it");
    assert_eq!(
        backing_top("LÉVE", "HOH"),
        plain,
        "the line's accent moved it"
    );
}

#[test]
fn a_background_voice_is_dimmed_and_a_size_smaller() {
    let theme = dim_backing();
    let out = render(
        &lyric(
            "LOVE",
            Some(SecondVoice {
                text: "OOH",
                background: true,
                sung: None,
                reveal: usize::MAX,
            }),
        ),
        &font::block(),
        80,
        24,
        theme,
    );
    let rows = inked(&out);
    let dim = rows.iter().filter(|(_, c)| c.contains(&theme.dim)).count();
    let lit = rows
        .iter()
        .filter(|(_, c)| drawn_in(c, theme.unsung))
        .count();
    assert_eq!(lit, 5, "the line is block art");
    assert_eq!(dim, 3, "the backing vocal is a size down, in compact");
}

#[test]
fn a_duet_partner_is_highlighted_and_revealed_like_the_line() {
    let theme = dim_backing();
    let screen = |background| {
        render(
            &lyric(
                "LOVE",
                Some(SecondVoice {
                    text: "NEED",
                    background,
                    sung: Some(2),
                    reveal: usize::MAX,
                }),
            ),
            &font::block(),
            80,
            24,
            theme,
        )
    };
    // The partner's five rows are the first inked; the line sits below.
    let duet = inked(&screen(false));
    assert!(
        duet[..5].iter().all(|(_, c)| drawn_in(c, theme.sung)),
        "the partner's sung half is highlighted: {duet:?}"
    );
    let backing = inked(&screen(true));
    assert!(
        backing.iter().all(|(_, c)| !drawn_in(c, theme.sung)),
        "a backing vocal is never highlighted"
    );

    // Nothing reached yet: the partner holds its space and draws nothing.
    let unrevealed = render(
        &lyric(
            "LOVE",
            Some(SecondVoice {
                text: "NEED",
                background: false,
                sung: None,
                reveal: 0,
            }),
        ),
        &font::block(),
        80,
        24,
        theme,
    );
    assert_eq!(inked(&unrevealed).len(), 5, "only the line is inked");
}

#[test]
fn a_duet_partner_is_full_size_and_lit() {
    let theme = Theme::default();
    let out = render(
        &lyric(
            "LOVE",
            Some(SecondVoice {
                text: "NEED",
                background: false,
                sung: None,
                reveal: usize::MAX,
            }),
        ),
        &font::block(),
        80,
        24,
        theme,
    );
    let rows = inked(&out);
    assert!(
        rows.iter().all(|(_, c)| !c.contains(&theme.dim)),
        "the other half of a duet is a voice, not a shadow"
    );
    assert_eq!(
        rows.len(),
        10,
        "both voices are block art: five rows each, {rows:?}"
    );
}

#[test]
fn both_voices_step_down_together_before_either_is_dropped() {
    let theme = dim_backing();
    // Block (5) + gap (1) + compact (3) needs nine rows. In eight, both step
    // down rather than the second voice being dropped.
    let out = render(
        &lyric(
            "LOVE",
            Some(SecondVoice {
                text: "OOH",
                background: true,
                sung: None,
                reveal: usize::MAX,
            }),
        ),
        &font::block(),
        80,
        8,
        theme,
    );
    let rows = inked(&out);
    assert!(
        rows.iter().any(|(_, c)| c.contains(&theme.dim)),
        "the second voice is still there"
    );
    let lit = rows
        .iter()
        .filter(|(_, c)| drawn_in(c, theme.unsung))
        .count();
    assert!(
        lit < 5,
        "the line stepped down to make room, got {lit} rows"
    );
}

#[test]
fn the_main_line_keeps_its_solo_size_when_the_second_voice_is_dropped() {
    // Never shrink the lyric to make room for a voice that then does not fit
    // anyway.
    let theme = dim_backing();
    let alone = render(&lyric("LOVE", None), &font::block(), 80, 5, theme);
    let paired = render(
        &lyric(
            "LOVE",
            Some(SecondVoice {
                // Long enough to wrap past five rows even in the smallest
                // font, so stepping down cannot rescue it and it has to go.
                text: "A BACKING VOCAL SO LONG THAT IT WRAPS PAST THE WHOLE \
                       BUDGET EVEN AS PLAIN TEXT AND THEREFORE CANNOT BE DRAWN \
                       ALONGSIDE ANYTHING AT ALL NO MATTER HOW FAR EITHER OF \
                       THE TWO VOICES STEPS DOWN IN SIZE FIRST",
                background: true,
                sung: None,
                reveal: usize::MAX,
            }),
        ),
        &font::block(),
        80,
        5,
        theme,
    );
    assert_eq!(
        inked(&alone).len(),
        inked(&paired).len(),
        "the line is drawn at the size it gets on its own"
    );
    assert!(
        inked(&paired).iter().all(|(_, c)| !c.contains(&theme.dim)),
        "and the voice that would not fit is simply not drawn"
    );
}

#[test]
fn a_blank_main_line_still_draws_its_second_voice() {
    // A line that is nothing but a backing vocal is rare but real; returning an
    // empty screen for it would blank the display mid-song.
    let theme = dim_backing();
    let out = render(
        &lyric(
            "",
            Some(SecondVoice {
                text: "OOH",
                background: true,
                sung: None,
                reveal: usize::MAX,
            }),
        ),
        &font::block(),
        80,
        24,
        theme,
    );
    assert!(!inked(&out).is_empty(), "something is on screen");
}

#[test]
fn the_font_helper_steps_down_monotonically() {
    // `next_after` is the `f` key's cycle and wraps; stepping down has to stop.
    assert_eq!(font::smaller_than("block").map(|f| f.name), Some("compact"));
    assert_eq!(font::smaller_than("compact").map(|f| f.name), Some("mini"));
    assert_eq!(font::smaller_than("mini").map(|f| f.name), None);
    assert_eq!(font::next_after("mini"), "block");
}

#[test]
fn the_capitals_stay_put_when_a_word_brings_an_accent_or_a_descender() {
    // The rows an accent or a descender adds must not move the letters
    // themselves, or every word would bob.
    let f = font::block();
    let cap_row = |text: &str| {
        let out = render(
            &Screen::Lyric {
                text,
                sung: None,
                reveal: text.chars().count(),
                style: LineStyle::Highlight,
                second: None,
            },
            &f,
            80,
            24,
            Theme::default(),
        );
        // H's top-left corner is the first full block in its column.
        out.lines
            .iter()
            .position(|l| row_text(l).trim_start().starts_with('█'))
            .expect("H is drawn")
    };
    let plain = cap_row("HEY");
    assert_eq!(cap_row("Hey"), plain, "a descender moved the capitals");
    assert_eq!(cap_row("HÉY"), plain, "an accent moved the capitals");
}

fn line_texts(l: &Layout) -> Vec<String> {
    l.lines
        .iter()
        .map(|line| line.cells.iter().map(|c| c.rows[0].clone()).collect())
        .collect()
}

#[test]
fn text_without_spaces_wraps_between_characters() {
    let text = "夢を見ていたんだ";
    let l = layout(text, &font::mini(), 10);
    assert_eq!(line_texts(&l), ["夢を見てい", "たんだ"]);
    let l = layout(text, &font::block(), 25);
    assert!(l.lines.len() > 1);
    assert!(l.lines.iter().all(|line| line.width <= 25));
    assert_no_loss(text, &l);
}

#[test]
fn a_small_kana_never_starts_a_line_and_a_bracket_never_ends_one() {
    let l = layout("あいうえおっか", &font::mini(), 10);
    assert_eq!(line_texts(&l), ["あいうえ", "おっか"]);
    let l = layout("あいうえ「お」", &font::mini(), 10);
    assert_eq!(line_texts(&l), ["あいうえ", "「お」"]);
}

#[test]
fn korean_wraps_at_its_spaces() {
    let l = layout("사랑해 너를", &font::mini(), 10);
    assert_eq!(line_texts(&l), ["사랑해", "너를"]);
}
