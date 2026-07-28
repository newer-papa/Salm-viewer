use std::io::{Cursor, Read, Write};

use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};

use crate::error::ProtocolError;
use crate::flags::{HAS_ANGLE, HAS_INTENSITY};
use crate::frame::{Frame, Point};
use crate::pose::Pose;

pub const FRAME_MAGIC: [u8; 4] = *b"PCFR";
pub const PROTOCOL_VERSION: u16 = 1;

const HEADER_SIZE: usize = 4  // magic
    + 2  // version
    + 8  // frame_id
    + 8  // timestamp_ns
    + 7 * 4 // pose f32s
    + 4  // point_count
    + 4; // flags

const POINT_SIZE: usize = 5 * 4; // x y z intensity angle

/// Encode a frame with u32 LE length prefix + header + points.
pub fn encode_frame(frame: &Frame) -> Result<Vec<u8>, ProtocolError> {
    let payload_len = HEADER_SIZE + frame.points.len() * POINT_SIZE;
    let mut buf = Vec::with_capacity(4 + payload_len);
    buf.write_u32::<LittleEndian>(payload_len as u32)?;

    buf.write_all(&FRAME_MAGIC)?;
    buf.write_u16::<LittleEndian>(PROTOCOL_VERSION)?;
    buf.write_u64::<LittleEndian>(frame.frame_id)?;
    buf.write_u64::<LittleEndian>(frame.timestamp_ns)?;
    write_pose(&mut buf, &frame.pose)?;
    buf.write_u32::<LittleEndian>(frame.point_count())?;
    buf.write_u32::<LittleEndian>(frame.flags)?;

    for p in &frame.points {
        buf.write_f32::<LittleEndian>(p.x)?;
        buf.write_f32::<LittleEndian>(p.y)?;
        buf.write_f32::<LittleEndian>(p.z)?;
        buf.write_f32::<LittleEndian>(p.intensity)?;
        buf.write_f32::<LittleEndian>(p.angle)?;
    }

    Ok(buf)
}

/// Decode a full message starting with length prefix.
pub fn decode_frame(data: &[u8]) -> Result<Frame, ProtocolError> {
    if data.len() < 4 {
        return Err(ProtocolError::Truncated {
            need: 4,
            have: data.len(),
        });
    }
    let mut cur = Cursor::new(data);
    let declared = cur.read_u32::<LittleEndian>()?;
    let payload = &data[4..];
    if payload.len() < declared as usize {
        return Err(ProtocolError::Truncated {
            need: 4 + declared as usize,
            have: data.len(),
        });
    }
    if payload.len() != declared as usize {
        // Allow trailing bytes only if exact slice is passed; require exact match for safety.
        return Err(ProtocolError::LengthMismatch {
            declared,
            actual: payload.len(),
        });
    }
    decode_payload(payload)
}

/// Decode header+points without length prefix (e.g. from points.bin slice).
pub fn decode_payload(payload: &[u8]) -> Result<Frame, ProtocolError> {
    if payload.len() < HEADER_SIZE {
        return Err(ProtocolError::Truncated {
            need: HEADER_SIZE,
            have: payload.len(),
        });
    }
    let mut cur = Cursor::new(payload);
    let mut magic = [0u8; 4];
    cur.read_exact(&mut magic)?;
    if magic != FRAME_MAGIC {
        return Err(ProtocolError::BadMagic(magic));
    }
    let version = cur.read_u16::<LittleEndian>()?;
    if version != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(version));
    }
    let frame_id = cur.read_u64::<LittleEndian>()?;
    let timestamp_ns = cur.read_u64::<LittleEndian>()?;
    let pose = read_pose(&mut cur)?;
    let point_count = cur.read_u32::<LittleEndian>()? as usize;
    let flags = cur.read_u32::<LittleEndian>()?;

    let expected = HEADER_SIZE + point_count * POINT_SIZE;
    if payload.len() != expected {
        return Err(ProtocolError::PointCountInconsistent);
    }

    let has_intensity = (flags & HAS_INTENSITY) != 0;
    let has_angle = (flags & HAS_ANGLE) != 0;

    let mut points = Vec::with_capacity(point_count);
    for _ in 0..point_count {
        let x = cur.read_f32::<LittleEndian>()?;
        let y = cur.read_f32::<LittleEndian>()?;
        let z = cur.read_f32::<LittleEndian>()?;
        let intensity = if has_intensity {
            cur.read_f32::<LittleEndian>()?
        } else {
            let _ = cur.read_f32::<LittleEndian>()?;
            0.0
        };
        let angle = if has_angle {
            cur.read_f32::<LittleEndian>()?
        } else {
            let _ = cur.read_f32::<LittleEndian>()?;
            0.0
        };
        points.push(Point {
            x,
            y,
            z,
            intensity,
            angle,
        });
    }

    Ok(Frame {
        frame_id,
        timestamp_ns,
        pose,
        points,
        flags,
    })
}

