// Physics consistency checks in firmware axes, before the display rotation.
use crate::{playback::{Flight, orientation}, telemetry::Telemetry};
use bevy::prelude::{Quat, Vec3};
use bevy_egui::egui;

const G: f32 = 9.80665;
fn gyro(r: &Telemetry) -> Vec3 { Vec3::new(r.gx, r.gy, r.gz) }
fn accel(r: &Telemetry) -> Vec3 { Vec3::new(r.ax, r.ay, r.az) }

fn angle(q: Quat) -> f32 {
    // atan2 preserves small angles and treats q and -q as the same attitude.
    let xyz = Vec3::new(q.x, q.y, q.z);
    (2.0 * xyz.length().atan2(q.w.abs())).to_degrees()
}

fn predict(q: Quat, a: Vec3, b: Vec3, dt: f32) -> Quat {
    (q * Quat::from_scaled_axis((a + b) * (0.5 * dt))).normalize()
}

struct Comparison {
    seconds: f64,
    predicted: Quat,
    start: Quat,
    intervals: usize,
}

// Integrate forward from the oldest valid attitude in the last second.
// Use one sample per timestamp. Never integrate through a dropout.
fn compare(f: &Flight, end: usize) -> Option<Comparison> {
    let times = &f.times[..=end];
    let first = times.partition_point(|&t| t < times[end] - 1.0);
    let mut anchor = first;
    let mut prev = None;
    let mut result = None;
    for i in first..=end {
        if i < end && times[i] == times[i+1] { continue; }
        let r = &f.records[i];
        let rate = gyro(r);
        let Some(q) = orientation(r, f.inverse).filter(|_| rate.is_finite()) else {
            prev = None;
            result = None;
            continue;
        };
        let dt = times[i] - times[anchor];
        if let Some(last) = prev.filter(|_| dt > 0.0 && dt <= 0.25) {
            let c: &mut Comparison = result.as_mut()?;
            c.predicted = predict(c.predicted, last, rate, dt as f32);
            c.intervals += 1;
            c.seconds += dt;
        } else {
            result = Some(Comparison { seconds: 0.0, predicted: q, start: q, intervals: 0 });
        }
        anchor = i;
        prev = Some(rate);
    }
    result.filter(|c| c.intervals > 0 && c.predicted.is_finite())
}

pub fn panel(ui: &mut egui::Ui, f: &Flight) {
    ui.heading("Error analysis");
    let Some(i) = f.index() else { ui.label("No samples"); return; };
    let r = &f.records[i];
    let Some(q) = orientation(r, f.inverse) else {
        ui.label(if i < f.calibration_count { "Calibrating" } else { "Invalid attitude" });
        return;
    };
    ui.strong("Gyro vs AHRS");
    if let Some(c) = compare(f, i) {
        let diff = angle(c.predicted.conjugate() * q);
        ui.monospace(format!("Attitude difference  {diff:.3}°"));
        ui.small(format!("Last {:.3} s over {} intervals", c.seconds, c.intervals));
        ui.label(format!("Gyro rotation  {:.3}°", angle(c.start.conjugate() * c.predicted)));
        ui.label(format!("AHRS rotation  {:.3}°", angle(c.start.conjugate() * q)));
        ui.small("Difference compares full orientations, including the rotation axis.");
    } else { ui.small("Waiting for two valid timestamps"); }
    ui.separator();
    ui.strong("Gravity check");
    let a = accel(r);
    if a.is_finite() {
        let expected = q.conjugate() * (Vec3::Z * (G * f.gravity_sign));
        let residual = a - expected;
        ui.monospace(format!("Residual  {:.3} m/s²", residual.length()));
        ui.small("Body axes in m/s², assuming zero linear acceleration");
        egui::Grid::new("accel_errors").striped(true).show(ui, |ui| {
            for label in ["Axis","Expected","Read","Diff"] { ui.small(label); }
            ui.end_row();
            for (k, axis) in ["X","Y","Z"].iter().enumerate() {
                ui.label(*axis);
                for v in [expected[k], a[k], residual[k]] {
                    ui.monospace(format!("{v:.3}"));
                }
                ui.end_row();
            }
        });
        if a.length() > 1e-5 {
            let tilt = expected.cross(a).length().atan2(expected.dot(a)).to_degrees();
            ui.label(format!("Direction difference  {tilt:.2}°"));
        }
        ui.small("Motion and vibration also contribute. These checks cannot establish absolute accuracy.");
    } else { ui.label("Invalid acceleration"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constant_rate_and_quaternion_sign() {
        let rate = Vec3::Z * std::f32::consts::FRAC_PI_2;
        let q = predict(Quat::IDENTITY, rate, rate, 1.0);
        assert!((angle(q)-90.0).abs() < 0.001);
        assert!(angle(q.conjugate() * (-q)) < 0.001);
    }
    #[test]
    fn opposite_rotations_have_equal_magnitude_but_disagree() {
        let q = Quat::from_rotation_x(0.25);
        assert!((angle(q.conjugate() * q.conjugate()) - 0.5_f32.to_degrees()).abs() < 0.001);
    }
}
