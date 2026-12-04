//! Line lookup and word stepping, especially at boundaries.

use terminal_lyrics::lrc;
use terminal_lyrics::timeline::{Position, Timeline};

fn tl(src: &str) -> Timeline {
    Timeline::new(lrc::parse(src))
}

const SONG: &str = "\
[00:10.00]first line
[00:20.00]second line
[00:30.00]third line
";

#[test]
fn before_the_first_line_is_the_intro() {
    let t = tl(SONG);
    assert_eq!(t.locate(0.0), Position::Intro { until: 10.0 });
    assert_eq!(t.locate(9.999), Position::Intro { until: 10.0 });
}

#[test]
fn a_line_starts_exactly_on_its_timestamp() {
    let t = tl(SONG);
    assert_eq!(t.locate(10.0), Position::Line { index: 0 });
    assert_eq!(t.locate(19.999), Position::Line { index: 0 });
    assert_eq!(t.locate(20.0), Position::Line { index: 1 });
}

#[test]
fn the_last_line_expires_instead_of_hanging_forever() {
    let t = tl(SONG);
    assert_eq!(t.locate(30.0), Position::Line { index: 2 });
    let end = t.line(2).unwrap().end;
    assert!(end.is_finite() && end > 30.0);
    assert_eq!(t.locate(end + 0.1), Position::Outro);
}

#[test]
fn empty_lyrics_never_panic() {
    let t = tl("");
    assert!(t.is_empty());
    assert_eq!(t.locate(0.0), Position::Outro);
    assert_eq!(t.sung_chars(0, 5.0), 0);
    assert_eq!(t.sung_chars(99, 5.0), 0);
}

#[test]
fn line_level_lyrics_have_nothing_to_step_on() {
    // No guessing from character counts: without word timings nothing is sung.
    let t = tl(SONG);
    assert_eq!(t.sung_chars(0, 15.0), 0);
    assert_eq!(t.sung_chars(0, 19.9), 0);
}

#[test]
fn the_sung_part_steps_a_whole_word_at_a_time() {
    let t = tl("[00:12.00]<00:12.00>Hello <00:12.50>there <00:13.20>world\n[00:20.00]next\n");
    assert!(t.lyrics().has_word_timings());

    assert_eq!(
        t.sung_chars(0, 12.0),
        5,
        "\"Hello\" whole as soon as it starts"
    );
    assert_eq!(t.sung_chars(0, 12.49), 5);
    assert_eq!(t.sung_chars(0, 12.5), 11, "then \"there\"");
    assert_eq!(t.sung_chars(0, 12.85), 11, "and nothing in between");
    let len = t.line(0).unwrap().char_len();
    assert_eq!(t.sung_chars(0, 13.2), len);
    assert_eq!(t.sung_chars(0, 19.9), len, "never beyond the line");
}

#[test]
fn blank_gap_lines_have_nothing_sung() {
    let t = tl("[00:10.00]words here\n[00:12.00]\n[00:15.00]more words\n");
    let gap = 1;
    assert!(t.line(gap).unwrap().is_blank());
    assert_eq!(t.sung_chars(gap, 13.0), 0);
}

#[test]
fn repeated_chorus_lines_are_located_independently() {
    let t = tl("[00:30.00][01:10.00]chorus\n[00:35.00]verse\n");
    assert_eq!(t.locate(31.0), Position::Line { index: 0 });
    assert_eq!(t.locate(36.0), Position::Line { index: 1 });
    assert_eq!(t.locate(71.0), Position::Line { index: 2 });
    assert_eq!(t.line(2).unwrap().text, "chorus");
}

const WORDED: &str = "[00:10.00]<00:10.00>one<00:10.50> <00:11.00>two<00:11.50> <00:12.00>three<00:12.90>\n[00:20.00]after\n";

#[test]
fn the_active_word_tracks_the_position() {
    let t = tl(WORDED);
    let word = |pos: f64| {
        t.active_word(0, pos).map(|w| {
            t.line(0)
                .unwrap()
                .text
                .chars()
                .skip(w.range.start)
                .take(w.range.len())
                .collect::<String>()
        })
    };
    assert_eq!(word(9.9), None, "nothing before the line starts");
    assert_eq!(word(10.0).as_deref(), Some("one"));
    assert_eq!(word(10.4).as_deref(), Some("one"));
    assert_eq!(word(11.0).as_deref(), Some("two"));
    assert_eq!(word(12.5).as_deref(), Some("three"));
}

