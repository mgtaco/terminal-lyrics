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
    /// finished, when the break is at least [`MIN_BREAK`] and no second voice
    /// is singing in it.
    pub fn wait(&self, pos: f64) -> Option<(f64, f64)> {
        let lines = &self.lyrics.lines;
        let first = lines.first()?;
        let quiet = self.secondary(pos).is_none();
        if pos < first.start {
            return quiet.then_some((0.0, first.start));
        }
        let idx = lines.partition_point(|l| l.start <= pos) - 1;
        let (line, next) = (&lines[idx], lines.get(idx + 1)?);
        let start = match line.is_blank() {
            true => line.start,
            false => line.words.last().map(|w| w.end).filter(|e| e.is_finite())?,
        };
        (quiet && pos >= start && next.start - start >= MIN_BREAK).then_some((start, next.start))
    }

    /// The line being sung at `pos`, if it has any words.
    pub fn line_up(&self, pos: f64) -> Option<usize> {
        match self.locate(pos) {
            Position::Line { index } if !self.lyrics.lines[index].is_blank() => Some(index),
            _ => None,
        }
    }

    /// The line to lay out at `pos`, and whether to ink it. Uninked, it only
    /// places a second voice singing outside its line, so the voice sits where
    /// it would over a line and does not jump when one comes in: over its own
    /// line when that is still to come, else the one it is singing past.
    pub fn placed(&self, pos: f64) -> Option<(usize, bool)> {
        let up = self.line_up(pos);
        match (up, self.voice_line(pos)) {
            (Some(index), _) if !self.gave_way(index, pos) => Some((index, true)),
            (Some(index), Some(own)) if own > index => Some((own, false)),
            (Some(index), _) => Some((index, false)),
            (None, own) => own.map(|own| (own, false)),
        }
    }

    /// The second voice singing at `pos`, whichever line it was written
    /// against: a backing vocal can come in before its line, or after it is
    /// over. Where two overlap the most recent wins, as in
    /// [`Timeline::locate`].
    pub fn secondary(&self, pos: f64) -> Option<&crate::lrc::Secondary> {
        self.singing(pos).map(|(_, s)| s)
    }

    /// The line the voice singing at `pos` was written against, to lay it out
    /// over when no line of its own is up.
    pub fn voice_line(&self, pos: f64) -> Option<usize> {
        self.singing(pos).map(|(index, _)| index)
    }

    fn singing(&self, pos: f64) -> Option<(usize, &crate::lrc::Secondary)> {
        let mut found: Option<(usize, &crate::lrc::Secondary)> = None;
        // Strictly later, so a voice carried onto the lines after its own is
        // found on its own line.
        for (index, s) in self.voices() {
            if pos >= s.start
                && pos < s.display_end()
                && found.is_none_or(|(_, f)| s.start > f.start)
            {
                found = Some((index, s));
            }
        }
        found
    }

    fn voices(&self) -> impl Iterator<Item = (usize, &crate::lrc::Secondary)> {
        self.lyrics
            .lines
            .iter()
            .enumerate()
            .flat_map(|(index, l)| l.secondary.iter().map(move |s| (index, s)))
    }

    /// The line's own words are over and a voice that runs past them has come
    /// in, so only that voice is drawn from here on. Holding the line under it
    /// would read as the line being sung again.
    pub fn gave_way(&self, index: usize, pos: f64) -> bool {
        let Some(line) = self.lyrics.lines.get(index) else {
            return false;
        };
        let Some(end) = line.words.last().map(|w| w.end).filter(|e| e.is_finite()) else {
            return false;
        };
        pos >= end
            && self
                .voices()
                .any(|(_, s)| s.start <= pos && s.display_end() > end)
    }

    /// `None` before the first word. In a gap between words the previous word
    /// is held: flashing through real gaps would be worse than holding.
    pub fn active_word(&self, index: usize, pos: f64) -> Option<ActiveWord> {
        let line = self.lyrics.lines.get(index)?;
        active_word_in(&line.text, &line.words, pos)
    }

    /// [`Timeline::active_word`] for the second voice; `None` for a voice
    /// without word timings, which is drawn whole.
    pub fn second_active_word(&self, pos: f64) -> Option<ActiveWord> {
        let s = self.secondary(pos)?;
        active_word_in(&s.text, &s.words, pos)
    }

    /// How much of the line has been sung, one timed word or syllable at a
    /// time. 0 for a line without word timings.
    pub fn sung_chars(&self, index: usize, pos: f64) -> usize {
        self.active_word(index, pos).map_or(0, |w| w.sung_to)
    }

    /// [`Timeline::sung_chars`] for the second voice.
    pub fn second_sung_chars(&self, pos: f64) -> usize {
        self.second_active_word(pos).map_or(0, |w| w.sung_to)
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
