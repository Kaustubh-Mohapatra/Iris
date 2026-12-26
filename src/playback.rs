use bevy::prelude::*;
use std::path::PathBuf;
use crate::telemetry::{self, Header, Telemetry};

#[derive(Resource)]
pub struct Flight {
    pub route: crate::route::Route,
    pub path: PathBuf,
    pub header: Header,
    pub records: Vec<Telemetry>,
    pub times: Vec<f64>,
    pub positions: Vec<Vec3>,
    pub velocities: Vec<Vec3>,
    pub calibration_count: usize,
    pub duplicates: usize,
    pub seconds_per_tick: f64,
    pub inverse: bool,
    pub estimate: bool,
    pub ignore_altitude: bool,
    pub bench: bool,
    pub resting: Vec<bool>,
    pub stationary_start: bool,
    pub bias: Option<(usize, Vec3)>,
    pub baro_active: bool,
    pub gravity_sign: f32,
    pub playhead: f64,
    pub playing: bool,
    pub speed: f64,
    pub manual_frame: Option<usize>,
}

impl Flight {
    pub fn open(path: PathBuf) -> std::io::Result<Self> {
        let (header, records) = telemetry::load_telemetry(&path)?;
        let calibration_count = records.iter().take_while(|r| all_zero(r)).count();
        let duplicates = records.windows(2).filter(|r| bytemuck::bytes_of(&r[0]) == bytemuck::bytes_of(&r[1])).count();
        let mut flight = Self { route: Default::default(), path, header, records, times: vec![], positions: vec![], velocities: vec![],
            calibration_count, duplicates, seconds_per_tick: 0.001, inverse: false, estimate: true,
            ignore_altitude: true, bench: true, resting: Vec::new(), stationary_start: true, bias: None, baro_active: false,
            gravity_sign: 1.0, playhead: 0.0, playing: false, speed: 1.0, manual_frame: Some(0) };
        flight.rebuild();
        Ok(flight)
    }

    pub fn rebuild(&mut self) {
        self.times = timeline(&self.records, self.header.start_time, self.seconds_per_tick);
        self.positions = vec![Vec3::ZERO; self.records.len()];
        self.velocities = vec![Vec3::ZERO; self.records.len()];
        self.bias = if self.stationary_start && self.estimate {
            startup_bias(&self.records, &self.times, self.calibration_count, self.inverse, self.gravity_sign)
        } else { None };
        let (start, bias) = self.bias.unwrap_or((self.calibration_count, Vec3::ZERO));
        let mut position = Vec3::ZERO;
        let mut velocity = Vec3::ZERO;
        let mut previous_accel: Option<Vec3> = None;
        for i in start..self.records.len() {
            let dt = if i == start { 0.0 } else { (self.times[i] - self.times[i-1]) as f32 };
            let accel = acceleration(&self.records[i], self.inverse, self.gravity_sign).map(|a| a-bias);
            // Skip calibration/invalid data and long gaps; zero-dt duplicates contribute no motion.
            if self.estimate && dt > 0.0 && dt <= 0.25 {
                if let (Some(a), Some(b)) = (previous_accel, accel) {
                    let next_velocity = velocity + (a+b) * (0.5*dt);
                    position += (velocity + next_velocity) * (0.5*dt);
                    velocity = next_velocity;
                }
            }
            previous_accel = accel;
            self.positions[i] = position;
            self.velocities[i] = velocity;
        }
        self.resting.clear();
        if self.bench && self.bias.is_some() {
            let mut valid = Vec::with_capacity(self.records.len()-start);
            let mut quiet = Vec::with_capacity(valid.capacity());
            for r in &self.records[start..] {
                let a = acceleration(r,self.inverse,self.gravity_sign);
                valid.push(a.is_some());
                let gyro = Vec3::new(r.gx,r.gy,r.gz);
                quiet.push(gyro.length() < 0.04 && a.is_some_and(|v| v.length() < 0.7));
            }
            self.resting.resize(start,false);
            self.resting.extend(crate::bench::correct(&self.times[start..], &quiet, &valid,
                &mut self.positions[start..], &mut self.velocities[start..]));
        }
        self.baro_active = self.estimate && !self.ignore_altitude &&
            use_relative_height(&self.records, &self.times, start, &mut self.positions, &mut self.velocities);
        self.route = crate::route::Route::build(&self.positions);
        self.playhead = self.playhead.min(self.duration());
    }

