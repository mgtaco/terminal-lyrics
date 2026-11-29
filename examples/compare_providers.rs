//! What each provider has for the playing track, one line per provider.
//! `cargo run --example compare_providers -- [player]`.
use std::sync::Arc;

use terminal_lyrics::config;
use terminal_lyrics::lyrics::{self, Engine, Outcome, Provider, Source, cache::Cache};
use terminal_lyrics::player::Session;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let session = Session::open().await?;
    let name = session.resolve(std::env::args().nth(1).as_deref()).await?;
    let Some(track) = session.connect(&name).await?.track().await else {
        anyhow::bail!("{name} has no track loaded");
    };
    println!("{}  ({name})", track.label());

    // Each provider has its own cache entry, so asking them one at a time
    // leaves the app's pick for the track as it was.
    let engine = Arc::new(Engine::new(Cache::new(config::cache_dir()))?);
    let lookups: Vec<_> = Provider::DEFAULT_ORDER
        .into_iter()
        .map(|p| {
            let (engine, track) = (engine.clone(), track.clone());
            (
                p,
                tokio::spawn(async move { lyrics::lookup(&engine, &[p], &track, true).await }),
            )
        })
        .collect();

    for (provider, lookup) in lookups {
        let summary = match lookup.await? {
            Ok(Outcome::Found(found)) => {
                let lines = found.answer.as_ref().map_or(&[][..], |a| &a.lyrics.synced);
                let words = lines.iter().filter(|l| !l.words.is_empty()).count();
                let background = lines.iter().filter(|l| l.background).count();
                let cached = matches!(found.source, Source::Provider { cached: true, .. });
                format!(
                    "{} lines, {words} word-timed, {background} background{}",
                    lines.len(),
                    if cached { "  (cached)" } else { "" }
                )
            }
            Ok(Outcome::Missing) => "nothing".into(),
            Err(e) => format!("error: {e}"),
        };
        println!("{:<13} {summary}", provider.name());
    }
    Ok(())
}
