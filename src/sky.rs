use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};

pub const INK: Color32 = Color32::from_rgb(38, 77, 70);
pub const GREEN: Color32 = Color32::from_rgb(52, 122, 108);
pub const PAPER: Color32 = Color32::from_rgb(246, 241, 227);
pub const CARD: Color32 = Color32::from_rgb(255, 253, 248);
pub const BORDER: Color32 = Color32::from_rgb(218, 213, 194);
pub const MUTED: Color32 = Color32::from_rgb(100, 113, 106);
pub const SAGE: Color32 = Color32::from_rgb(189, 209, 200);

pub fn image(name: &'static str, bytes: &'static [u8], size: Vec2) -> egui::Image<'static> {
    egui::Image::from_bytes(name, bytes).fit_to_exact_size(size)
}

pub fn gradient(ui: &egui::Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

pub fn pill(ui: &mut egui::Ui, selected: bool, text: &str, size: Vec2) -> bool {
    let fill = if selected { CARD } else { Color32::TRANSPARENT };
    ui.add(egui::Button::new(RichText::new(text).strong().color(if selected { INK } else { MUTED }))
        .fill(fill).stroke(Stroke::NONE).corner_radius(8).min_size(size)).clicked()
}

pub fn group(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(Color32::from_rgb(232, 228, 212))
        .stroke(Stroke::new(1.0, BORDER)).corner_radius(10).inner_margin(3)
        .show(ui, contents);
}

pub fn progress(ui: &mut egui::Ui, fraction: f32, busy: bool, unknown: bool, message: &str, detail: &str) {
    let time = ui.input(|i| i.time) as f32;
    if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(40)); }
    let position = if unknown { 0.5 + 0.45 * (time * 1.4).sin() } else { fraction.clamp(0.0, 1.0) };
    egui::Frame::new().fill(Color32::from_rgb(225, 239, 233))
        .stroke(Stroke::new(1.0, SAGE)).corner_radius(14).inner_margin(10)
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 80.0), egui::Sense::hover());
            let clipped = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            gradient(&clipped, rect, Color32::from_rgb(184, 220, 235), Color32::from_rgb(238, 245, 231));
            let cloud = image("bytes://cloud.svg", include_bytes!("../assets/cloud.svg"), Vec2::new(72.0, 27.0));
            cloud.paint_at(&clipped, Rect::from_min_size(Pos2::new(rect.left()+20.0, rect.top()+3.0), Vec2::new(72.0,27.0)));
            image("bytes://cloud-small.svg", include_bytes!("../assets/cloud-small.svg"), Vec2::new(58.0, 21.0))
                .paint_at(&clipped, Rect::from_min_size(Pos2::new(rect.right()-94.0, rect.top()+11.0), Vec2::new(58.0,21.0)));
            image("bytes://hills.svg", include_bytes!("../assets/hills.svg"), Vec2::new(rect.width(), 24.0))
                .paint_at(&clipped, Rect::from_min_size(Pos2::new(rect.left(), rect.bottom()-24.0), Vec2::new(rect.width(),24.0)));
            let track = Rect::from_min_max(Pos2::new(rect.left()+20.0, rect.bottom()-16.0), Pos2::new(rect.right()-20.0, rect.bottom()-8.0));
            clipped.painter().rect_filled(track, 4, Color32::from_white_alpha(175));
            if !unknown && fraction > 0.0 {
                let fill = Rect::from_min_max(track.min, Pos2::new(track.left()+track.width()*fraction.clamp(0.0,1.0), track.bottom()));
                clipped.painter().rect_filled(fill, 4, GREEN);
                let tip = Pos2::new(fill.right(), fill.center().y);
                clipped.painter().circle_filled(tip, 3.5, Color32::from_rgb(240,123,63));
            }
            let center_x = egui::lerp(rect.left()+39.0..=rect.right()-39.0, position);
            let bob = if busy { (time*4.0).sin()*3.0 } else { 0.0 };
            let sprite = Rect::from_center_size(Pos2::new(center_x, rect.top()+35.0+bob), Vec2::new(84.0,63.0));
            image("bytes://castle.svg", include_bytes!("../assets/castle.svg"), sprite.size()).paint_at(&clipped, sprite);
            ui.horizontal(|ui| {
                ui.label(RichText::new(message).strong().color(INK));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(detail).color(MUTED).small());
                });
            });
        });
}
