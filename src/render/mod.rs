//! Pure: state in, a ratatui `Text` out; only `tui.rs` touches the terminal.

pub mod bars;
pub mod case;
pub mod font;
pub mod layout;
pub mod title;

pub use self::case::Case;

use ratatui::style::{Color, Modifier, Style};
// `Theme`'s fields are `Color`, so callers outside the crate need the type to
// say anything about them.
pub use ratatui::style::Color as ThemeColor;
use ratatui::text::{Line, Span, Text};
use unicode_width::UnicodeWidthStr;

use self::font::Font;
use self::layout::Layout;
use crate::config::LineStyle;

/// Blank rows between wrapped lines of block art.
pub const LINE_GAP: usize = 1;

/// Twice the gap between wrapped lines, so two voices read as two people rather
/// than one phrase that wrapped.
pub const VOICE_GAP: usize = 2;

/// From a backing vocal's baseline to the cap line of the line under it. Its
/// descenders and the line's accents fill this rather than add to it, so the
/// two stay put from word to word.
const BACKING_GAP: usize = VOICE_GAP + 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub sung: Color,
    pub unsung: Color,
    /// A style rather than a colour: the default is the lyric colour drawn
    /// faint.
    pub dim: Style,
    /// Background vocals in `dim`, and taking only the reveal style. Otherwise
    /// they are drawn just like the line.
    pub dim_backing: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            // Deliberately terminal palette colours, not fixed RGB: the display
            // then matches whatever scheme the user's terminal is set to.
            sung: Color::Cyan,
            unsung: Color::White,
            dim: faint(Color::White),
            dim_backing: false,
        }
    }
}

impl Theme {
    /// Repaints `unsung`, not `sung`: only the highlight style on whole lines
    /// draws `sung`, so an accent there would change nothing by default.
    pub fn with_accent(accent: Option<[u8; 3]>) -> Self {
        match accent {
            None => Self::default(),
            Some([r, g, b]) => Self {
                unsung: Color::Rgb(r, g, b),
                dim: faint(Color::Rgb(r, g, b)),
                ..Self::default()
            },
        }
    }

    /// The Linux console takes brightness from every colour code, so a faint
    /// set before one is lost, and dropping it again leaves white grey.
    /// Palette 8 is its own grey there and reads fine on its black.
    pub fn on_console(self, console: bool) -> Self {
        match console {
            false => self,
            true => Self {
                dim: Style::new().fg(Color::DarkGray),
                ..self
            },
        }
    }

    pub fn with_dim_backing(self, dim_backing: bool) -> Self {
        Self {
            dim_backing,
            ..self
        }
    }

    /// The lyric colour, undimmed.
    pub fn lit(self) -> Style {
        Style::default().fg(self.unsung)
    }

    /// Draw the dimmed text in exactly `colour` instead, for a terminal whose
    /// faint attribute is too weak, too strong, or missing.
    pub fn with_dim(self, colour: Option<[u8; 3]>) -> Self {
        match colour {
            None => self,
            Some([r, g, b]) => Self {
                dim: Style::new().fg(Color::Rgb(r, g, b)),
                ..self
            },
        }
    }
}

/// Faint rather than palette 8, which is often barely above the background and
/// vanishes on a translucent one; the terminal keeps faint a readable step
/// down.
fn faint(colour: Color) -> Style {
    Style::new().fg(colour).add_modifier(Modifier::DIM)
}

/// A second voice on screen alongside the line being read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SecondVoice<'a> {
    pub text: &'a str,
    /// A background vocal: dimmed, and drawn a size smaller than the line it
    /// sits over. The other half of a duet is neither — it is a co-equal voice.
    pub background: bool,
    /// As for [`Screen::Lyric`]. See [`Theme::dim_backing`].
    pub sung: Option<usize>,
    pub reveal: usize,
}

/// What the screen should show right now.
#[derive(Debug, Clone, PartialEq)]
pub enum Screen<'a> {
    /// `sung` is how far the words have got, marked in `style`; `None` draws
    /// the text plain. `reveal` is how much is inked at all: a syllable-timed
    /// word is laid out whole and its unreached part held blank.
    Lyric {
        text: &'a str,
        sung: Option<usize>,
        reveal: usize,
        style: LineStyle,
        /// Drawn above `text`.
        second: Option<SecondVoice<'a>>,
    },
    /// No words until the next line: three dots fill as the wait runs out.
    Waiting { elapsed: f64, total: f64 },
    /// Track known, lyrics being looked up.
    Searching,
    /// Looked up, nothing found.
    NoLyrics,
    /// Nothing is playing.
    Idle { message: &'a str },
}

