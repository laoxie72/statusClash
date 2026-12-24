mod chart;
mod theme;

use crate::connectivity::Link;
use crate::{
    session::{Point, Session},
    traffic::Traffic,
};
use eframe::egui::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use theme::*;

#[derive(Default)]
struct View {
    totals: Traffic,
    history: Vec<Point>,
    elapsed: Duration,
    live: bool,
    status: &'static str,
}
#[derive(Clone)]
pub struct Feed {
    ctx: Context,
    view: Arc<Mutex<View>>,
    stop: Arc<AtomicBool>,
    probe: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    link: Arc<Mutex<Link>>,
}
impl Feed {
    pub fn visible(&self, on: bool) {
        if !self.visible.swap(on, Ordering::Relaxed) && on {
            self.ctx.request_repaint();
        }
    }
    fn refresh(&self) {
        if self.visible.load(Ordering::Relaxed) {
            self.ctx.request_repaint();
        }
    }
    pub fn probing(&self) -> bool {
        self.probe.load(Ordering::Relaxed)
    }
    pub fn enable_probe(&self, on: bool) {
        self.probe.store(on, Ordering::Relaxed);
        self.set_link(if on { Link::Checking } else { Link::Disabled });
    }
    pub fn set_link(&self, state: Link) {
        *self.link.lock().unwrap() = state;
        self.refresh();
    }
    fn badge(&self, v: &View) -> (String, Color32) {
        if !v.live {
            return (v.status.into(), ORANGE);
        }
        match *self.link.lock().unwrap() {
            Link::Online(ms) => (format!("{ms} ms"), if ms >= 500 { ORANGE } else { GREEN }),
            Link::Offline => ("Offline".into(), Color32::from_rgb(255, 101, 116)),
            Link::Checking => ("Checking".into(), MUTED),
            Link::Disabled => ("Disabled".into(), MUTED),
            Link::Unavailable => ("No proxy".into(), ORANGE),
        }
    }
    pub fn tooltip(&self) -> String {
        let v = self.view.lock().unwrap();
        format!(
            "StatusClash · {}\nProxy {}   Direct {}",
            self.badge(&v).0,
            amount(v.totals.proxy.total() as f64),
            amount(v.totals.direct.total() as f64)
        )
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub fn publish(&self, s: &Session, connected: bool) {
        let live = s.enabled && connected;
        *self.view.lock().unwrap() = View {
            totals: s.meter.totals,
            history: s.history.iter().cloned().collect(),
            elapsed: s.duration(),
            live,
            status: if live {
                "Live"
            } else if s.enabled {
                "Retrying"
            } else {
                "Paused"
            },
        };
        self.refresh();
    }
}
struct Overlay {
    _tray: crate::tray::Tray,
    feed: Feed,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Overlay {
    fn drop(&mut self) {
        self.feed.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn clock(elapsed: Duration) -> String {
    let n = elapsed.as_secs();
    format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
}
impl eframe::App for Overlay {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let (pressed, down) =
            ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
        crate::tray::pointer(pressed, down);
        let v = self.feed.view.lock().unwrap();
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let p = ui.painter();
            let rect = ui.max_rect();
            p.rect(
                rect,
                16,
                Color32::from_rgba_unmultiplied(14, 21, 34, 235),
                Stroke::new(1.0_f32, Color32::from_white_alpha(38)),
                StrokeKind::Inside,
            );
            for (i, h) in [6., 14., 20., 11., 5.].into_iter().enumerate() {
                let x = 17. + i as f32 * 4.;
                p.vline(
                    x,
                    22. - h / 2. ..=22. + h / 2.,
                    Stroke::new(2.5_f32, if i < 3 { BLUE } else { GREEN }),
                );
            }
            label(p, 43., 22., Align2::LEFT_CENTER, "StatusClash", 16., WHITE);
            let (badge, color) = self.feed.badge(&v);
            let status = p.text(
                pos2(284., 22.),
                Align2::RIGHT_CENTER,
                badge,
                FontId::proportional(12.),
                MUTED,
            );
            p.circle_filled(pos2(status.left() - 9., 22.), 3.5, color);
            for y in [43., 171., 299.] {
                p.hline(
                    16. ..=284.,
                    y,
                    Stroke::new(1.0_f32, Color32::from_white_alpha(27)),
                );
            }
            chart::draw(p, 63., &v, true);
            chart::draw(p, 191., &v, false);
            let center = pos2(23., 319.);
            let pen = Stroke::new(1.25_f32, MUTED);
            p.circle_stroke(center, 6., pen);
            p.add(Shape::line(
                vec![center - vec2(0., 4.), center, center + vec2(3., 1.)],
                pen,
            ));
            label(
                p,
                37.,
                319.,
                Align2::LEFT_CENTER,
                &clock(v.elapsed),
                13.,
                MUTED,
            );
            label(p, 284., 319., Align2::RIGHT_CENTER, "Last 60 s", 12., MUTED);
        });
    }
}
pub fn launch() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([300., 340.])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_mouse_passthrough(false)
            .with_position([-10000., -10000.])
            .with_active(false),
        ..Default::default()
    };
    eframe::run_native(
        "StatusClash",
        opts,
        Box::new(|cc| {
            let feed = Feed {
                ctx: cc.egui_ctx.clone(),
                view: Arc::new(Mutex::new(View {
                    status: "Starting",
                    ..Default::default()
                })),
                stop: Arc::default(),
                probe: Arc::new(AtomicBool::new(true)),
                visible: Arc::default(),
                link: Arc::default(),
            };
            let RawWindowHandle::Win32(raw) = cc.window_handle()?.as_raw() else {
                return Err("Windows required".into());
            };
            let tray = crate::tray::install(raw.hwnd.get() as _, feed.clone())?;
            let sender = feed.clone();
            let worker = std::thread::spawn(move || {
                if let Err(err) = crate::app::run(None, Some(sender.clone())) {
                    eprintln!("{err}");
                    {
                        let mut v = sender.view.lock().unwrap();
                        v.live = false;
                        v.status = "Error";
                    }
                    sender.refresh();
                }
            });
            Ok(Box::new(Overlay {
                _tray: tray,
                feed,
                worker: Some(worker),
            }))
        }),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn format_rates_and_totals() {
        assert_eq!(amount(0.), "0 B");
        assert_eq!(amount(1024.), "1.00 KB");
        assert_eq!(amount(1.5 * 1024. * 1024.), "1.50 MB");
        assert_eq!(amount(1024_f64.powi(3)), "1.00 GB");
    }
    #[test]
    fn duration_keeps_full_hours() {
        assert_eq!(clock(Duration::from_secs(90061)), "25:01:01");
    }
}
