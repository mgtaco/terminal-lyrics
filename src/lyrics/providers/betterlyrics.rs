//! Better Lyrics: Apple Music's TTML, word-timed with voices and backing
//! vocals, from the server behind the Better Lyrics browser extension.

use std::time::Duration;

use serde::Deserialize;

use super::Http;
use crate::lyrics::error::{Error, Result};
use crate::lyrics::format::ttml;
use crate::lyrics::model::{Lyrics, Request};

const URL: &str = "https://lyrics-api.boidu.dev/getLyrics";
const ITUNES_URL: &str = "https://itunes.apple.com/search";
const TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Deserialize)]
struct Payload {
    #[serde(default)]
    ttml: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Search {
    #[serde(default)]
    results: Option<Vec<AppleTrack>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppleTrack {
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    collection_name: Option<String>,
    #[serde(default)]
    track_time_millis: Option<i64>,
}

pub async fn fetch(http: &Http, req: &Request) -> Result<Lyrics> {
    match ask(http, req).await {
        // Its cache is keyed on Apple's spelling, which the player may not
        // share: Spotify's "Ms. Lauryn Hill" is Apple's "Lauryn Hill".
        Err(Error::Uncached) => match apple_spelling(http, req).await {
            Some(apple) if apple != *req => ask(http, &apple).await,
            _ => Err(Error::Uncached),
        },
        other => other,
    }
}

async fn ask(http: &Http, req: &Request) -> Result<Lyrics> {
    let query = req.query("s", "a", "al", "d");
    let payload: Payload = http.get_json(URL, &query, TIMEOUT).await?;
    match payload.ttml.filter(|t| !t.is_empty()) {
        Some(doc) => ttml::parse(doc.as_bytes()),
        None => Err(Error::NotFound),
    }
}

/// The track as Apple Music names it, from its public search; `None` when the
/// search fails or has no match.
async fn apple_spelling(http: &Http, req: &Request) -> Option<Request> {
    let query = vec![
        ("term".to_string(), format!("{} {}", req.title, req.artist)),
        ("entity".to_string(), "song".to_string()),
        ("limit".to_string(), "10".to_string()),
    ];
    let found: Search = http.get_json(ITUNES_URL, &query, TIMEOUT).await.ok()?;
    best(found.results.as_deref().unwrap_or_default(), req)
}

/// The closest-length result that is this track, as a request in Apple's names.
pub(crate) fn best(tracks: &[AppleTrack], req: &Request) -> Option<Request> {
    let mut best: Option<(&AppleTrack, i64)> = None;
    for track in tracks {
        let seconds = (track.track_time_millis.unwrap_or(0) as f64 / 1000.0).round() as i64;
        let artist = track.artist_name.as_deref().unwrap_or_default();
        let artists: Vec<&str> = artist.split([',', '&']).map(str::trim).collect();
        if !req.matches_duration(seconds)
            || !req.matches_track(track.track_name.as_deref().unwrap_or_default(), &artists)
        {
            continue;
        }
        let gap = req.duration_gap(seconds);
        if best.is_none_or(|(_, g)| gap < g) {
            best = Some((track, gap));
        }
    }
    let (track, _) = best?;
    Some(Request {
        title: track.track_name.clone()?,
        artist: track.artist_name.clone()?,
        album: track.collection_name.clone().unwrap_or_default(),
        duration: track.track_time_millis? as f64 / 1000.0,
        ..req.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str, artist: &str, album: &str, ms: i64) -> AppleTrack {
        AppleTrack {
            track_name: Some(name.into()),
            artist_name: Some(artist.into()),
            collection_name: Some(album.into()),
            track_time_millis: Some(ms),
        }
    }

    #[test]
    fn apple_names_the_track_its_own_way() {
        let req = Request {
            title: "Doo Wop (That Thing)".into(),
            artist: "Ms. Lauryn Hill".into(),
            album: "The Miseducation of Lauryn Hill".into(),
            duration: 320.27,
            ..Default::default()
        };
        let tracks = vec![
            track(
                "Doo Wop (That Thing)",
                "Lauryn Hill",
                "Doo Wop - EP",
                241_000,
            ),
            track("Doo Wop (That Thing)", "Someone Else", "Covers", 320_000),
            track(
                "Doo Wop (That Thing)",
                "Lauryn Hill",
                "The Miseducation of Lauryn Hill",
                320_267,
            ),
        ];
        let apple = best(&tracks, &req).unwrap();
        assert_eq!(apple.artist, "Lauryn Hill");
        assert_eq!(apple.album, "The Miseducation of Lauryn Hill");
        assert_eq!(apple.duration, 320.267);
    }

    #[test]
    fn no_match_means_no_retry() {
        let req = Request {
            title: "Hello".into(),
            artist: "Adele".into(),
            duration: 295.0,
            ..Default::default()
        };
        assert!(best(&[track("Hello", "Someone Else", "", 295_000)], &req).is_none());
    }
}
