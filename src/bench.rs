// Offline, for tabletop tests only. Sustained low dynamics are treated as rest.
// Flight replay must not assume that a quiet interval implies zero speed.
use bevy::prelude::Vec3;

// Mark whole runs only after they meet the minimum dwell time.
fn rests(times: &[f64], quiet: &[bool]) -> Vec<bool> {
    let mut mask = vec![false; times.len()];
    let mut i = 0;
    while i < times.len() {
        if !quiet[i] { i += 1; continue; }
        let begin = i;
        i += 1;
        while i < times.len() && quiet[i] && times[i]-times[i-1] <= 0.25 { i += 1; }
        if times[i-1]-times[begin] >= 0.6 {
            mask[begin..i].fill(true);
        }
    }
    mask
}

pub fn correct(times: &[f64], quiet: &[bool], valid: &[bool],
    positions: &mut [Vec3], velocities: &mut [Vec3]) -> Vec<bool> {
    let mask = rests(times,quiet);
    let mut begin = 0;
    while begin < times.len() {
        let mut end = begin+1;
        while end < times.len() && valid[end] && valid[end-1] &&
            times[end]-times[end-1] <= 0.25 { end+=1; }

        // Velocity was integrated before this pass. Remove the accumulated
        // velocity error linearly in time between consecutive rest anchors.
        // Never extrapolate a future correction across a sensor dropout.
        let mut left = begin;
        let mut offset = velocities[begin];
        velocities[begin] = Vec3::ZERO;
        for right in begin+1..end {
            if !mask[right] { continue; }
            let next = velocities[right];
            let duration = times[right]-times[left];
            for j in left+1..right {
                let f = if duration > 0.0 { ((times[j]-times[left])/duration) as f32 } else { 0.0 };
                velocities[j] -= offset.lerp(next,f);
            }
            velocities[right] = Vec3::ZERO;
            left = right;
            offset = next;
        }
        for v in &mut velocities[left+1..end] { *v -= offset; }
        begin = end;
    }
    let mut p = Vec3::ZERO;
    for i in 0..times.len() {
        if i>0 && valid[i] && valid[i-1] {
            let dt = times[i]-times[i-1];
            if dt>0.0 && dt<=0.25 {
                p += (velocities[i-1]+velocities[i]) * (0.5*dt as f32);
            }
        }
        positions[i] = p;
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_linear_velocity_error_without_erasing_translation() {
        let t: Vec<_> = (0..=30).map(|i| i as f64/10.0).collect();
        let quiet: Vec<_> = t.iter().map(|&x| x<=1.0 || x>=2.0).collect();
        let mut v: Vec<_> = t.iter().map(|&x| Vec3::Y*(x as f32*0.3)
            + Vec3::X*(1.0-2.0*(x as f32-1.5).abs()).max(0.0)).collect();
        let mut p = vec![Vec3::ZERO;31];
        correct(&t,&quiet,&[true;31],&mut p,&mut v);
        assert!(p[30].distance(Vec3::X*0.5)<1e-5);
        assert_eq!(v[30],Vec3::ZERO);
    }
    #[test]
    fn gaps_and_duplicates_do_not_count_as_rest_time() {
        assert!(!rests(&[0.0,0.0,0.2,0.9,1.1], &[true;5]).contains(&true));
    }
}
