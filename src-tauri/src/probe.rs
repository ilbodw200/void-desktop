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

    let (first, second, third) = tokio::join!(sample(&client), sample(&client), sample(&client));
    let results = [first, second, third];
    let mut samples: Vec<_> = results.iter().filter_map(|result| result.as_ref().ok().copied()).collect();
    samples.sort_unstable();
    match samples.as_slice() {
        [first, second] => Ok(*first + (*second - *first) / 2),
        [_, median, _] => Ok(*median),
        _ => Err(results.into_iter().find_map(Result::err)
            .unwrap_or_else(|| "Fewer than two rounds reached both services".into())),
    }
}