    pub fn drift_mode(&self) -> &'static str {
        if !self.estimate { "Position off" }
        else if !self.stationary_start { "Raw integration" }
        else if self.bias.is_none() { "Start check failed / raw integration" }
        else if self.bench { "Bench / assumed stops" }
        else { "Start bias only" }
    }

    pub fn height_source(&self) -> &'static str {
        if self.ignore_altitude { "IMU only" }
        else if self.baro_active { "Barometer Z / IMU XY" }
        else { "IMU fallback (altitude unavailable)" }
    }

    pub fn duration(&self) -> f64 { self.times.last().copied().unwrap_or(0.0) }
    pub fn index(&self) -> Option<usize> {
        if self.records.is_empty() { return None; }
        Some(self.manual_frame.unwrap_or_else(|| self.times.partition_point(|&t| t <= self.playhead).saturating_sub(1)).min(self.records.len()-1))
    }
    pub fn seek(&mut self, time: f64) {
        self.playhead = time.clamp(0.0, self.duration());
        self.manual_frame = None;
    }
    pub fn jump(&mut self, seconds: f64) {
        self.playing = false;
        self.seek(seconds);
        if self.playhead == 0.0 { self.manual_frame = Some(0); }
    }
    pub fn step(&mut self, direction: i32) {
        if let Some(i) = self.index() {
            let next = (i as i64 + direction as i64).clamp(0, self.records.len() as i64 - 1) as usize;
            self.playing = false;
            self.playhead = self.times[next];
            self.manual_frame = Some(next);
        }
    }
    pub fn toggle(&mut self) {
        if self.records.is_empty() { return; }
        if !self.playing && self.playhead >= self.duration() { self.playhead = 0.0; }
        self.manual_frame = None;
        self.playing = !self.playing;
    }
    pub fn rotation(&self) -> Quat {
        let Some(i) = self.index() else { return Quat::IDENTITY; };
        let Some(a) = orientation(&self.records[i], self.inverse) else { return Quat::IDENTITY; };
        if self.manual_frame.is_some() || i+1 >= self.records.len() { return world_to_bevy(a); }
        let next = self.times[i+1];
        let dt = next - self.times[i];
        let q = if dt > 0.0 {
            if let Some(b) = orientation(&self.records[i+1], self.inverse) {
                a.slerp(b, ((self.playhead-self.times[i])/dt).clamp(0.0,1.0) as f32)
            } else { a }
        } else { a };
        world_to_bevy(q)
    }
}

pub fn all_zero(r: &Telemetry) -> bool { bytemuck::bytes_of(r).iter().all(|&b| b == 0) }

fn timeline(records: &[Telemetry], start: u32, scale: f64) -> Vec<f64> {
    let mut previous: Option<u32> = None;
    let mut elapsed = 0.0;
    records.iter().map(|r| {
        if previous.is_none() && all_zero(r) { return 0.0; }
        if let Some(p) = previous {
            // Accept ordinary increments and u32 rollover; reject implausible backwards jumps.
            let delta = r.timestamp.wrapping_sub(p);
            if delta < 0x8000_0000 { elapsed += delta as f64 * scale; previous = Some(r.timestamp); }
        } else {
            // File start is used when it shares the timestamp clock; otherwise start at first sample.
            let delta = r.timestamp.wrapping_sub(start);
            if start != 0 && delta < 0x8000_0000 { elapsed = delta as f64 * scale; }
            previous = Some(r.timestamp);
        }
        elapsed
    }).collect()
}

pub fn orientation(r: &Telemetry, inverse: bool) -> Option<Quat> {
    let q = Quat::from_xyzw(r.q1,r.q2,r.q3,r.q0);
    let n = q.length_squared();
    if !n.is_finite() || n < 1e-8 { return None; }
    let q = q.normalize();
    Some(if inverse { q.conjugate() } else { q })
}

// Right-handed firmware XYZ, Z-up -> Bevy X-forward, Y-up, -Z for firmware Y.
fn world_to_bevy(q: Quat) -> Quat { Quat::from_xyzw(q.x,q.z,-q.y,q.w) }

pub fn advance(time: Res<Time>, flight: Option<ResMut<Flight>>) {
    if let Some(mut f) = flight {
        if f.playing {
            f.playhead = (f.playhead + time.delta_secs_f64()*f.speed).min(f.duration());
            if f.playhead >= f.duration() { f.playing = false; }
        }
    }
}

fn acceleration(r: &Telemetry, inverse: bool, sign: f32) -> Option<Vec3> {
    let a = orientation(r,inverse)? * Vec3::new(r.ax,r.ay,r.az) - Vec3::Z * (sign * 9.80665);
    a.is_finite().then_some(a)
}

