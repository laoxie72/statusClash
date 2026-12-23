use serde::{Deserialize, de::DeserializeOwned};
use std::{collections::HashMap, env, fs, io, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::ClientOptions,
    time::timeout,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub download_total: u64,
    pub upload_total: u64,
    pub connections: Option<Vec<Connection>>,
}

#[derive(Deserialize)]
pub struct Connection {
    pub id: String,
    pub download: u64,
    pub upload: u64,
    pub chains: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct Routes {
    pub proxies: HashMap<String, Adapter>,
}
#[derive(Deserialize)]
pub struct Adapter {
    #[serde(rename = "type")]
    pub kind: String,
}

pub struct Controller(String);
impl Controller {
    pub fn discover() -> io::Result<Self> {
        let mut path = std::path::PathBuf::from(
            env::var_os("APPDATA").ok_or_else(|| io::Error::other("APPDATA missing"))?,
        );
        path.push(r"io.github.clash-verge-rev.clash-verge-rev\clash-verge.yaml");
        let config = fs::read_to_string(path)?;
        let pipe = config
            .lines()
            .find_map(|line| line.strip_prefix("external-controller-pipe:"))
            .map(|s| s.trim().trim_matches(['\'', '"']))
            .filter(|s| {
                s.strip_prefix(r"\\.\pipe\")
                    .is_some_and(|name| !name.is_empty() && !name.contains(['\\', '/']))
            })
            .ok_or_else(|| io::Error::other("local controller pipe missing"))?;
        Ok(Self(pipe.to_owned()))
    }
    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> io::Result<T> {
        let data = timeout(Duration::from_secs(2), async {
            let mut pipe = ClientOptions::new().open(&self.0)?;
            pipe.write_all(
                format!("GET /{path} HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await?;
            let mut data = Vec::new();
            const MAX: u64 = 32 * 1024 * 1024;
            pipe.take(MAX).read_to_end(&mut data).await?;
            if data.len() as u64 == MAX {
                return Err(io::Error::other("controller response too large"));
            }
            Ok(data)
        })
        .await??;
        let end = data
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| io::Error::other("invalid HTTP response"))?;
        if data.get(9..12) != Some(b"200") {
            return Err(io::Error::other("controller did not return HTTP 200"));
        }
        serde_json::from_slice(&data[end + 4..])
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}
