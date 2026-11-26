//! NetEase Cloud Music's web API, which needs no account. Its YRC is word-timed
//! and lands closer to Apple's timing than any other source measured; plain
//! LRC when a song has no YRC.

use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::Deserialize;

use super::Http;
use super::kugou::{span, tidy};
use crate::lyrics::error::{Error, Result};
use crate::lyrics::format::{MAX_LINES, MAX_WORDS, lrc};
use crate::lyrics::model::{Line, Lyrics, Request, Word, join_words, sort_lines, trim_words};

const SEARCH_URL: &str = "https://music.163.com/api/cloudsearch/pc";
const LYRIC_URL: &str = "https://music.163.com/api/song/lyric/v1";
const TIMEOUT: Duration = Duration::from_secs(6);

static YRC_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[([0-9]+),([0-9]+)\](.*)").expect("static regex"));
/// Only the stamp: a word's text may hold brackets of its own.
static YRC_STAMP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(([0-9]+),([0-9]+),[0-9]+\)").expect("static regex"));

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Search {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    result: Option<SearchResult>,
}

#[derive(Debug, Default, Deserialize)]
struct SearchResult {
    #[serde(default)]
    songs: Option<Vec<Song>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Song {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    ar: Option<Vec<Artist>>,
    /// Milliseconds.
    #[serde(default)]
    dt: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Artist {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Payload {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    yrc: Option<Text>,
    #[serde(default)]
    lrc: Option<Text>,
}

#[derive(Debug, Default, Deserialize)]
struct Text {
    #[serde(default)]
    lyric: Option<String>,
}

pub async fn fetch(http: &Http, req: &Request) -> Result<Lyrics> {
    let query = pairs(&[
        ("s", &format!("{} {}", req.title, req.artist)),
        ("type", "1"),
        ("offset", "0"),
        ("limit", "10"),
    ]);
    let search: Search = http.get_json(SEARCH_URL, &query, TIMEOUT).await?;
    answered(search.code)?;
    let songs = search.result.and_then(|r| r.songs).unwrap_or_default();
    let id = best(&songs, req).ok_or(Error::NotFound)?.to_string();
    let query = pairs(&[("id", &id), ("lv", "-1"), ("yv", "-1")]);
    let payload: Payload = http.get_json(LYRIC_URL, &query, TIMEOUT).await?;
    answered(payload.code)?;
    decode(req, payload)
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// A refusal comes back as HTTP 200 with another code in the body; taking it
/// for an empty answer would cache a miss.
fn answered(code: i64) -> Result<()> {
    match code {
        200 => Ok(()),
        other => Err(Error::invalid(format!("NetEase answered code {other}"))),
    }
}

/// The closest-length search result that is this track.
pub(crate) fn best(songs: &[Song], req: &Request) -> Option<i64> {
    let mut best: Option<(i64, i64)> = None;
    for song in songs {
        let seconds = (song.dt as f64 / 1000.0).round() as i64;
        let artists: Vec<&str> = song
            .ar
            .iter()
            .flatten()
            .filter_map(|a| a.name.as_deref())
            .collect();
        if song.id <= 0
            || !req.matches_duration(seconds)
            || !req.matches_track(song.name.as_deref().unwrap_or_default(), &artists)
        {
            continue;
        }
        let gap = req.duration_gap(seconds);
        if best.is_none_or(|(_, g)| gap < g) {
            best = Some((song.id, gap));
        }
    }
    best.map(|(id, _)| id)
}

pub(crate) fn decode(req: &Request, payload: Payload) -> Result<Lyrics> {
    let yrc = payload.yrc.and_then(|t| t.lyric).unwrap_or_default();
    let mut parsed = parse_yrc(&yrc)?;
    if parsed.synced.is_empty() {
        let text = payload.lrc.and_then(|t| t.lyric).unwrap_or_default();
        parsed = lrc::parse(without_credits(&text).as_bytes())?;
    }
    Ok(tidy(req, parsed))
}

/// The credits are JSON rows mixed in with the lyrics.
fn without_credits(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('{'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `[start,length](start,length,0)word…`, every stamp in milliseconds from the
/// start of the track.
pub(crate) fn parse_yrc(text: &str) -> Result<Lyrics> {
    let mut lines = Vec::new();
    let mut plain = Vec::new();
    let mut words = 0;
    for raw in text.lines() {
        let Some(found) = YRC_LINE.captures(raw.trim_end()) else {
            continue;
        };
        let Some((start, end)) = span(&found[1], &found[2]) else {
            continue;
        };
        let body = &found[3];
        let stamps: Vec<_> = YRC_STAMP.captures_iter(body).collect();
        let mut line = Line {
            start,
            end,
            ..Default::default()
        };
        for (i, stamp) in stamps.iter().enumerate() {
            let Some((from, to)) = span(&stamp[1], &stamp[2]) else {
                continue;
            };
            let text_start = stamp.get(0).map_or(0, |m| m.end());
            let text_end = stamps
                .get(i + 1)
                .and_then(|next| next.get(0))
                .map_or(body.len(), |m| m.start());
            line.words.push(Word {
                start: from,
                end: to,
                text: body[text_start..text_end].to_string(),
            });
        }
        line.words = trim_words(line.words);
        line.text = join_words(&line.words);
        if line.text.is_empty() {
            continue;
        }
        words += line.words.len();
        if lines.len() >= MAX_LINES || words > MAX_WORDS {
            return Err(Error::TooLarge);
        }
        plain.push(line.text.clone());
        lines.push(line);
    }
    sort_lines(&mut lines);
    Ok(Lyrics {
        synced: lines,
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

    fn song(id: i64, name: &str, artist: &str, ms: i64) -> Song {
        Song {
            id,
            name: Some(name.into()),
            ar: Some(vec![Artist {
                name: Some(artist.into()),
            }]),
            dt: ms,
        }
    }

    #[test]
    fn search_takes_this_recording_at_the_closest_length() {
        let songs = vec![
            song(1, "Hello (Some Remix)", "Someone", 292_545),
            song(2, "Hello", "Adele", 254_613),
            song(3, "Hello", "Adele", 299_000),
            song(4, "Hello", "Adele", 295_502),
        ];
        assert_eq!(best(&songs, &req()), Some(4));
    }

    #[test]
    fn yrc_words_keep_their_spaces_and_brackets() {
        let yrc = concat!(
            "{\"t\":0,\"c\":[{\"tx\":\"作词: \"},{\"tx\":\"Someone\"}]}\n",
            "[6190,4440](6190,2190,0)One (6190,540,0)(two) (8920,360,0)three\n",
            "[11770,1000](11770,500,0)four\n",
        );
        let lyrics = parse_yrc(yrc).unwrap();
        assert_eq!(lyrics.synced.len(), 2);
        let first = &lyrics.synced[0];
        assert_eq!(first.text, "One (two) three");
        assert_eq!(first.words.len(), 3);
        assert_eq!(first.words[1].text, "(two) ");
        assert_eq!(first.words[2].start, 8.92);
        assert!((first.end - 10.63).abs() < 1e-9);
    }

    #[test]
    fn lrc_is_the_fallback_without_its_credits() {
        let payload = Payload {
            code: 200,
            yrc: None,
            lrc: Some(Text {
                lyric: Some(
                    "{\"t\":0,\"c\":[{\"tx\":\"作曲: \"}]}\n[00:06.22]One two\n[00:11.32]Three\n"
                        .into(),
                ),
            }),
        };
        let lyrics = decode(&req(), payload).unwrap();
        assert_eq!(lyrics.synced.len(), 2);
        assert!(lyrics.synced[0].words.is_empty());
        assert_eq!(lyrics.synced[0].text, "One two");
    }

    #[test]
    fn a_refusal_is_an_error_not_a_miss() {
        assert!(answered(200).is_ok());
        assert!(!answered(-460).unwrap_err().is_not_found());
    }
}