/// Render a screen into styled text sized for `width` x `height`.
pub fn render(
    screen: &Screen<'_>,
    font: &Font,
    width: u16,
    height: u16,
    theme: Theme,
) -> Text<'static> {
    let width = width as usize;
    let height = height as usize;

    match screen {
        Screen::Lyric {
            text,
            sung,
            reveal,
            style,
            second,
        } => {
            // A line that is nothing but a background vocal has no main text,
            // and must still draw the voice that is actually singing.
            if text.trim().is_empty() && second.is_none_or(|s| s.text.trim().is_empty()) {
                return Text::default();
            }
            let (main, second) = fit_voices(text, *second, font, width, height);
            let mut rows: Vec<Line<'static>> = Vec::new();
            if let Some(s) = &second {
                let dim = s.background && theme.dim_backing;
                let ink = Ink::new(*style, s.sung, s.reveal, dim, theme);
                rows.extend(block_rows(&s.fitted.layout, &ink, width));
                if !main.layout.is_empty() {
                    let gap = voice_gap(&s.fitted.layout, s.background, &main.layout);
                    rows.extend(std::iter::repeat_n(Line::default(), gap));
                }
            }
            let above_main = rows.len();
            let ink = Ink::new(*style, *sung, *reveal, false, theme);
            rows.extend(block_rows(&main.layout, &ink, width));
            // Centring ignores the rows an accent or a descender added, so the
            // capitals stay put from one word to the next.
            let main_overhang = (
                main.layout.lines.first().map_or(0, |l| l.above),
                main.layout.lines.last().map_or(0, |l| l.below),
            );
            let overhang = match &second {
                // The line stays where it would be alone; the backing vocal
                // just takes room above it.
                Some(s) if s.background && !main.layout.is_empty() => {
                    (above_main + main_overhang.0, main_overhang.1)
                }
                Some(s) if main.layout.is_empty() => (
                    s.fitted.layout.lines.first().map_or(0, |l| l.above),
                    s.fitted.layout.lines.last().map_or(0, |l| l.below),
                ),
                Some(s) => (
                    s.fitted.layout.lines.first().map_or(0, |l| l.above),
                    main_overhang.1,
                ),
                None => main_overhang,
            };
            vertically_centre(rows, height, overhang)
        }
        Screen::Waiting { elapsed, total } => waiting(*elapsed, *total, font, width, height, theme),
        Screen::Searching => status_text("searching for lyrics", width, height, theme),
        Screen::NoLyrics => status_text("no lyrics found", width, height, theme),
        Screen::Idle { message } => status_text(message, width, height, theme),
    }
}

/// One row of the key overlay. A row with no keys is a gap between groups.
pub struct HelpRow<'a> {
    pub keys: &'a str,
    pub action: &'a str,
    /// The setting as it is now, or empty for a key that only does something.
    pub value: String,
}

