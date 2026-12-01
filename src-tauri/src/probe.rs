use reqwest::{Client, StatusCode};
use std::time::{Duration, Instant};
use tokio::{task::JoinSet, time::timeout};

async fn check(client: &Client, url: &str, expected: StatusCode) -> Result<(), String> {
    let response = client.get(url).send().await.map_err(|error| error.to_string())?;
    if response.status() != expected {
        return Err(format!("{url}: unexpected HTTP {}", response.status()));
    }
    Ok(())
}

async fn sample(client: Client, start: Instant) -> Result<Duration, String> {
    tokio::try_join!(
        check(&client, "https://www.youtube.com/generate_204", StatusCode::NO_CONTENT),
        check(&client, "https://discord.com/api/v10/gateway", StatusCode::OK),
    )?;
    Ok(start.elapsed())
}

pub async fn connection(limit: Duration) -> Result<Option<Duration>, String> {
    let client = Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())?;

    let start = Instant::now();
    timeout(limit, async {
        let mut rounds = JoinSet::new();
        for _ in 0..3 {
            rounds.spawn(sample(client.clone(), start));
        }
        let mut passed = None;
        let mut failed = false;
        while let Some(result) = rounds.join_next().await {
            match result.map_err(|error| error.to_string())? {
                Ok(elapsed) => {
                    if let Some(first) = passed {
                        return Ok(Some(elapsed.max(first)));
                    }
                    passed = Some(elapsed);
                }
                Err(error) if failed => return Err(error),
                Err(_) => failed = true,
            }
        }
        Err("Fewer than two rounds reached both services".into())
    }).await.unwrap_or(Ok(None))
}
