use crate::clash::{Routes, Snapshot};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Default, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bytes {
    pub down: u64,
    pub up: u64,
}
impl Bytes {
    pub fn total(self) -> u64 {
        self.down + self.up
    }
    fn delta(self, prev: Self) -> Self {
        Self {
            down: self.down.saturating_sub(prev.down),
            up: self.up.saturating_sub(prev.up),
        }
    }
    fn rolled_back(self, prev: Self) -> bool {
        self.down < prev.down || self.up < prev.up
    }
}
impl std::ops::Add for Bytes {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self {
            down: self.down + r.down,
            up: self.up + r.up,
        }
    }
}

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Traffic {
    pub proxy: Bytes,
    pub direct: Bytes,
    pub kernel: Bytes,
}
impl Traffic {
    pub fn delta(self, prev: Self) -> Self {
        Self {
            proxy: self.proxy.delta(prev.proxy),
            direct: self.direct.delta(prev.direct),
            kernel: self.kernel.delta(prev.kernel),
        }
    }
    // Reconcile cumulative counters, since the kernel and connection reads are not atomic.
    pub fn unclassified(self) -> Bytes {
        self.kernel.delta(self.proxy + self.direct)
    }
    pub fn excess(self) -> Bytes {
        (self.proxy + self.direct).delta(self.kernel)
    }
}

#[derive(Default)]
pub struct Meter {
    previous: Option<Bytes>,
    connections: HashMap<String, Bytes>,
    pub totals: Traffic,
}
impl Meter {
    pub fn sample(&mut self, s: Snapshot, routes: &Routes) {
        let kernel = Bytes {
            down: s.download_total,
            up: s.upload_total,
        };
        let prev = self
            .previous
            .replace(kernel)
            .filter(|p| !kernel.rolled_back(*p));
        if let Some(p) = prev {
            self.totals.kernel = self.totals.kernel + kernel.delta(p)
        }
        let mut next = HashMap::new();
        for c in s.connections.unwrap_or_default() {
            let now = Bytes {
                down: c.download,
                up: c.upload,
            };
            let old = self.connections.get(&c.id).copied().unwrap_or_default();
            next.insert(c.id, now);
            if prev.is_none() || now.rolled_back(old) {
                continue;
            }
            let delta = now.delta(old);
            let Some(first) = c.chains.as_ref().and_then(|chain| chain.first()) else {
                continue;
            };
            let kind = routes
                .proxies
                .get(first)
                .map(|a| a.kind.as_str())
                .unwrap_or(if first == "DIRECT" { "direct" } else { "" });
            let counter = match kind.to_ascii_lowercase().as_str() {
                "direct" => &mut self.totals.direct,
                "vless" | "vmess" | "trojan" | "ss" | "shadowsocks" | "shadowsocksr" | "ssr"
                | "socks5" | "http" | "hysteria" | "hysteria2" | "tuic" | "wireguard" | "snell"
                | "anytls" | "mieru" | "ssh" | "masque" | "sudoku" => &mut self.totals.proxy,
                _ => continue,
            };
            *counter = *counter + delta;
        }
        self.connections = next;
    }
}
