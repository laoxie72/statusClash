use crate::{clash::Controller, proxy};
use reqwest::{Client, Proxy, StatusCode, redirect::Policy};
use serde::Deserialize;
use std::time::{Duration, Instant};
#[derive(Deserialize)]
struct Config {
    #[serde(rename = "mixed-port")]
    port: u16,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub enum Link {
    #[default]
    Checking,
    Disabled,
    Offline,
    Unavailable,
    Online(u128),
}
pub async fn probe() -> Link {
    let Ok((true, _)) = proxy::state() else {
        return Link::Disabled;
    };
    let Ok(controller) = Controller::discover() else {
        return Link::Unavailable;
    };
    let Ok(Config { port }) = controller.get("configs").await else {
        return Link::Unavailable;
    };
    if port == 0 || !proxy::matches(port) {
        return Link::Unavailable;
    }
    let Ok(proxy) = Proxy::https(format!("http://127.0.0.1:{port}")) else {
        return Link::Unavailable;
    };
    let Ok(client) = Client::builder()
        .no_proxy()
        .proxy(proxy)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
    else {
        return Link::Unavailable;
    };
    let start = Instant::now();
    match client
        .get("https://www.google.com/generate_204")
        .send()
        .await
    {
        Ok(res) if res.status() == StatusCode::NO_CONTENT => {
            Link::Online(start.elapsed().as_millis())
        }
        _ => Link::Offline,
    }
}
pub async fn monitor(feed: crate::ui::Feed) {
    let mut timer = tokio::time::interval(Duration::from_secs(5));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        if feed.probing() {
            let result = probe().await;
            if feed.probing() {
                feed.set_link(result)
            }
        }
    }
}
