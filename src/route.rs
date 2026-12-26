use bevy::prelude::*;
use crate::{ViewState, playback::Flight};

// Use a single scale for the three axes so that slopes are preserved.
// Cache a sparse display polyline, retaining full precision for the cursor.
#[derive(Default)]
pub struct Route {
    center: Vec3,
    pub scale: f32,
    pub floor: f32,
    samples: Vec<(usize, Vec3)>,
}

fn scene(p: Vec3) -> Vec3 { Vec3::new(p.x, p.z, -p.y) }

impl Route {
    pub fn build(points: &[Vec3]) -> Self {
        let mut low = Vec3::ZERO;
        let mut high = Vec3::ZERO;
        for &p in points {
            if !p.is_finite() { return Self::default(); }
            low = low.min(p);
            high = high.max(p);
        }
        let scale = 8.0 / (high - low).length().max(1.0);
        let center = (low + high) * 0.5;
        let floor = (low.z - center.z) * scale - 0.35;
        let mut route = Self { center, scale, floor, samples: Vec::new() };
        let step = points.len().div_ceil(3200).max(1);
        for i in (0..points.len()).step_by(step) {
            let v = route.map(points[i]);
            route.samples.push((i, v));
        }
        if let Some(&p) = points.last() {
            let i = points.len()-1;
            if i % step != 0 {
                let v = route.map(p);
                route.samples.push((i, v));
            }
        }
        route
    }

    fn map(&self, p: Vec3) -> Vec3 { scene((p - self.center) * self.scale) }

    pub fn cursor(&self, f: &Flight) -> Option<(usize, Vec3)> {
        if !f.estimate || self.scale <= 0.0 { return None; }
        let i = f.index()?;
        if i < f.calibration_count { return None; }
        let mut p = f.positions[i];
        if f.manual_frame.is_none() && i+1 < f.positions.len() {
            let dt = f.times[i+1] - f.times[i];
            if dt > 0.0 && dt <= 0.25 {
                let frac = ((f.playhead - f.times[i])/dt).clamp(0.0, 1.0);
                p = p.lerp(f.positions[i+1], frac as f32);
            }
        }
        Some((i,self.map(p)))
    }
}

pub fn draw(theme:Res<crate::colours::Theme>,view: Res<ViewState>, flight: Option<Res<Flight>>, mut g: Gizmos) {
    let palette = theme.current;
    let f = flight.as_deref().filter(|f| f.estimate && f.route.scale > 0.0);
    let y = f.map_or(-1.5, |f| f.route.floor);
    let ground = |x,z| Vec3::new(x,y,z);
    if view.grid {
        for i in -12i32..=12 {
            let a = i as f32 * 0.5;
            let c = if i%4 == 0 { palette.grid_major } else { palette.grid_minor }.scene();
            g.line(ground(a,-6.0),ground(a,6.0),c);
            g.line(ground(-6.0,a),ground(6.0,a),c);
        }
    }
    let Some(f) = f else { return; };
    let r = &f.route;
    let cursor = r.cursor(f);
    let done = palette.altitude_guide.scene();
    // One uniform course, independent of playback position.
    for pair in r.samples.windows(2) {
        let (a,b) = (pair[0].1,pair[1].1);
        if a!=b { g.line(a,b,palette.route.scene()); }
    }
    let project = |v:Vec3| ground(v.x,v.z);
    if view.grid {
        for pair in r.samples.windows(2) {
            let (a,b) = (project(pair[0].1),project(pair[1].1));
            if a!=b { g.line(a,b,palette.projection.scene()); }
        }
    }
    if let Some((_,p)) = cursor {
        g.line(p,project(p),done);
        for axis in [Vec3::X,Vec3::Z] {
            g.line(project(p)-axis*0.12,project(p)+axis*0.12,done);
        }
    }
    // Start ring and square end marker, both horizontal.
    if let (Some(&(_,start)),Some(&(_,end))) = (r.samples.first(),r.samples.last()) {
        for (center,n,color) in [(start,32,palette.start),(end,4,palette.finish)] {
            let at = |j:i32| {
                let t = std::f32::consts::TAU * j as f32 / n as f32;
                center + Vec3::new(t.cos(),0.0,t.sin()) * 0.15
            };
            for j in 0..n { g.line(at(j),at(j+1),color.scene()); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn route_preserves_proportions_and_endpoint() {
        let mut points = vec![Vec3::ZERO; 41099];
        points.push(Vec3::new(3.0,0.0,4.0));
        let r = Route::build(&points);
        assert_eq!(r.samples.last().unwrap().0,41099);
        let delta = r.map(points[41099]) - r.map(Vec3::ZERO);
        assert!((delta.length()-8.0).abs()<0.001);
        assert!((delta.x/delta.y-0.75).abs()<0.001);
        assert!(r.samples.len() <= 3201);
    }
}

