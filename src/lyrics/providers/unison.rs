//! Unison: community-submitted lyrics, as TTML, LRC or plain text — whatever
//! was submitted.

use std::time::Duration;

use serde::Deserialize;

use super::Http;
use crate::lyrics::error::{Error, Result};
use crate::lyrics::format::{lrc, ttml};
use crate::lyrics::model::{Lyrics, Request};

const URL: &str = "https://unison.betterlyrics.org/lyrics";

#[derive(Deserialize, Default)]
pub(crate) struct Payload {
    #[serde(default)]
    data: Data,
}

#[derive(Deserialize, Default)]
struct Data {
    #[serde(default)]
    song: Option<String>,
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    lyrics: Option<String>,
    #[serde(default)]
    format: Option<String>,
}

pub async fn fetch(http: &Http, req: &Request) -> Result<Lyrics> {
    let query = req.query("song", "artist", "album", "duration");
    let payload: Payload = http.get_json(URL, &query, Duration::from_secs(8)).await?;
    decode(payload, req)
}

/// Unison answers with its closest record, which can be another song or
/// another version of this one.
pub(crate) fn decode(payload: Payload, req: &Request) -> Result<Lyrics> {
    let data = payload.data;
    if let Some(song) = data.song.as_deref() {
        let artist = data.artist.as_deref().unwrap_or_default();
        let artists: Vec<&str> = artist
            .split([',', '&'])
            .flat_map(|a| a.split(" feat. "))
            .map(str::trim)
            .collect();
        if !req.matches_track(song, &artists) {
            return Err(Error::NotFound);
        }
    }
    let text = data.lyrics.unwrap_or_default();
    if data.format.as_deref() == Some("ttml") {
        return ttml::parse(text.as_bytes());
    }
    lrc::parse(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(song: &str, artist: &str) -> Payload {
        let doc = format!(
            r#"{{"success":true,"data":{{"song":"{song}","artist":"{artist}","format":"lrc","lyrics":"[00:01.00]Shawty said"}}}}"#
        );
        serde_json::from_str(&doc).unwrap()
    }

    #[test]
    fn another_version_is_not_this_track() {
        let req = Request {
            title: "Rover (feat. Lil Tecca)".into(),
            artist: "S1mba".into(),
            ..Default::default()
        };
        assert!(matches!(
            decode(answer("Rover (feat. DTG)", "S1mba feat. DTG"), &req),
            Err(Error::NotFound)
        ));
        let lyrics = decode(
            answer("Rover (feat. Lil Tecca)", "S1mba feat. Lil Tecca"),
            &req,
        )
        .unwrap();
        assert_eq!(lyrics.synced.len(), 1);
    }
}
