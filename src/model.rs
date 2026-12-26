use bevy::{asset::RenderAssetUsages, prelude::*, render::mesh::PrimitiveTopology};
use std::path::Path;

fn triangle(positions: &mut Vec<[f32;3]>, normals: &mut Vec<[f32;3]>, a: Vec3,b: Vec3,c: Vec3) {
    let n=(b-a).cross(c-a);
    if !n.is_finite() || n.length_squared()<1e-12 { return; }
    let n=n.normalize().to_array();
    positions.extend([a.to_array(),b.to_array(),c.to_array()]);
    normals.extend([n;3]);
}
fn make_mesh(p: Vec<[f32;3]>, n: Vec<[f32;3]>) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,n)
}

// A horizontal capsule, with smooth normals shared across the cylinder seams.
pub fn bean(p: &crate::colours::Palette) -> Mesh {
    const R: f32 = 0.55;
    const HALF: f32 = 1.10;
    const STEPS: usize = 20;
    const SIDES: usize = 64;
    // Rings store center of the hemisphere and latitude. Two equators
    // at different X coordinates form the straight cylinder between them.
    let mut rings = Vec::new();
    for k in 0..=STEPS {
        rings.push((-HALF, (k as f32 / STEPS as f32 - 1.0) * std::f32::consts::FRAC_PI_2));
    }
    for k in 0..=STEPS {
        rings.push((HALF, k as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2));
    }
    let vertex = |i: usize, j: usize| {
        let (center, lat) = rings[i];
        let phi = std::f32::consts::TAU * (j % SIDES) as f32 / SIDES as f32;
        let normal = if i == 0 { Vec3::NEG_X }
            else if i + 1 == rings.len() { Vec3::X }
            else { Vec3::new(lat.sin(),lat.cos()*phi.cos(),lat.cos()*phi.sin()) };
        (Vec3::X * center + R * normal, normal)
    };
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    for i in 0..rings.len()-1 {
        for j in 0..SIDES {
            // Neutral nose band and dorsal stripe make yaw and roll visible.
            let shade = if (STEPS+4..STEPS+6).contains(&i) { p.nose_band.linear() }
                else if (j == 0 || j == SIDES-1) && (STEPS..STEPS+5).contains(&i) { p.dorsal_stripe.linear() }
                else { p.aircraft.linear() };
            let (a,b,c,d) = (vertex(i,j),vertex(i+1,j),vertex(i+1,j+1),vertex(i,j+1));
            for tri in [[a,c,b],[a,d,c]] {
                if tri[0].0 == tri[1].0 || tri[1].0 == tri[2].0 || tri[2].0 == tri[0].0 { continue; }
                for (point, normal) in tri {
                    positions.push(point.to_array());
                    normals.push(normal.to_array());
                    colors.push(shade);
                }
            }
        }
    }
    make_mesh(positions,normals).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR,colors)
}

pub fn load_obj(path: &Path) -> Result<Mesh,String> {
    let options=tobj::LoadOptions { triangulate:true,single_index:true,..Default::default() };
    let (models, _materials)=tobj::load_obj(path,&options).map_err(|e| e.to_string())?;
    let mut triangles=Vec::new();
    let mut low=Vec3::splat(f32::INFINITY); let mut high=Vec3::splat(f32::NEG_INFINITY);
    for model in models {
        let m=model.mesh;
        for face in m.indices.chunks_exact(3) {
            let mut tri=[Vec3::ZERO;3];
            for (v,&i) in tri.iter_mut().zip(face) {
                let offset=i as usize*3;
                let xyz=m.positions.get(offset..offset+3).ok_or("Invalid OBJ index")?;
                *v=Vec3::new(xyz[0],xyz[1],xyz[2]);
                if !v.is_finite() { return Err("OBJ contains non-finite coordinates".into()); }
                low=low.min(*v); high=high.max(*v);
            }
            triangles.push(tri);
        }
    }
    let extent=(high-low).max_element();
    if triangles.is_empty() || !extent.is_finite() || extent<=1e-6 { return Err("OBJ contains no usable geometry".into()); }
    let center=(low+high)*0.5; let scale=3.3/extent;
    let mut p=Vec::new(); let mut n=Vec::new();
    for [a,b,c] in triangles { triangle(&mut p,&mut n,(a-center)*scale,(b-center)*scale,(c-center)*scale); }
    if p.is_empty() { return Err("OBJ contains only degenerate triangles".into()); }
    Ok(make_mesh(p,n))
}

// An unlit sky dome and two receding ridgelines. All colors are linear.
pub fn backdrop(palette: &crate::colours::Palette) -> Mesh {
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut colors = Vec::new();
    let ring = |i:usize,j:usize| {
        let a = std::f32::consts::TAU * (j%160) as f32 / 160.0;
        let relief = |k:f32| 0.48*(a*6.0+k).sin()+0.31*(a*11.0+k).cos()
            +0.23*(a*17.0-k).sin()+0.09*(a*39.0).sin();
        let (r,y,c) = match i {
            0 => (0.0,-0.05,palette.ground.linear()),
            1 => (13.0,-0.05,palette.ground_edge.linear()),
            2 => (24.0,1.4+relief(1.0),palette.near_ridge.linear()),
            3 => (26.0,0.1,palette.valley.linear()),
            4 => (39.0,3.9+2.0*relief(3.0),palette.far_ridge.linear()),
            5 => (44.0,0.0,palette.foothills.linear()),
            6 => (62.0,0.0,palette.horizon.linear()),
            7 => (62.0,7.0,palette.low_sky.linear()),
            8 => (62.0,23.0,palette.middle_sky.linear()),
            9 => (62.0,68.0,palette.upper_sky.linear()),
            _ => (0.0,75.0,palette.zenith.linear()),
        };
        (Vec3::new(r*a.cos(),y,r*a.sin()),[c[0],c[1],c[2],1.0_f32])
    };
    for i in 0..10 {
        for j in 0..160 {
            let (a,b,c,d)=(ring(i,j),ring(i+1,j),ring(i+1,j+1),ring(i,j+1));
            for tri in [[a,c,b],[a,d,c]] {
                let normal=(tri[1].0-tri[0].0).cross(tri[2].0-tri[0].0).normalize_or_zero();
                if normal==Vec3::ZERO { continue; }
                let light = if (1..=4).contains(&i) {0.68+0.31*normal.x} else {1.0};
                for (v,[red,green,blue,_]) in tri {
                    p.push(v.to_array());
                    n.push(normal.to_array());
                    colors.push([red*light,green*light,blue*light,1.0]);
                }
            }
        }
    }
    make_mesh(p,n).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR,colors)
}
