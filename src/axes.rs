// The log uses Z-up. Bevy displays (X, Z, -Y). Model heading corrections
// align OBJ geometry to this body frame and must not rotate the sensors.
use bevy::prelude::*;
use bevy_egui::egui;
use crate::{ViewState, colours::Palette};

fn directions(camera: Quat, frame: Quat) -> [Vec3;3] {
    let to_camera = camera.inverse() * frame;
    [Vec3::X, Vec3::NEG_Z, Vec3::Y].map(|v| to_camera * v)
}

pub fn draw(ui: &egui::Ui, rect: egui::Rect, view: &ViewState, body: Quat, p: Palette) {
    let radius = ((rect.height()-42.0)*0.26).min(rect.width()*0.17).min(48.0);
    if radius < 22.0 { return; }
    let center = rect.right_bottom() - egui::vec2(radius+10.0,radius+10.0);
    let paint = ui.painter().with_clip_rect(rect);
    let camera = crate::orbit(Vec3::ZERO,view.orbit_yaw,view.orbit_pitch,1.0);
    let frame = if view.body_axes { body } else { Quat::IDENTITY };
    let dirs = directions(camera.rotation,frame);
    let ink = p.axes.ui();
    let bg = p.attitude_background.ui();
    paint.circle_filled(center,radius,bg);
    paint.circle_stroke(center,radius,egui::Stroke::new(1.0,ink.gamma_multiply(0.35)));
    let mut order = [0usize,1,2];
    order.sort_by(|&i,&j| dirs[i].z.total_cmp(&dirs[j].z));
    let mut labels = Vec::new();
    for i in order {
        let d = dirs[i];
        let v = egui::vec2(d.x,-d.y);
        let end = center + v*(radius*0.68);
        let color = if d.z < -0.1 { ink.gamma_multiply(0.78) } else { ink };
        paint.line_segment([center,center-v*(radius*0.38)],
            egui::Stroke::new(1.0,ink.gamma_multiply(0.32)));
        paint.line_segment([center,end],egui::Stroke::new(1.8,color));
        if d.z >= 0.0 { paint.circle_filled(end,3.0,color); }
        else { paint.circle_stroke(end,3.0,egui::Stroke::new(1.3,color)); }
        let n = if v.length() < 0.06 { egui::vec2(0.0,-1.0) } else { v.normalized() };
        let mut at = end+n*9.0;
        for &prev in &labels {
            if at.distance(prev) < 13.0 { at += egui::vec2(-n.y,n.x)*13.0; }
        }
        labels.push(at);
        paint.text(at,egui::Align2::CENTER_CENTER,["X","Y","Z"][i],
            egui::FontId::monospace(12.0),ink);
    }
    paint.circle_filled(center,1.6,ink);
    paint.text(center-egui::vec2(0.0,radius+3.0),egui::Align2::CENTER_BOTTOM,
        if view.body_axes {"BODY"} else {"WORLD"},egui::FontId::monospace(10.0),ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn axes_match_the_attitude_frame() {
        let q = Quat::from_rotation_y(0.78);
        let [x,y,z] = directions(q,q);
        assert!(x.distance(Vec3::X)<1e-5 && y.distance(Vec3::NEG_Z)<1e-5);
        assert!(z.distance(Vec3::Y)<1e-5 && x.cross(y).distance(z)<1e-5);
        assert!(directions(Quat::IDENTITY,q)[0].distance(q*Vec3::X)<1e-5);
    }
}
