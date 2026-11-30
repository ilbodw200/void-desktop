use reqwest::Client;
use std::{net::{Ipv4Addr, SocketAddr}, sync::Arc, time::{Duration, Instant}};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::Semaphore,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

const PREFERRED_PORT: u16 = 5300;
const PROBE: &[u8] = b"\x00\x00\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x03com\x00\x00\x01\x00\x01";
const MIME: &str = "application/dns-message";

pub struct Resolver {
    task: JoinHandle<()>,
    pub latency: u64,
    pub address: SocketAddr,
}

impl Resolver {
    pub fn running(&self) -> bool { !self.task.is_finished() }
}

impl Drop for Resolver {
    fn drop(&mut self) { self.task.abort(); }
}

async fn forward(client: &Client, request: &[u8]) -> Result<Vec<u8>, String> {
    if request.len() < 12 || request[2] & 0x80 != 0 {
        return Err("Invalid DNS query".into());
    }
    let mut query = request.to_vec();
    query[..2].fill(0);
    for ip in ["1.1.1.1", "1.0.0.1"] {
        let Ok(response) = client.post(format!("https://{ip}/dns-query"))
            .header("Content-Type", MIME).header("Accept", MIME)
            .body(query.clone()).send().await else { continue };
        let Ok(mut response) = response.error_for_status() else { continue };
        let content_type = response.headers().get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()).unwrap_or_default();
        if content_type.split(';').next() != Some(MIME) {
            continue;
        }
        let mut bytes = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) if bytes.len() + chunk.len() <= u16::MAX as usize => bytes.extend(chunk),
                Ok(None) if bytes.len() >= 12 && bytes[..2] == [0, 0] && bytes[2] & 0x80 != 0 => {
                    bytes[..2].copy_from_slice(&request[..2]);
                    return Ok(bytes);
                }
                _ => break,
            }
        }
    }
    Err("Cloudflare did not return a valid DoH response".into())
}

fn dns_error(query: &[u8], truncated: bool) -> Vec<u8> {
    let mut response = query[..12].to_vec();
    response[2] = 0x80 | (query[2] & 0x79) | if truncated { 0x02 } else { 0 };
    response[3] = 0x80 | if truncated { 0 } else { 2 };
    response[4..12].fill(0);
    if query[4..6] == [0, 1] {
        let mut offset = 12;
        while let Some(&size) = query.get(offset) {
            if size == 0 {
                if let Some(question) = query.get(12..offset + 5) {
                    response[5] = 1;
                    response.extend_from_slice(question);
                }
                break;
            }
            if size > 63 || offset >= 267 { break; }
            offset += usize::from(size) + 1;
        }
    }
    response
}

async fn tcp_client(mut stream: TcpStream, client: Client) -> std::io::Result<()> {
    while let Ok(Ok(length)) = timeout(Duration::from_secs(8), stream.read_u16()).await {
        if length < 12 { break; }
        let mut query = vec![0; usize::from(length)];
        match timeout(Duration::from_secs(8), stream.read_exact(&mut query)).await {
            Ok(Ok(_)) => {}
            _ => break,
        }
        let response = forward(&client, &query).await.unwrap_or_else(|_| dns_error(&query, false));
        if !matches!(timeout(Duration::from_secs(8), async {
            stream.write_u16(response.len() as u16).await?;
            stream.write_all(&response).await
        }).await, Ok(Ok(()))) { break; }
    }
    Ok(())
}

async fn bind_pair(preferred: u16) -> std::io::Result<(UdpSocket, TcpListener, SocketAddr)> {
    let mut last_error = None;
    for port in [preferred, 0, 0, 0, 0] {
        let sockets = async {
            let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).await?;
            let address = udp.local_addr()?;
            let tcp = TcpListener::bind(address).await?;
            Ok::<_, std::io::Error>((udp, tcp, address))
        }.await;
        match sockets {
            Ok(pair) => return Ok(pair),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.expect("at least one bind attempt"))
}

pub async fn start() -> Result<Resolver, String> {
    let client = Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4)).build().map_err(|error| error.to_string())?;
    let (udp, tcp, address) = bind_pair(PREFERRED_PORT).await
        .map_err(|error| format!("Could not open a local DNS port: {error}"))?;
    let udp = Arc::new(udp);
    let instant = Instant::now();
    forward(&client, PROBE).await?;
    let latency = instant.elapsed().as_millis() as u64;
    let task = tokio::spawn(async move {
        let mut buffer = vec![0; 65535];
        let mut requests = JoinSet::new();
        let limit = Arc::new(Semaphore::new(32));
        loop {
            tokio::select! {
                result = udp.recv_from(&mut buffer) => {
                    let Ok((size, from)) = result else { break };
                    if size < 12 || buffer[2] & 0x80 != 0 { continue; }
                    let Ok(permit) = limit.clone().try_acquire_owned() else { continue };
                    let query = buffer[..size].to_vec();
                    let udp = udp.clone();
                    let client = client.clone();
                    requests.spawn(async move {
                        let _permit = permit;
                        let response = match forward(&client, &query).await {
                            Ok(response) if response.len() <= 512 => response,
                            Ok(_) => dns_error(&query, true),
                            Err(_) => dns_error(&query, false),
                        };
                        let _ = udp.send_to(&response, from).await;
                    });
                }
                result = tcp.accept() => {
                    let Ok((stream, _)) = result else { break };
                    let Ok(permit) = limit.clone().try_acquire_owned() else { continue };
                    let client = client.clone();
                    requests.spawn(async move {
                        let _permit = permit;
                        let _ = tcp_client(stream, client).await;
                    });
                }
                _ = requests.join_next(), if !requests.is_empty() => {}
            }
        }
    });
    Ok(Resolver { task, latency, address })
}
