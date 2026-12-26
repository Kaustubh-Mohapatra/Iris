use bytemuck::{Pod, Zeroable};
use std::{fs, io, mem::size_of, path::Path};

#[cfg(not(target_endian = "little"))]
compile_error!("IRIS requires a little-endian host");

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Telemetry {
    pub timestamp: u32,
    pub ax: f32,
    pub ay: f32,
    pub az: f32,
    pub gx: f32,
    pub gy: f32,
    pub gz: f32,
    pub mx: f32,
    pub my: f32,
    pub mz: f32,
    pub q0: f32,
    pub q1: f32,
    pub q2: f32,
    pub q3: f32,
    pub roll: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub pr: f32,
    pub rr: f32,
    pub yr: f32,
    pub pressure: f32,
    pub alt_diff: f32,
}

pub const HEADER_SIZE: usize = 16;
pub const RECORD_SIZE: usize = size_of::<Telemetry>();
const _: [(); 88] = [(); RECORD_SIZE];
const MAGIC: &[u8; 8] = b"AETHER\0\0";
const VERSION: u32 = 1;

#[derive(Debug)]
pub struct Header {
    pub version: u32,
    pub start_time: u32,
}

fn invalid_data(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub fn decode_telemetry(bytes: &[u8]) -> io::Result<(Header, Vec<Telemetry>)> {
    if bytes.len() < HEADER_SIZE {
        return Err(invalid_data("Incomplete telemetry header"));
    }

    if &bytes[..8] != MAGIC.as_slice() {
        return Err(invalid_data("Invalid AETHER magic string"));
    }

    // Length was checked above, so both slices have exactly four bytes.
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let start_time = u32::from_le_bytes(bytes[12..16].try_into().unwrap());

    if version != VERSION {
        return Err(invalid_data("Unsupported telemetry file version"));
    }

    let payload = &bytes[HEADER_SIZE..];
    if payload.len() % RECORD_SIZE != 0 {
        return Err(invalid_data("Incomplete telemetry record at end of file"));
    }

    let mut records = Vec::with_capacity(payload.len() / RECORD_SIZE);
    for chunk in payload.chunks_exact(RECORD_SIZE) {
        // Preserve every record, including calibration zeros and duplicates.
        records.push(bytemuck::pod_read_unaligned::<Telemetry>(chunk));
    }

    Ok((Header { version, start_time }, records))
}

pub fn load_telemetry(path: &Path) -> io::Result<(Header, Vec<Telemetry>)> {
    decode_telemetry(&fs::read(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_every_record_and_rejects_truncation() {
        let mut bytes=MAGIC.to_vec();
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&34759u32.to_le_bytes());
        bytes.extend_from_slice(&[0;RECORD_SIZE]);
        bytes.extend_from_slice(&35806u32.to_le_bytes());
        for n in 1..=21 { bytes.extend_from_slice(&(n as f32).to_le_bytes()); }
        let (h,r)=decode_telemetry(&bytes).unwrap();
        assert_eq!(h.start_time,34759);
        assert_eq!(r.len(),2);
        assert!(bytemuck::bytes_of(&r[0]).iter().all(|&b|b==0));
        assert_eq!(r[1].timestamp,35806);
        assert_eq!(r[1].q0,10.0);
        assert_eq!(r[1].alt_diff,21.0);
        assert!(decode_telemetry(&bytes[..bytes.len()-1]).is_err());
    }
}