/// Size of one encoded frame payload (no length prefix), for storage indexing.
pub fn payload_byte_len(point_count: usize) -> u64 {
    (HEADER_SIZE + point_count * POINT_SIZE) as u64
}

/// Encode payload only (no length prefix) for appending to points.bin.
pub fn encode_payload(frame: &Frame) -> Result<Vec<u8>, ProtocolError> {
    let full = encode_frame(frame)?;
    Ok(full[4..].to_vec())
}

fn write_pose(w: &mut impl Write, pose: &Pose) -> Result<(), ProtocolError> {
    w.write_f32::<LittleEndian>(pose.x)?;
    w.write_f32::<LittleEndian>(pose.y)?;
    w.write_f32::<LittleEndian>(pose.z)?;
    w.write_f32::<LittleEndian>(pose.qx)?;
    w.write_f32::<LittleEndian>(pose.qy)?;
    w.write_f32::<LittleEndian>(pose.qz)?;
    w.write_f32::<LittleEndian>(pose.qw)?;
    Ok(())
}

fn read_pose(r: &mut impl Read) -> Result<Pose, ProtocolError> {
    Ok(Pose {
        x: r.read_f32::<LittleEndian>()?,
        y: r.read_f32::<LittleEndian>()?,
        z: r.read_f32::<LittleEndian>()?,
        qx: r.read_f32::<LittleEndian>()?,
        qy: r.read_f32::<LittleEndian>()?,
        qz: r.read_f32::<LittleEndian>()?,
        qw: r.read_f32::<LittleEndian>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flags::{HAS_ANGLE, HAS_INTENSITY};

    fn sample_frame() -> Frame {
        Frame::new(
            42,
            1_000_000_000,
            Pose::from_xy_yaw(10.0, 20.0, 0.5),
            vec![
                Point {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    intensity: 0.8,
                    angle: 45.0,
                },
                Point {
                    x: -1.0,
                    y: 0.5,
                    z: 0.0,
                    intensity: 0.2,
                    angle: -10.0,
                },
            ],
        )
    }

    #[test]
    fn roundtrip() {
        let frame = sample_frame();
        let bytes = encode_frame(&frame).unwrap();
        let decoded = decode_frame(&bytes).unwrap();
        assert_eq!(decoded.frame_id, 42);
        assert_eq!(decoded.points.len(), 2);
        assert!((decoded.points[0].intensity - 0.8).abs() < 1e-6);
        assert!((decoded.pose.x - 10.0).abs() < 1e-6);
    }

    #[test]
    fn reject_bad_magic() {
        let mut bytes = encode_frame(&sample_frame()).unwrap();
        bytes[4] = b'X';
        match decode_frame(&bytes) {
            Err(ProtocolError::BadMagic(_)) => {}
            other => panic!("expected BadMagic, got {other:?}"),
        }
    }

    #[test]
    fn payload_roundtrip() {
        let frame = sample_frame();
        let payload = encode_payload(&frame).unwrap();
        let decoded = decode_payload(&payload).unwrap();
        assert_eq!(decoded.flags, HAS_INTENSITY | HAS_ANGLE);
        assert_eq!(decoded.point_count(), 2);
    }
}