/// The key overlay, as one block centred on the screen.
pub fn help(rows: &[HelpRow<'_>], width: u16, height: u16, theme: Theme) -> Text<'static> {
    let (width, height) = (width as usize, height as usize);
    let keys_w = rows.iter().map(|r| r.keys.width()).max().unwrap_or(0);
    let action_w = rows.iter().map(|r| r.action.width()).max().unwrap_or(0);
    let block = rows
        .iter()
        .map(|r| keys_w + 3 + action_w + 2 + r.value.width())
        .max()
        .unwrap_or(0);
    let pad = " ".repeat(width.saturating_sub(block) / 2);

    let mut lines = vec![
        centred("keys", width, Style::default().fg(theme.unsung)),
        Line::default(),
    ];
    for r in rows {
        if r.keys.is_empty() {
            lines.push(Line::default());
            continue;
        }
        lines.push(Line::from(vec![
            Span::raw(pad.clone()),
            Span::styled(
                format!("{:<keys_w$}   ", r.keys),
                Style::default()
                    .fg(theme.unsung)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("{:<action_w$}  ", r.action), theme.dim),
            Span::styled(r.value.clone(), Style::default().fg(theme.unsung)),
        ]));
    }
    lines.push(Line::default());
    lines.push(centred("? or Esc to close", width, theme.dim));
    vertically_centre(lines, height, (0, 0))
}

/// Three faint dots that light up and grow big one after another as the wait
/// runs out, each to full before the next one starts, then nothing.
fn waiting(
    elapsed: f64,
    total: f64,
    font: &Font,
    width: usize,
    height: usize,
    theme: Theme,
) -> Text<'static> {
    // A smaller dot needs glyphs few fonts have yet, so the first stage is
    // the middle dot, faint.
    const MIDDLE: [&str; 2] = [" ▄▄ ", " ▀▀ "];
    const FULL: [&str; 2] = ["▄██▄", "▀██▀"];
    const SMALL: [[&str; 1]; 3] = [["·"], ["•"], ["●"]];
    // Ten even parts: three for each dot, faint then middle then full, and
    // the last one blank.
    let part = (elapsed.clamp(0.0, total) / total * 10.0) as usize;
    if part >= 9 {
        return Text::default();
    }
    let size = |i: usize| part.saturating_sub(3 * i).min(2);
    let full = Style::default().fg(theme.unsung);
    let dots: Vec<(Vec<&str>, Style)> = (0..3)
        .map(|i| match (font.is_plain(), size(i)) {
            (true, s) => (SMALL[s].to_vec(), full),
            (false, 0) => (MIDDLE.to_vec(), theme.dim),
            (false, 1) => (MIDDLE.to_vec(), full),
            (false, _) => (FULL.to_vec(), full),
        })
        .collect();
    let dot_w = dots[0].0[0].width();
    let pad = " ".repeat(width.saturating_sub(dot_w * 5) / 2);
    let gap = " ".repeat(dot_w);
    let rows = (0..dots[0].0.len())
        .map(|row| {
            let mut spans = vec![Span::raw(pad.clone())];
            for (i, (g, style)) in dots.iter().enumerate() {
                if i > 0 {
                    spans.push(Span::raw(gap.clone()));
                }
                spans.push(Span::styled(g[row].to_string(), *style));
            }
            Line::from(spans)
        })
        .collect();
    vertically_centre(rows, height, (0, 0))
}

/// How one voice is inked: only its first `reveal` characters at all, the
/// first `sung` of those in `sung_style` and the rest in `rest`.
struct Ink {
    reveal: usize,
    sung: usize,
    sung_style: Style,
    rest: Style,
}

impl Ink {
    /// A `dim` voice takes only the reveal style, since the other two would
    /// draw over its dimming.
    fn new(style: LineStyle, sung: Option<usize>, reveal: usize, dim: bool, theme: Theme) -> Ink {
        let plain = match dim {
            true => theme.dim,
            false => theme.lit(),
        };
        let ink = Ink {
            reveal,
            sung: 0,
            sung_style: plain,
            rest: plain,
        };
        let Some(sung) = sung else {
            return ink;
        };
        match style {
            LineStyle::Reveal => Ink {
                reveal: reveal.min(sung),
                ..ink
            },
            _ if dim => ink,
            LineStyle::Highlight => Ink {
                sung,
                sung_style: Style::default().fg(theme.sung).add_modifier(Modifier::BOLD),
                ..ink
            },
            LineStyle::Brighten => Ink {
                sung,
                rest: theme.dim,
                ..ink
            },
            LineStyle::Plain => ink,
        }
    }
}

/// One voice laid out at the size it will be drawn.
struct Fitted {
    layout: Layout,
    font: Font,
}

/// A fitted second voice, and how to colour it.
struct FittedSecond {
    fitted: Fitted,
    background: bool,
    sung: Option<usize>,
    reveal: usize,
}

/// The line's size is settled first and is the floor: if the smallest font
/// cannot hold both, the second voice is dropped rather than shrinking the
/// line.
fn fit_voices(
    main: &str,
    second: Option<SecondVoice<'_>>,
    preferred: &Font,
    width: usize,
    height: usize,
) -> (Fitted, Option<FittedSecond>) {
    let (layout, font) = layout::layout_fitting(main, preferred, width, height, LINE_GAP);
    let solo = Fitted { layout, font };

    let Some(second) = second.filter(|s| !s.text.trim().is_empty()) else {
        return (solo, None);
    };

    // Never larger than the line manages on its own: a font that cannot hold
    // one voice is not going to hold two.
    for font in layout::fallback_chain(&solo.font) {
        let second_font = match second.background {
            true => font::smaller_than(font.name).unwrap_or_else(|| font.clone()),
            false => font.clone(),
        };
        let lm = layout::layout(main, &font, width);
        let ls = layout::layout(second.text, &second_font, width);
        let mut rows = ls.rows(LINE_GAP);
        if !lm.is_empty() {
            rows += voice_gap(&ls, second.background, &lm) + lm.rows(LINE_GAP);
        }
        if rows <= height.max(1) {
            return (
                Fitted { layout: lm, font },
                Some(FittedSecond {
                    fitted: Fitted {
                        layout: ls,
                        font: second_font,
                    },
                    background: second.background,
                    sung: second.sung,
                    reveal: second.reveal,
                }),
            );
        }
    }

    (solo, None)
}

/// Blank rows between the second voice and the line.
fn voice_gap(second: &Layout, background: bool, main: &Layout) -> usize {
    if !background {
        return VOICE_GAP;
    }
    let below = second.lines.last().map_or(0, |l| l.below);
    let above = main.lines.first().map_or(0, |l| l.above);
    BACKING_GAP.saturating_sub(below + above).max(1)
}

/// Rows of glyph art for one voice, centred horizontally but not vertically —
/// the two voices are centred together, as one block.
fn block_rows(layout: &Layout, ink: &Ink, width: usize) -> Vec<Line<'static>> {
    let mut rows: Vec<Line<'static>> = Vec::new();

    for (i, vline) in layout.lines.iter().enumerate() {
        if i > 0 {
            for _ in 0..LINE_GAP {
                rows.push(Line::default());
            }
        }
        let pad = width.saturating_sub(vline.width) / 2;
        for row in 0..vline.height {
            let mut spans: Vec<Span<'static>> = Vec::new();
            if pad > 0 {
                spans.push(Span::raw(" ".repeat(pad)));
            }
            for (j, cell) in vline.cells.iter().enumerate() {
                if j > 0 && layout.tracking > 0 {
                    spans.push(Span::raw(" ".repeat(layout.tracking)));
                }
                let art = cell.rows.get(row).cloned().unwrap_or_default();
                let style = match cell.src < ink.sung {
                    true => ink.sung_style,
                    false => ink.rest,
                };
                // Not reached yet: hold the space, draw nothing in it.
                let art = match cell.src < ink.reveal {
                    true => pad_to(&art, cell.width),
                    false => " ".repeat(cell.width),
                };
                spans.push(Span::styled(art, style));
            }
            rows.push(Line::from(spans));
        }
    }

    rows
}

