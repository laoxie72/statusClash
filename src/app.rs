use crate::{
    clash::{Controller, Routes},
    proxy,
    session::{Saved, Session},
    traffic::{Bytes, Traffic},
};
use std::{
    fs, io,
    time::{Duration, Instant},
};
use tokio::time::{MissedTickBehavior, interval};

fn rate(b: Bytes, secs: f64) -> String {
    format!(
        "down {:.0} up {:.0} B/s",
        b.down as f64 / secs,
        b.up as f64 / secs
    )
}
fn summary(t: Traffic) -> String {
    format!(
        "Proxy={} Direct={} Unknown={} Excess={} Kernel={} B",
        t.proxy.total(),
        t.direct.total(),
        t.unclassified().total(),
        t.excess().total(),
        t.kernel.total()
    )
}

struct Source {
    controller: Controller,
    routes: Routes,
    loaded: Instant,
}
async fn collect(source: &mut Option<Source>, s: &mut Session) -> io::Result<()> {
    if source
        .as_ref()
        .is_none_or(|v| v.loaded.elapsed() >= Duration::from_secs(30))
    {
        let controller = Controller::discover()?;
        let routes = controller.get("proxies").await?;
        *source = Some(Source {
            controller,
            routes,
            loaded: Instant::now(),
        });
    }
    let src = source.as_ref().unwrap();
    let sample = src.controller.get("connections").await?;
    s.meter.sample(sample, &src.routes);
    Ok(())
}

pub fn run(limit: Option<u32>, feed: Option<crate::ui::Feed>) -> io::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(monitor(limit, feed))
}
async fn monitor(limit: Option<u32>, feed: Option<crate::ui::Feed>) -> io::Result<()> {
    if let Some(f) = feed.clone() {
        tokio::spawn(crate::connectivity::monitor(f));
    }
    let mut connected = false;
    let mut published = None;
    macro_rules! log { ($($arg:tt)*) => { if feed.is_none(){println!($($arg)*)} }; }
    let path = if limit.is_none() {
        Some(crate::settings::directory()?.join("session.json"))
    } else {
        None
    };
    let (enabled, stamp) = proxy::state()?;
    let saved = path
        .as_ref()
        .and_then(|p| fs::read(p).ok())
        .and_then(|v| serde_json::from_slice(&v).ok());
    let mut session = Session::start(enabled, stamp, saved);
    log!(
        "System proxy enabled={enabled} | {}",
        summary(session.meter.totals)
    );
    let mut source = None;
    let start = Instant::now();
    let mut timer = interval(Duration::from_millis(250));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut samples = 0;
    let mut retry = start;
    let mut last_save = start;
    loop {
        let bucket = timer
            .tick()
            .await
            .into_std()
            .saturating_duration_since(start)
            .as_secs();
        let (on, stamp) = proxy::state()?;
        let changed = on != session.enabled;
        if changed {
            connected = false;
            session.switch(on);
            source = None;
            retry = Instant::now();
            log!(
                "System proxy enabled={on} | {}",
                summary(session.meter.totals)
            );
        }
        if on && Instant::now() >= retry {
            match collect(&mut source, &mut session).await {
                Ok(()) => {
                    samples += 1;
                    connected = true;
                    if let Some(p) = session.record(Instant::now(), bucket) {
                        log!(
                            "Proxy {} | Direct {} | {}",
                            rate(p.bytes.proxy, p.elapsed),
                            rate(p.bytes.direct, p.elapsed),
                            summary(session.meter.totals)
                        );
                    }
                }
                Err(e) => {
                    connected = false;
                    eprintln!("Mihomo: {e}; retrying");
                    source = None;
                    retry = Instant::now() + Duration::from_secs(2);
                }
            }
        }
        if let Some(feed) = &feed {
            let state = (on, connected, bucket);
            if published != Some(state) {
                feed.publish(&session, connected);
                published = Some(state);
            }
        }
        let stopping = feed.as_ref().is_some_and(|f| f.stopped());
        if let Some(path) = &path
            && (stopping || changed || on && last_save.elapsed() >= Duration::from_secs(1))
        {
            Saved {
                enabled: on,
                stamp,
                totals: session.meter.totals,
                elapsed: session.duration(),
            }
            .save(path)?;
            last_save = Instant::now();
        }
        if stopping {
            break;
        }
        if limit.is_some_and(|n| start.elapsed() >= Duration::from_secs(n.into())) {
            log!(
                "samples={samples} history={} | {}",
                session.history.len(),
                summary(session.meter.totals)
            );
            if on && samples < 2 {
                return Err(io::Error::other("insufficient snapshots"));
            }
            return Ok(());
        }
    }
    Ok(())
}