#[test]
fn a_gap_between_words_holds_the_previous_one() {
    // "one" ends at 10.5 but "two" starts at 11.0. Blanking the screen through
    // that half second would read as a flicker, so the word is held.
    let t = tl(WORDED);
    let word = t.active_word(0, 10.75).expect("should hold a word");
    let text: String = t
        .line(0)
        .unwrap()
        .text
        .chars()
        .skip(word.range.start)
        .take(word.range.len())
        .collect();
    assert_eq!(text, "one");
}

#[test]
fn a_line_without_word_tags_has_no_active_word() {
    // The per-line fallback the display relies on: such a line must be shown
    // whole rather than disappearing.
    let t = tl(WORDED);
    assert!(t.line(1).unwrap().words.is_empty());
    assert_eq!(t.active_word(1, 21.0), None);
}

const SYLLABLES: &str =
    "[00:10.00]<00:10.00>be<00:10.40>lieve<00:10.90> <00:11.00>it<00:11.40>\n[00:20.00]after\n";

/// The part of the word that is inked: laid out whole, revealed as far as sung.
fn shown(t: &Timeline, pos: f64) -> Option<String> {
    let w = t.active_word(0, pos)?;
    Some(
        t.line(0)
            .unwrap()
            .text
            .chars()
            .skip(w.range.start)
            .take(w.revealed())
            .collect(),
    )
}

#[test]
fn a_syllable_timed_word_builds_up_instead_of_being_replaced() {
    // The bug this pins: showing each timed span on its own puts "lieve" alone
    // on the screen, which is not a word.
    let t = tl(SYLLABLES);
    assert_eq!(shown(&t, 10.0).as_deref(), Some("be"));
    assert_eq!(shown(&t, 10.5).as_deref(), Some("believe"));
    // Held through the gap before the next word, still whole.
    assert_eq!(shown(&t, 10.95).as_deref(), Some("believe"));
    // A space ends the word: the next one starts from scratch.
    assert_eq!(shown(&t, 11.2).as_deref(), Some("it"));
}

#[test]
fn a_syllable_timed_word_is_sung_a_syllable_at_a_time() {
    let t = tl(SYLLABLES);
    assert_eq!(t.sung_chars(0, 10.0), 2, "\"be\"");
    assert_eq!(t.sung_chars(0, 10.39), 2, "and nothing in between");
    assert_eq!(t.sung_chars(0, 10.4), 7, "then \"lieve\"");
    assert_eq!(t.sung_chars(0, 11.2), 10);
}

/// A line with a backing vocal that comes in partway through it and stops
/// before it does — the usual shape.
const WITH_SECOND_VOICE: &str = "\
[00:10.00][end:00:20.00]first line
[00:12.00][bg:00:10.00][end:00:16.00](ooh ooh)
[00:20.00]second line
";

#[test]
fn a_second_voice_is_offered_only_while_it_is_singing() {
    let t = tl(WITH_SECOND_VOICE);
    assert!(
        matches!(t.locate(11.0), Position::Line { .. }),
        "the first line is up"
    );
    assert!(t.secondary(11.0).is_none(), "it has not come in yet");
    assert_eq!(t.secondary(13.0).map(|s| s.text.as_str()), Some("ooh ooh"));
    assert!(t.secondary(17.0).is_none(), "and it has stopped");
}

#[test]
fn a_background_vocal_running_into_the_next_line_is_not_cut_off() {
    let t = tl("[00:10.00]can you make it last forever?\n\
         [00:12.00][bg:00:10.00][end:00:14.00](can you?)\n\
         [00:13.00]i said i'm 'bout to go to war\n\
         [00:15.00][bg:00:13.00][end:00:16.00]('bout to)\n\
         [00:20.00]next\n");
    assert!(
        matches!(t.locate(13.5), Position::Line { .. }),
        "the second line is up"
    );
    assert_eq!(
        t.secondary(13.5).map(|s| s.text.as_str()),
        Some("can you?"),
        "still being sung over the new line"
    );
    assert!(t.secondary(14.5).is_none(), "gone once it is sung");
    assert_eq!(t.secondary(15.5).map(|s| s.text.as_str()), Some("'bout to"));
}

#[test]
fn a_very_short_background_phrase_is_held_long_enough_to_read() {
    // Apple times these to the syllable, so "(ooh)" can be a fifth of a second.
    // Drawn and pulled that fast it reads as a flicker rather than a voice.
    let t = tl("[00:10.00][end:00:20.00]a line\n\
         [00:12.00][bg:00:10.00][end:00:12.20](ooh)\n\
         [00:20.00]the next line\n");
    assert!(
        matches!(t.locate(12.5), Position::Line { .. }),
        "the line is up"
    );
    assert!(t.secondary(12.5).is_some(), "still up after its own end");
    assert!(t.secondary(13.5).is_none(), "but not indefinitely");
}

