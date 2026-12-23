use crate::{
    clash::Routes,
    session::{Saved, Session},
    traffic::{Bytes, Meter},
};
use serde_json::json;
use std::time::{Duration, Instant};

fn sample(m: &mut Meter, down: u64, up: u64, list: &[(&str, &str, u64, u64)]) {
    let routes:Routes=serde_json::from_value(json!({"proxies":{"local":{"type":"Direct"},"node":{"type":"Vless"},"group":{"type":"Selector"}}})).unwrap();
    let connections: Vec<_> = list
        .iter()
        .map(|(id, name, d, u)| json!({"id":id,"chains":[name,"group"],"download":d,"upload":u}))
        .collect();
    m.sample(
        serde_json::from_value(
            json!({"downloadTotal":down,"uploadTotal":up,"connections":connections}),
        )
        .unwrap(),
        &routes,
    );
}

#[test]
fn baseline_new_connections_and_both_directions() {
    let mut m = Meter::default();
    sample(&mut m, 100, 50, &[("a", "node", 80, 30)]);
    assert_eq!(m.totals.kernel.total(), 0);
    sample(
        &mut m,
        117,
        59,
        &[("a", "node", 90, 32), ("b", "local", 7, 7)],
    );
    assert_eq!(m.totals.proxy, Bytes { down: 10, up: 2 });
    assert_eq!(m.totals.direct, Bytes { down: 7, up: 7 });
    assert_eq!(m.totals.unclassified().total(), 0);
}
#[test]
fn missing_and_unknown_are_not_assigned() {
    let mut m = Meter::default();
    sample(&mut m, 0, 0, &[]);
    sample(
        &mut m,
        70,
        40,
        &[("a", "group", 10, 20), ("b", "unlisted", 20, 20)],
    );
    assert_eq!(m.totals.unclassified().total(), 110);
    sample(&mut m, 75, 40, &[]);
    assert_eq!(m.totals.unclassified().total(), 115);
}
#[test]
fn reset_and_non_atomic_reads() {
    let mut m = Meter::default();
    sample(&mut m, 500, 600, &[]);
    sample(&mut m, 5, 6, &[("c", "node", 5, 6)]);
    sample(&mut m, 8, 6, &[("c", "node", 9, 6)]);
    assert_eq!(m.totals.excess().down, 1);
    sample(&mut m, 9, 6, &[]);
    assert_eq!(m.totals.excess().down, 0);
    assert_eq!(m.totals.proxy.down, 4);
}
#[test]
fn off_freezes_and_on_resets() {
    let mut s = Session::default();
    s.switch(true);
    s.meter.totals.direct.up = 45;
    s.switch(false);
    assert!(s.record(Instant::now(), 0).is_none());
    assert_eq!(s.meter.totals.direct.up, 45);
    s.switch(true);
    assert_eq!(s.meter.totals.direct.up, 0);
}
#[test]
fn history_uses_actual_time_and_limits_points() {
    let mut s = Session::start(true, 0, None);
    let start = Instant::now();
    for i in 0..=260 {
        s.meter.totals.proxy.down = i * 25;
        let p = s.record(start + Duration::from_millis(i * 250), i / 4);
        if i > 0 && i % 4 == 0 {
            let p = p.unwrap();
            assert_eq!(p.bytes.proxy.down as f64 / p.elapsed, 100.)
        } else {
            assert!(p.is_none())
        }
    }
    assert_eq!(s.history.len(), 60);
}
#[test]
fn checkpoint_restore_requires_matching_settings() {
    let mut totals = crate::traffic::Traffic::default();
    totals.proxy.up = 123;
    let saved = || {
        Some(Saved {
            enabled: true,
            stamp: 10,
            elapsed: Duration::from_secs(123),
            totals,
        })
    };
    assert!(Session::start(true, 10, saved()).duration() >= Duration::from_secs(123));
    assert_eq!(Session::start(true, 10, saved()).meter.totals.proxy.up, 123);
    assert_eq!(Session::start(true, 11, saved()).meter.totals.proxy.up, 0);
}