/// A plain character can be narrower than the cell holding it; pad so columns
/// stay aligned.
fn pad_to(s: &str, width: usize) -> String {
    let len = s.width();
    if len >= width {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(width - len))
    }
}

fn status_text(message: &str, width: usize, height: usize, theme: Theme) -> Text<'static> {
    vertically_centre(vec![centred(message, width, theme.dim)], height, (0, 0))
}

fn centred(text: &str, width: usize, style: Style) -> Line<'static> {
    let len = text.chars().count();
    let pad = width.saturating_sub(len) / 2;
    Line::from(vec![
        Span::raw(" ".repeat(pad)),
        Span::styled(text.to_string(), style),
    ])
}

/// Centre `rows` in `height`, as if the `overhang` rows at the top and the
/// bottom were not there — but never so far that they leave the screen.
fn vertically_centre(
    rows: Vec<Line<'static>>,
    height: usize,
    overhang: (usize, usize),
) -> Text<'static> {
    if rows.len() >= height {
        return Text::from(rows);
    }
    let (above, below) = overhang;
    let core = rows.len().saturating_sub(above + below);
    let pad = ((height - core) / 2)
        .saturating_sub(above)
        .min(height - rows.len());
    let mut out: Vec<Line<'static>> = Vec::with_capacity(height);
    out.extend(std::iter::repeat_n(Line::default(), pad));
    out.extend(rows);
    Text::from(out)
}
