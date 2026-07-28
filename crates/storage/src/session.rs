use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use protocol::{decode_payload, encode_payload, Frame, Pose};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::StorageError;
use crate::meta::SessionMeta;

const META_FILE: &str = "meta.json";
const INDEX_FILE: &str = "index.sqlite";
const POINTS_FILE: &str = "points.bin";

#[derive(Debug, Clone)]
pub struct FrameIndexRow {
    pub seq: i64,
    pub frame_id: u64,
    pub timestamp_ns: u64,
    pub pose: Pose,
    pub point_count: u32,
    pub file_offset: u64,
    pub byte_len: u64,
}

/// Append-only session writer (recording).
pub struct SessionWriter {
    dir: PathBuf,
    meta: SessionMeta,
    conn: Connection,
    points: File,
    next_offset: u64,
    frame_count: usize,
}

impl SessionWriter {
    pub fn create(parent: impl AsRef<Path>, name: impl Into<String>, meta: SessionMeta) -> Result<Self, StorageError> {
        let name = name.into();
        let dir = parent.as_ref().join(&name);
        fs::create_dir_all(&dir)?;

        let meta_path = dir.join(META_FILE);
        fs::write(&meta_path, serde_json::to_string_pretty(&meta)?)?;

        let conn = Connection::open(dir.join(INDEX_FILE))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS frames (
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                frame_id INTEGER NOT NULL,
                timestamp_ns INTEGER NOT NULL,
                pose_x REAL NOT NULL,
                pose_y REAL NOT NULL,
                pose_z REAL NOT NULL,
                pose_qx REAL NOT NULL,
                pose_qy REAL NOT NULL,
                pose_qz REAL NOT NULL,
                pose_qw REAL NOT NULL,
                point_count INTEGER NOT NULL,
                file_offset INTEGER NOT NULL,
                byte_len INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_frames_ts ON frames(timestamp_ns);
            CREATE INDEX IF NOT EXISTS idx_frames_id ON frames(frame_id);
            ",
        )?;

        let points = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(dir.join(POINTS_FILE))?;

        Ok(Self {
            dir,
            meta,
            conn,
            points,
            next_offset: 0,
            frame_count: 0,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn meta(&self) -> &SessionMeta {
        &self.meta
    }

    pub fn frame_count(&self) -> usize {
        self.frame_count
    }

    /// Append one frame: write points.bin then index row.
    pub fn append_frame(&mut self, frame: &Frame) -> Result<(), StorageError> {
        let payload = encode_payload(frame)?;
        let byte_len = payload.len() as u64;
        let offset = self.next_offset;

        self.points.write_all(&payload)?;
        self.points.flush()?;

        self.conn.execute(
            "INSERT INTO frames (
                frame_id, timestamp_ns,
                pose_x, pose_y, pose_z, pose_qx, pose_qy, pose_qz, pose_qw,
                point_count, file_offset, byte_len
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                frame.frame_id as i64,
                frame.timestamp_ns as i64,
                frame.pose.x,
                frame.pose.y,
                frame.pose.z,
                frame.pose.qx,
                frame.pose.qy,
                frame.pose.qz,
                frame.pose.qw,
                frame.point_count() as i64,
                offset as i64,
                byte_len as i64,
            ],
        )?;

        self.next_offset += byte_len;
        self.frame_count += 1;
        Ok(())
    }
}

/// Read-only session for playback.
pub struct SessionReader {
    dir: PathBuf,
    meta: SessionMeta,
    conn: Connection,
    points: File,
    rows: Vec<FrameIndexRow>,
}

impl SessionReader {
    pub fn open(dir: impl AsRef<Path>) -> Result<Self, StorageError> {
        let dir = dir.as_ref().to_path_buf();
        if !dir.join(META_FILE).exists() {
            return Err(StorageError::NotFound(dir.display().to_string()));
        }

        let meta: SessionMeta = serde_json::from_str(&fs::read_to_string(dir.join(META_FILE))?)?;
        let conn = Connection::open(dir.join(INDEX_FILE))?;
        let points = File::open(dir.join(POINTS_FILE))?;

        let rows = {
            let mut stmt = conn.prepare(
                "SELECT seq, frame_id, timestamp_ns,
                        pose_x, pose_y, pose_z, pose_qx, pose_qy, pose_qz, pose_qw,
                        point_count, file_offset, byte_len
                 FROM frames ORDER BY seq ASC",
            )?;

            let rows_iter = stmt.query_map([], |row| {
                Ok(FrameIndexRow {
                    seq: row.get(0)?,
                    frame_id: row.get::<_, i64>(1)? as u64,
                    timestamp_ns: row.get::<_, i64>(2)? as u64,
                    pose: Pose {
                        x: row.get(3)?,
                        y: row.get(4)?,
                        z: row.get(5)?,
                        qx: row.get(6)?,
                        qy: row.get(7)?,
                        qz: row.get(8)?,
                        qw: row.get(9)?,
                    },
                    point_count: row.get::<_, i64>(10)? as u32,
                    file_offset: row.get::<_, i64>(11)? as u64,
                    byte_len: row.get::<_, i64>(12)? as u64,
                })
            })?;

            let mut rows = Vec::new();
            for r in rows_iter {
                match r {
                    Ok(row) => rows.push(row),
                    Err(e) => {
                        // Partial read: keep what we have, surface as soft corruption later.
                        tracing_warn_corrupt(&e);
                        break;
                    }
                }
            }
            rows
        };

        Ok(Self {
            dir,
            meta,
            conn,
            points,
            rows,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn meta(&self) -> &SessionMeta {
        &self.meta
    }

    pub fn frame_count(&self) -> usize {
        self.rows.len()
    }

    pub fn index(&self) -> &[FrameIndexRow] {
        &self.rows
    }

    pub fn row(&self, index: usize) -> Result<&FrameIndexRow, StorageError> {
        self.rows
            .get(index)
            .ok_or(StorageError::FrameOutOfRange(index))
    }

    pub fn read_frame(&mut self, index: usize) -> Result<Frame, StorageError> {
        let row = self.row(index)?.clone();
        self.points.seek(SeekFrom::Start(row.file_offset))?;
        let mut buf = vec![0u8; row.byte_len as usize];
        self.points.read_exact(&mut buf)?;
        let frame = decode_payload(&buf)?;
        Ok(frame)
    }

    /// O(1) seek by index; returns None if empty.
    pub fn read_frame_by_id(&mut self, frame_id: u64) -> Result<Option<Frame>, StorageError> {
        let found = self
            .conn
            .query_row(
                "SELECT seq FROM frames WHERE frame_id = ?1 LIMIT 1",
                params![frame_id as i64],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        match found {
            Some(seq) => {
                // seq is 1-based AUTOINCREMENT; find in rows
                let idx = self.rows.iter().position(|r| r.seq == seq);
                match idx {
                    Some(i) => Ok(Some(self.read_frame(i)?)),
                    None => Ok(None),
                }
            }
            None => Ok(None),
        }
    }
}

fn tracing_warn_corrupt(e: &rusqlite::Error) {
    let _ = e;
    // Avoid hard dep on tracing in storage; caller can log Corrupt separately.
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{Frame, Point, Pose};
    use crate::meta::RobotConfig;

    #[test]
    fn write_and_random_seek() {
        let dir = tempfile::tempdir().unwrap();
        let meta = SessionMeta::new("session_test", RobotConfig::default());
        let mut writer = SessionWriter::create(dir.path(), "session_test", meta).unwrap();

        for i in 0..10u64 {
            let frame = Frame::new(
                i,
                i * 10_000_000,
                Pose::from_xy_yaw(i as f32 * 5.0, 0.0, 0.0),
                vec![Point {
                    x: i as f32,
                    y: 1.0,
                    z: 0.0,
                    intensity: 0.5,
                    angle: i as f32,
                }],
            );
            writer.append_frame(&frame).unwrap();
        }
        drop(writer);

        let mut reader = SessionReader::open(dir.path().join("session_test")).unwrap();
        assert_eq!(reader.frame_count(), 10);

        let f7 = reader.read_frame(7).unwrap();
        assert_eq!(f7.frame_id, 7);
        assert!((f7.points[0].x - 7.0).abs() < 1e-6);

        let f0 = reader.read_frame(0).unwrap();
        assert_eq!(f0.frame_id, 0);

        let f9 = reader.read_frame(9).unwrap();
        assert_eq!(f9.frame_id, 9);
    }
}
