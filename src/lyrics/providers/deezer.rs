//! Deezer's lyrics, which Musixmatch times word by word, through the public
//! lrcmux API: it holds the Deezer session, so nothing here needs a key.

use std::time::Duration;

use serde::Deserialize;

use super::Http;
use crate::lyrics::error::{Error, Result};
use crate::lyrics::format::{MAX_LINES, MAX_WORDS};
use crate::lyrics::model::{Line, Lyrics, Request, Word, milliseconds, sort_lines, trim_words};

const URL: &str = "https://api.lrcmux.dev/get";
/// lrcmux looks the track up on Deezer before it can answer.
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Payload {
    #[serde(default)]
    track: Option<Track>,
    #[serde(default)]
    meta: Option<Meta>,
    #[serde(default)]
    lines: Option<Vec<SourceLine>>,
}

#[derive(Debug, Default, Deserialize)]
struct Track {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct Meta {
    #[serde(default)]
    instrumental: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
struct SourceLine {
    #[serde(default)]
    text: Option<String>,
    /// Milliseconds; absent when the lyrics are untimed.
    #[serde(default)]
    start: Option<i64>,
    #[serde(default)]
    end: Option<i64>,
    #[serde(default)]
    words: Option<Vec<SourceWord>>,
}

#[derive(Debug, Default, Deserialize)]
struct SourceWord {
    /// Carries its own trailing space.
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    start: Option<i64>,
    #[serde(default)]
    end: Option<i64>,
}

pub async fn fetch(http: &Http, req: &Request) -> Result<Lyrics> {
    let mut query = req.query("title", "artist", "album", "duration");
    query.push(("sources".into(), "deezer".into()));
    query.push(("format".into(), "json".into()));
    let payload: Payload = http.get_json(URL, &query, TIMEOUT).await?;
    decode(req, payload)
}

pub(crate) fn decode(req: &Request, payload: Payload) -> Result<Lyrics> {
    // lrcmux answers with its best guess, which can be another cut.
    let track = payload.track.unwrap_or_default();
    let artist = track.artist.unwrap_or_default();
    let artists: Vec<&str> = artist.split([',', '&']).map(str::trim).collect();
    let seconds = track.duration.unwrap_or(0.0).round() as i64;
    if !req.matches_duration(seconds)
        || !req.matches_track(track.title.as_deref().unwrap_or_default(), &artists)
    {
        return Err(Error::NotFound);
    }
    if payload.meta.and_then(|m| m.instrumental).unwrap_or(false) {
        return Ok(Lyrics {
            instrumental: true,
            ..Default::default()
        });
    }
    let source = payload.lines.unwrap_or_default();
    if source.len() > MAX_LINES {
        return Err(Error::TooLarge);
    }
    let mut synced = Vec::new();
    let mut plain = Vec::new();
    let mut count = 0;
    for line in source {
        let text = line.text.unwrap_or_default().trim().to_string();
        if text.is_empty() {
            continue;
        }
        plain.push(text.clone());
        let Some(start) = line.start.filter(|s| *s >= 0) else {
            continue;
        };
        let words: Vec<Word> = line
            .words
            .unwrap_or_default()
            .into_iter()
            .filter_map(|w| {
                Some(Word {
                    start: milliseconds(w.start.filter(|s| *s >= 0)?),
                    end: milliseconds(w.end.unwrap_or(0).max(0)),
                    text: w.text?,
                })
            })
            .collect();
        let words = trim_words(words);
        count += words.len();
        if count > MAX_WORDS {
            return Err(Error::TooLarge);
        }
        synced.push(Line {
            start: milliseconds(start),
            end: milliseconds(line.end.unwrap_or(0).max(0)),
            text,
            words,
            ..Default::default()
        });
    }
    sort_lines(&mut synced);
    Ok(Lyrics {
        synced,
        plain: plain.join("\n"),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> Request {
        Request {
            title: "Hello".into(),
            artist: "Adele".into(),
            duration: 295.5,
            ..Default::default()
        }
    }

    fn payload(json: &str) -> Payload {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn word_timed_lines_come_through() {
        let p = payload(
            r#"{"track":{"title":"Hello","artist":"Adele","duration":295},
                "meta":{"level":"word"},
                "lines":[{"text":"One two","start":6190,"end":10630,
                          "words":[{"text":"One ","start":6190,"end":8000},{"text":"two","start":8000,"end":10630}]}]}"#,
        );
        let lyrics = decode(&req(), p).unwrap();
        assert_eq!(lyrics.synced.len(), 1);
        assert_eq!(lyrics.synced[0].text, "One two");
        assert_eq!(lyrics.synced[0].words.len(), 2);
        assert_eq!(lyrics.synced[0].words[1].start, 8.0);
    }

    #[test]
    fn another_cut_is_a_miss() {
        let p = payload(
            r#"{"track":{"title":"Hello (Some Remix)","artist":"Adele","duration":250},
                "lines":[{"text":"One","start":1000}]}"#,
        );
        assert!(decode(&req(), p).unwrap_err().is_not_found());
    }

    #[test]
    fn untimed_lyrics_are_plain_text() {
        let p = payload(
            r#"{"track":{"title":"Hello","artist":"Adele","duration":296},
                "lines":[{"text":"One"},{"text":"Two"}]}"#,
        );
        let lyrics = decode(&req(), p).unwrap();
        assert!(lyrics.synced.is_empty());
        assert_eq!(lyrics.plain, "One\nTwo");
    }
}
