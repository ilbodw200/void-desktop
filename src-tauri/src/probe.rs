use reqwest::{Client, StatusCode};
use std::time::{Duration, Instant};

async fn check(client: &Client, url: &str, expected: StatusCode) -> Result<Duration, String> {
    let start = Instant::now();
    let response = client.get(url).send().await.map_err(|error| error.to_string())?;
    if response.status() != expected {
        return Err(format!("{url}: unexpected HTTP {}", response.status()));
    }
    Ok(start.elapsed())
}

async fn sample(client: &Client) -> Result<Duration, String> {
    let (youtube, discord) = tokio::try_join!(
        check(client, "https://www.youtube.com/generate_204", StatusCode::NO_CONTENT),
        check(client, "https://discord.com/api/v10/gateway", StatusCode::OK),
    )?;
    Ok(youtube.max(discord))
}

pub async fn connection() -> Result<Duration, String> {
    let client = Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())?;

    let mut pending = tokio::task::JoinSet::new();
    for _ in 0..3 {
        let client = client.clone();
        pending.spawn(async move { sample(&client).await });
    }

    let mut first = None::<Duration>;
    let mut failures = 0;
    while let Some(result) = pending.join_next().await {
        match result.map_err(|error| error.to_string()).and_then(|sample| sample) {
            Ok(latency) => {
                if let Some(first) = first {
                    return Ok((first + latency) / 2);
                }
                first = Some(latency);
            }
            Err(error) => {
                failures += 1;
                if failures == 2 {
                    return Err(error);
                }
            }
        }
    }
    Err("Fewer than two rounds reached both services".into())
}