#[test]
fn a_background_vocal_without_word_timings_is_drawn_whole() {
    let t = tl(WITH_SECOND_VOICE);
    assert!(
        matches!(t.locate(13.0), Position::Line { .. }),
        "the first line is up"
    );
    let s = t.secondary(13.0).expect("the backing vocal is up");
    assert!(s.words.is_empty());
    assert_eq!(t.second_active_word(13.0), None);
    assert_eq!(t.second_sung_chars(13.0), 0);
}

/// A word-timed line with a word-timed backing vocal over it.
const WORD_TIMED_BACKGROUND: &str = "\
[00:10.000]<00:10.000>first <00:12.000>line <00:14.000>here<00:20.000>
[00:12.000][bg:00:10.000]<00:12.000>(ooh <00:13.000>yeah)<00:16.000>
[00:20.000]second line
";

#[test]
fn a_background_vocal_goes_word_by_word() {
    let t = tl(WORD_TIMED_BACKGROUND);
    assert!(
        matches!(t.locate(12.5), Position::Line { .. }),
        "the first line is up"
    );
    let s = t.secondary(12.5).expect("the backing vocal is up");
    assert_eq!(s.text, "ooh yeah", "the brackets are off");
    assert_eq!(second_word(&t, 12.5).as_deref(), Some("ooh"));
    assert_eq!(second_word(&t, 13.5).as_deref(), Some("yeah"));
}

/// Two word-timed voices singing over each other for two and a half seconds.
const WORD_TIMED_DUET: &str = "\
[00:10.000]<00:10.000>first <00:11.000>voice <00:12.500>here<00:14.000>
[00:11.500]<00:11.500>second <00:13.000>voice<00:16.000>
";

fn second_word(t: &Timeline, pos: f64) -> Option<String> {
    let s = t.secondary(pos)?;
    let w = t.second_active_word(pos)?;
    Some(
        s.text
            .chars()
            .skip(w.range.start)
            .take(w.range.len())
            .collect(),
    )
}

#[test]
fn a_duet_partner_goes_word_by_word_alongside_the_line() {
    let t = tl(WORD_TIMED_DUET);
    let Position::Line { index } = t.locate(12.0) else {
        panic!("the second voice has taken over")
    };
    assert_eq!(t.line(index).unwrap().text, "second voice");

    // Both voices are mid-phrase, each on its own word.
    assert_eq!(t.active_word(index, 12.0).map(|w| w.range), Some(0..6));
    assert_eq!(second_word(&t, 12.0).as_deref(), Some("voice"));
    assert_eq!(second_word(&t, 13.0).as_deref(), Some("here"));
    assert_eq!(t.active_word(index, 13.0).map(|w| w.range), Some(7..12));
}

#[test]
fn a_duet_partner_steps_to_its_own_word_timings() {
    let t = tl(WORD_TIMED_DUET);
    assert!(
        matches!(t.locate(13.25), Position::Line { .. }),
        "the second voice has taken over"
    );
    // Halfway through "here" (12.5 to 14.0), which is chars 12..16.
    assert_eq!(t.second_sung_chars(13.25), 16);
    // Its last word runs to when that voice stops, not to when it was cut off.
    let s = t.secondary(13.25).unwrap();
    assert!((s.words.last().unwrap().end - 14.0).abs() < 0.001);
}

