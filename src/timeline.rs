use std::ops::Range;

use crate::lrc::{Lyrics, Word};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Position {
    /// Playback is before the first timestamp; the intro is still running.
    Intro { until: f64 },
    /// `index` into [`Lyrics::lines`].
    Line { index: usize },
    /// Past the end of the last line.
    Outro,
}

/// Laid out whole and revealed a syllable at a time: laying out only the sung
/// syllables would make the word crawl as it grew.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveWord {
    /// Char range of the whole word in [`crate::lrc::Line::text`].
    pub range: Range<usize>,
    /// End of the syllable reached so far, as a char index into the line.
    pub sung_to: usize,
}

impl ActiveWord {
    /// How many of the word's characters have been reached.
    pub fn revealed(&self) -> usize {
        self.sung_to.saturating_sub(self.range.start)
    }
}

/// The shortest break in the middle of a song that is counted down; anything
/// shorter keeps the last line on screen.
pub const MIN_BREAK: f64 = 5.0;

#[derive(Debug, Clone)]
pub struct Timeline {
    lyrics: Lyrics,
}

impl Timeline {
    pub fn new(lyrics: Lyrics) -> Self {
        Self { lyrics }
    }

    pub fn lyrics(&self) -> &Lyrics {
        &self.lyrics
    }

    pub fn len(&self) -> usize {
        self.lyrics.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lyrics.lines.is_empty()
    }

    pub fn line(&self, index: usize) -> Option<&crate::lrc::Line> {
        self.lyrics.lines.get(index)
    }

    /// Which line covers `pos`. O(log n) — the display asks this ~30 times a
    /// second, and a long song is a few hundred lines.
    pub fn locate(&self, pos: f64) -> Position {
        let lines = &self.lyrics.lines;
        let Some(first) = lines.first() else {
            return Position::Outro;
        };
        if pos < first.start {
            return Position::Intro { until: first.start };
        }
        // Index of the last line whose start is <= pos.
        let idx = lines.partition_point(|l| l.start <= pos) - 1;
        let line = &lines[idx];
        if idx + 1 == lines.len() && pos >= line.end {
            return Position::Outro;
        }
        Position::Line { index: idx }
    }

    /// The wordless stretch `pos` is in, as when it began and when the next
    /// line starts: the intro, a blank line, or a word-timed line that has
    /// finished, when the break is at least [`MIN_BREAK`].
    pub fn wait(&self, pos: f64) -> Option<(f64, f64)> {
        let lines = &self.lyrics.lines;
        let first = lines.first()?;
        if pos < first.start {
            return Some((0.0, first.start));
        }
        let idx = lines.partition_point(|l| l.start <= pos) - 1;
        let (line, next) = (&lines[idx], lines.get(idx + 1)?);
        let start = match line.is_blank() && line.secondary.is_empty() {
            true => line.start,
            false => line.words.last().map(|w| w.end).filter(|e| e.is_finite())?,
        };
        let quiet = pos >= start && self.secondary(idx, pos).is_none();
        (quiet && next.start - start >= MIN_BREAK).then_some((start, next.start))
    }

    /// Windowed rather than tied to the line, since a second voice rarely lines
    /// up with it; where two overlap the most recent wins, as in
    /// [`Timeline::locate`].
    pub fn secondary(&self, index: usize, pos: f64) -> Option<&crate::lrc::Secondary> {
        self.lyrics
            .lines
            .get(index)?
            .secondary
            .iter()
            .rev()
            .find(|s| pos >= s.start && pos < s.display_end())
    }

    /// `None` before the first word. In a gap between words the previous word
    /// is held: flashing through real gaps would be worse than holding.
    pub fn active_word(&self, index: usize, pos: f64) -> Option<ActiveWord> {
        let line = self.lyrics.lines.get(index)?;
        active_word_in(&line.text, &line.words, pos)
    }

    /// [`Timeline::active_word`] for the second voice; `None` for a voice
    /// without word timings, which is drawn whole.
    pub fn second_active_word(&self, index: usize, pos: f64) -> Option<ActiveWord> {
        let s = self.secondary(index, pos)?;
        active_word_in(&s.text, &s.words, pos)
    }

    /// How much of the line has been sung, a whole word at a time: a word
    /// counts from its first syllable. 0 for a line without word timings.
    pub fn sung_chars(&self, index: usize, pos: f64) -> usize {
        self.active_word(index, pos).map_or(0, |w| w.range.end)
    }

    /// [`Timeline::sung_chars`] for the second voice.
    pub fn second_sung_chars(&self, index: usize, pos: f64) -> usize {
        self.second_active_word(index, pos)
            .map_or(0, |w| w.range.end)
    }
}

/// The word being sung in a voice with these word timings. See
/// [`Timeline::active_word`].
fn active_word_in(text: &str, words: &[Word], pos: f64) -> Option<ActiveWord> {
    let started = words.partition_point(|w| w.start <= pos);
    if started == 0 {
        return None;
    }
    let cur = started - 1;
    Some(ActiveWord {
        range: crate::lrc::word_bounds(text, words, cur)?,
        sung_to: words[cur].range.end,
    })
}
