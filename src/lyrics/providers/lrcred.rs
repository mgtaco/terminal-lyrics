//! lrc.red: an open catalogue keyed by ISRC, with Apple Music's word-timed TTML
//! for much of it. Search for the recording, then fetch its TTML. Files a model
//! timed are skipped: whole passages of them land a second or more off.

use std::time::Duration;

use serde::Deserialize;

use super::Http;
use crate::lyrics::error::{Error, Result};
use crate::lyrics::format::ttml;
use crate::lyrics::model::{Lyrics, Request};

const SEARCH_URL: &str = "https://lrc.red/search.json";
const SONG_URL: &str = "https://lrc.red/s/";
const TIMEOUT: Duration = Duration::from_secs(6);

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Search {
    #[serde(default)]
    hits: Option<Vec<Hit>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Hit {
    #[serde(default)]
    isrc: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
}

pub async fn fetch(http: &Http, req: &Request) -> Result<Lyrics> {
    let isrc = match search(http, req, &format!("{} {}", req.title, req.artist)).await? {
        Some(isrc) => isrc,
        // Search wants every word, so an artist the player names differently
        // ("Ms. Lauryn Hill") finds nothing; the title alone still does.
        None => search(http, req, &req.title)
            .await?
            .ok_or(Error::NotFound)?,
    };
    let doc = http
        .get(&format!("{SONG_URL}{isrc}.ttml"), &[], TIMEOUT)
        .await?;
    decode(&doc)
}

async fn search(http: &Http, req: &Request, q: &str) -> Result<Option<String>> {
    let query = vec![("q".to_string(), q.to_string())];
    let found: Search = http.get_json(SEARCH_URL, &query, TIMEOUT).await?;
    Ok(best(found.hits.as_deref().unwrap_or_default(), req).map(str::to_string))
}

/// The closest-length hit that is this track. Search ranks a live cut or a
/// remix next to the studio recording.
pub(crate) fn best<'a>(hits: &'a [Hit], req: &Request) -> Option<&'a str> {
    let mut best: Option<(&Hit, i64)> = None;
    for hit in hits {
        let (Some(isrc), Some(title)) = (hit.isrc.as_deref(), hit.title.as_deref()) else {
            continue;
        };
        let seconds = hit.duration.unwrap_or(0.0).round() as i64;
        let artist = hit.artist.as_deref().unwrap_or_default();
        let artists: Vec<&str> = artist.split([',', '&']).map(str::trim).collect();
        if !valid_isrc(isrc)
            || !req.matches_duration(seconds)
            || !req.matches_track(title, &artists)
        {
            continue;
        }
        let gap = req.duration_gap(seconds);
        if best.is_none_or(|(_, g)| gap < g) {
            best = Some((hit, gap));
        }
    }
    best.and_then(|(hit, _)| hit.isrc.as_deref())
}

/// It goes into the URL path.
fn valid_isrc(isrc: &str) -> bool {
    isrc.len() == 12 && isrc.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub(crate) fn decode(doc: &[u8]) -> Result<Lyrics> {
    if timed_by_model(doc) {
        return Err(Error::NotFound);
    }
    ttml::parse(doc)
}

/// The root `<tt>` carries `lrc:byModel="true"` when a model did the timing.
fn timed_by_model(doc: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&doc[..doc.len().min(4096)]);
    head.find("<tt")
        .and_then(|start| head[start..].find('>').map(|end| &head[start..start + end]))
        .is_some_and(|root| root.contains("byModel=\"true\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(isrc: &str, title: &str, artist: &str, duration: f64) -> Hit {
        Hit {
            isrc: Some(isrc.into()),
            title: Some(title.into()),
            artist: Some(artist.into()),
            duration: Some(duration),
        }
    }

    #[test]
    fn picks_this_recording_at_the_closest_length() {
        let req = Request {
            title: "Paradise".into(),
            artist: "Coldplay".into(),
            duration: 279.0,
            ..Default::default()
        };
        let hits = vec![
            hit("GBAYE1101143", "Paradise", "Coldplay", 278.7),
            hit("GBAYE1202189", "Paradise (Live)", "Coldplay", 332.0),
            hit("TCAET2006097", "Paradise", "Someone Else", 279.0),
            hit("GBAYE1101454", "Paradise", "Coldplay", 284.0),
            hit("../../etc/xx", "Paradise", "Coldplay", 279.0),
        ];
        assert_eq!(best(&hits, &req), Some("GBAYE1101143"));
    }

    #[test]
    fn a_title_only_search_still_needs_the_artist() {
        let req = Request {
            title: "Ex-Factor".into(),
            artist: "Ms. Lauryn Hill".into(),
            duration: 326.5,
            ..Default::default()
        };
        let hits = vec![
            hit("USUM72216248", "Ex Factor", "Someone Else", 326.0),
            hit("USSM19803104", "Ex-Factor", "Lauryn Hill", 326.533),
        ];
        assert_eq!(best(&hits, &req), Some("USSM19803104"));
    }

    #[test]
    fn a_featured_artist_still_matches() {
        let req = Request {
            title: "Something Just Like This".into(),
            artist: "Coldplay".into(),
            ..Default::default()
        };
        let hits = vec![hit(
            "USQX91700278",
            "Something Just Like This",
            "The Chainsmokers, Coldplay",
            247.0,
        )];
        assert_eq!(best(&hits, &req), Some("USQX91700278"));
    }

    const DOC: &str = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:lrc="http://lrc.red/lyric-ttml-internal" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" lrc:timing="Word" xml:lang="en"><head><metadata><ttm:agent type="person" xml:id="v1"/></metadata></head><body dur="10.000"><div begin="1.000" end="3.000" lrc:songPart="Verse"><p begin="1.000" end="3.000" lrc:key="L1" ttm:agent="v1"><span begin="1.000" end="1.500">one</span> <span begin="1.500" end="3.000">two</span></p></div></body></tt>"#;

    #[test]
    fn hand_timed_files_parse_word_by_word() {
        let lyrics = decode(DOC.as_bytes()).unwrap();
        assert_eq!(lyrics.synced.len(), 1);
        assert_eq!(lyrics.synced[0].text, "one two");
        assert_eq!(lyrics.synced[0].words.len(), 2);
        assert_eq!(lyrics.synced[0].words[1].start, 1.5);
    }

    #[test]
    fn model_timed_files_are_skipped() {
        let doc = DOC.replacen("<tt ", r#"<tt lrc:byModel="true" "#, 1);
        assert!(decode(doc.as_bytes()).unwrap_err().is_not_found());
        assert!(!timed_by_model(b"<tt><p>byModel=\"true\"</p></tt>"));
    }
}