#[test]
fn a_finished_line_gives_way_to_a_backing_vocal_that_comes_in_after_it() {
    let t = tl("[00:10.000]<00:10.000>first <00:12.000>line<00:14.000>
[00:15.000][bg:00:10.000]<00:15.000>(ooh)<00:17.000>
[00:25.000]next
");
    let Position::Line { index } = t.locate(15.5) else {
        panic!("the first line is up")
    };
    assert!(!t.gave_way(index, 13.0), "still being sung");
    assert!(!t.gave_way(index, 14.5), "nothing has come in yet");
    assert!(t.secondary(15.5).is_some());
    assert!(t.gave_way(index, 15.5), "only the backing vocal is singing");
    assert!(
        t.gave_way(index, 20.0),
        "and the line does not come back after"
    );
}

#[test]
fn a_line_holds_while_a_backing_vocal_inside_it_sings() {
    let t = tl(WORD_TIMED_BACKGROUND);
    let Position::Line { index } = t.locate(13.0) else {
        panic!("the first line is up")
    };
    assert!(!t.gave_way(index, 13.0));
    // The vocal is over at 16, before the line's last word ends at 20.
    assert!(!t.gave_way(index, 19.0));
}

#[test]
fn a_line_without_word_timings_never_gives_way() {
    let t = tl(WITH_SECOND_VOICE);
    let Position::Line { index } = t.locate(13.0) else {
        panic!("the first line is up")
    };
    assert!(!t.gave_way(index, 13.0));
}

#[test]
fn a_backing_vocal_sung_before_its_line_is_found() {
    let t = tl("[00:10.000]<00:10.000>first <00:11.000>line<00:12.000>
[00:20.000]<00:20.000>second <00:21.000>line<00:22.000>
[00:18.000][bg:00:20.000]<00:18.000>(ooh)<00:19.500>
");
    assert_eq!(t.wait(13.0), Some((12.0, 20.0)), "nothing is singing");
    assert_eq!(t.secondary(18.5).map(|s| s.text.as_str()), Some("ooh"));
    assert_eq!(t.wait(18.5), None, "the backing vocal is");
    assert_eq!(
        t.voice_line(18.5),
        Some(1),
        "written against the second line"
    );
    assert!(t.gave_way(0, 18.5), "the first line is not sung again");
    assert_eq!(t.wait(19.6), Some((12.0, 20.0)), "and the wait carries on");
}

#[test]
fn a_backing_vocal_in_the_intro_is_found() {
    let t = tl("[00:10.000]first line
[00:05.000][bg:00:10.000][end:00:07.000](ooh)
");
    assert_eq!(t.wait(3.0), Some((0.0, 10.0)));
    assert_eq!(t.locate(6.0), Position::Intro { until: 10.0 });
    assert_eq!(t.wait(6.0), None);
    assert_eq!(t.secondary(6.0).map(|s| s.text.as_str()), Some("ooh"));
    assert_eq!(t.voice_line(6.0), Some(0));
}

#[test]
fn an_untagged_backing_vocal_before_the_first_line_is_kept() {
    let t = tl("[00:10.000]first line
[00:05.000][bg][end:00:07.000](ooh)
");
    assert_eq!(t.secondary(6.0).map(|s| s.text.as_str()), Some("ooh"));
}

#[test]
fn a_voice_sung_before_its_line_is_placed_over_that_line() {
    // Laid over the finished line before it instead, a backing vocal jumps when
    // its own line comes in, since the two lines are not the same height.
    let t = tl(
        "[00:00.039]<00:00.039>la, la, la, la, la, la, la, la<00:05.896>
[00:06.176][bg:00:07.148][end:00:07.185]<00:06.176>(oh-oh)<00:07.185>
[00:07.148]<00:07.148>I had a dream<00:09.550>
",
    );
    assert_eq!(
        t.placed(5.0),
        Some((0, true)),
        "the first line is being sung"
    );
    assert_eq!(t.placed(6.0), Some((0, true)), "and held: the gap is short");
    assert_eq!(
        t.placed(6.5),
        Some((1, false)),
        "the vocal sits over its own"
    );
    assert_eq!(t.placed(7.16), Some((1, true)), "which comes in under it");
}

#[test]
fn a_voice_singing_past_its_line_stays_over_it() {
    let t = tl("[00:10.000]<00:10.000>first <00:12.000>line<00:14.000>
[00:15.000][bg:00:10.000]<00:15.000>(ooh)<00:17.000>
[00:25.000]next
");
    assert_eq!(t.placed(13.0), Some((0, true)));
    assert_eq!(t.placed(15.5), Some((0, false)));
}

#[test]
fn the_intro_is_a_wait_for_the_first_line() {
    let t = tl(SONG);
    assert_eq!(t.wait(0.0), Some((0.0, 10.0)));
    assert_eq!(t.wait(9.9), Some((0.0, 10.0)));
    assert_eq!(t.wait(10.0), None);
}

#[test]
fn a_long_blank_line_is_a_wait_and_a_short_one_is_not() {
    let t = tl("\
[00:10.00]first line
[00:14.00]
[00:30.00]after the solo
[00:33.00]
[00:35.00]soon after
");
    assert_eq!(t.wait(12.0), None, "a line is being sung");
    assert_eq!(t.wait(20.0), Some((14.0, 30.0)));
    assert_eq!(t.wait(34.0), None, "two seconds is too short to count down");
}

#[test]
fn a_finished_word_timed_line_waits_for_the_next() {
    let t = tl("\
[00:10.00]<00:10.00>one <00:10.50>two <00:11.00>
[00:30.00]<00:30.00>three <00:31.00>
");
    assert_eq!(t.wait(10.7), None, "still singing");
    assert_eq!(t.wait(20.0), Some((11.0, 30.0)));
}

#[test]
fn line_level_lyrics_never_wait_mid_song() {
    let t = tl(SONG);
    assert_eq!(t.wait(19.0), None);
}
