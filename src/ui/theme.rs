use eframe::egui::*;
pub const WHITE: Color32 = Color32::from_rgb(238, 244, 253);
pub const MUTED: Color32 = Color32::from_rgb(157, 172, 194);
pub const BLUE: Color32 = Color32::from_rgb(85, 184, 255);
pub const PURPLE: Color32 = Color32::from_rgb(189, 146, 255);
pub const GREEN: Color32 = Color32::from_rgb(64, 222, 172);
pub const ORANGE: Color32 = Color32::from_rgb(255, 174, 91);
pub fn label(p: &Painter, x: f32, y: f32, align: Align2, text: &str, size: f32, color: Color32) {
    p.text(pos2(x, y), align, text, FontId::proportional(size), color);
}
pub fn amount(mut v: f64) -> String {
    let mut unit = "B";
    for u in ["KB", "MB", "GB", "TB", "PB", "EB"] {
        if v < 1024.0 {
            break;
        }
        v /= 1024.0;
        unit = u;
    }
    if v >= 100.0 || unit == "B" {
        format!("{v:.0} {unit}")
    } else if v >= 10.0 {
        format!("{v:.1} {unit}")
    } else {
        format!("{v:.2} {unit}")
    }
}