// Explicit opt-in. Low rotation cannot by itself prove that a vehicle is at rest.
fn startup_bias(records: &[Telemetry], times: &[f64], first: usize, inverse: bool, sign: f32)
    -> Option<(usize, Vec3)> {
    let t0 = *times.get(first)?;
    let end = times.partition_point(|&t| t < t0 + 6.0);
    if end >= records.len() { return None; }
    let mut total = Vec3::ZERO;
    let mut seconds = 0.0;
    let mut count = 0;
    for i in first..=end {
        let r = &records[i];
        let gyro = Vec3::new(r.gx,r.gy,r.gz);
        if !gyro.is_finite() || gyro.length() > 0.05 { return None; }
        if i == first { continue; }
        let dt = (times[i]-times[i-1]) as f32;
        if dt > 0.25 { return None; }
        if dt <= 0.0 || times[i-1] < t0+3.0 { continue; }
        let a = acceleration(r,inverse,sign)?;
        if a.length() > 1.0 { return None; }
        total += a * dt;
        seconds += dt;
        count += 1;
    }
    if seconds < 2.7 || count < 20 { return None; }
    Some((end,total/seconds))
}

// Optional direct relative altitude in metres. Validate before touching either
// output so bad or absent data cannot leave a partially replaced trajectory.
fn use_relative_height(records: &[Telemetry], times: &[f64], start: usize,
    positions: &mut [Vec3], velocities: &mut [Vec3]) -> bool {
    let Some(origin) = records.get(start).map(|r| r.alt_diff) else { return false; };
    let data = &records[start..];
    if data.iter().all(|r| r.alt_diff == 0.0) ||
        data.iter().any(|r| !(r.alt_diff-origin).is_finite()) { return false; }
    let mut left = start;
    for i in start..records.len() {
        positions[i].z = records[i].alt_diff - origin;
        if i > start && times[i]-times[i-1] > 0.25 { left = i; }
        while left+1 < i && times[i]-times[left+1] >= 0.5 { left += 1; }
        let dt = (times[i]-times[left]) as f32;
        velocities[i].z = if dt >= 0.1 { (positions[i].z-positions[left].z)/dt } else { 0.0 };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;
    #[test] fn calibration_duplicates_and_timing() {
        let mut r = Telemetry::zeroed();
        r.timestamp=35806; r.q0=1.0;
        let mut next=r; next.timestamp+=12;
        let times=timeline(&[Telemetry::zeroed(),r,r,next],34759,0.001);
        assert_eq!(times.len(),4);
        assert!((times[1]-1.047).abs()<1e-9);
        assert_eq!(times[1],times[2]);
        assert!((times[3]-1.059).abs()<1e-9);
    }
    #[test] fn calibration_quaternion_is_invalid() {
        assert!(orientation(&Telemetry::zeroed(),false).is_none());
    }

    #[test]
    fn missing_height_keeps_imu_and_real_height_preserves_xy() {
        let mut data = [Telemetry::zeroed();3];
        let mut p = [Vec3::ONE;3];
        let mut v = [Vec3::ONE;3];
        let t = [0.0,0.2,0.4];
        assert!(!use_relative_height(&data,&t,0,&mut p,&mut v));
        assert_eq!(p,[Vec3::ONE;3]);
        data[1].alt_diff = f32::NAN;
        assert!(!use_relative_height(&data,&t,0,&mut p,&mut v));
        for (r,h) in data.iter_mut().zip([5.0,6.0,7.0]) { r.alt_diff=h; }
        assert!(use_relative_height(&data,&t,0,&mut p,&mut v));
        assert_eq!(p[2],Vec3::new(1.0,1.0,2.0));
        assert_eq!(v[2],Vec3::new(1.0,1.0,5.0));
    }
    #[test]
    fn stationary_start_rejects_rotation_and_ignores_baro() {
        let mut r = Telemetry::zeroed();
        r.q0=1.0; r.az=9.60665; r.alt_diff=f32::NAN;
        let mut data=vec![r; 701];
        let times:Vec<_>=(0..701).map(|i| i as f64/100.0).collect();
        let (end,b)=startup_bias(&data,&times,0,false,1.0).unwrap();
        assert_eq!(end,600);
        assert!((b.z+0.2).abs()<0.0001);
        data[30].gx=0.2;
        assert!(startup_bias(&data,&times,0,false,1.0).is_none());
    }
}
