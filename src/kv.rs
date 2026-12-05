use crate::{KvsError, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::PathBuf,
};

const COMPACTION_THRESHOLD: u64 = 1024 * 1024;

/// The key-value store.
pub struct KvStore {
    path: PathBuf,
    log: BufWriter<File>,
    reader: BufReader<File>,
    index: HashMap<String, CommandPos>,
    uncompacted: u64,
}

impl KvStore {
    /// Open the KvStore at a given path.
    pub fn open(path: impl Into<PathBuf>) -> Result<KvStore> {
        let path: PathBuf = path.into();
        std::fs::create_dir_all(&path)?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path.join("kvs.log"))?;

        let mut reader = BufReader::new(File::open(path.join("kvs.log"))?);

        let mut index = HashMap::new();

        // Replay the log one command at a time. The BufReader reads the file in chunks
        // (few system calls), and the stream deserializer yields one Command at a time,
        // so memory stays constant regardless of log size.
        // It nows records positions, not values.
        let mut pos = 0;
        let mut uncompacted = 0;
        let mut stream = serde_json::Deserializer::from_reader(&mut reader).into_iter::<Command>();
        while let Some(cmd) = stream.next() {
            let new_pos = stream.byte_offset() as u64;
            match cmd? {
                Command::Set { key, .. } => {
                    if let Some(old_cmd) = index.insert(
                        key,
                        CommandPos {
                            pos,
                            len: new_pos - pos,
                        },
                    ) {
                        uncompacted += old_cmd.len;
                    }
                }
                Command::Rm { key } => {
                    if let Some(old_cmd) = index.remove(&key) {
                        uncompacted += old_cmd.len;
                    }
                    uncompacted += new_pos - pos;
                }
            }
            pos = new_pos;
        }

        Ok(KvStore {
            path,
            log: BufWriter::new(file),
            reader,
            index,
            uncompacted,
        })
    }

    /// Set the value of a string key to a string.
    pub fn set(&mut self, key: String, value: String) -> Result<()> {
        let cmd = Command::Set {
            key: key.clone(),
            value,
        };
        let pos = self.log.seek(SeekFrom::End(0))?;
        serde_json::to_writer(&mut self.log, &cmd)?;
        self.log.flush()?;
        let new_pos = self.log.seek(SeekFrom::End(0))?;

        if let Some(old_cmd) = self.index.insert(
            key,
            CommandPos {
                pos,
                len: new_pos - pos,
            },
        ) {
            self.uncompacted += old_cmd.len;
        }

        if self.uncompacted > COMPACTION_THRESHOLD {
            self.compact()?;
        }

        Ok(())
    }

    /// Get the string value of a string key. Returns `None` if the key doesn't exist.
    pub fn get(&mut self, key: String) -> Result<Option<String>> {
        match self.index.get(&key) {
            Some(cmd_pos) => {
                self.reader.seek(SeekFrom::Start(cmd_pos.pos))?;
                let cmd_reader = (&mut self.reader).take(cmd_pos.len);
                match serde_json::from_reader(cmd_reader)? {
                    Command::Set { value, .. } => Ok(Some(value)),
                    Command::Rm { .. } => Err(KvsError::UnexpectedCommandType),
                }
            }
            None => Ok(None),
        }
    }

    /// Remove a given key. Errors if the key doesn't exist.
    pub fn remove(&mut self, key: String) -> Result<()> {
        if !self.index.contains_key(&key) {
            return Err(KvsError::KeyNotFound);
        }
        let cmd = Command::Rm { key: key.clone() };

        let pos = self.log.seek(SeekFrom::End(0))?;
        serde_json::to_writer(&mut self.log, &cmd)?;
        self.log.flush()?;
        let new_pos = self.log.seek(SeekFrom::End(0))?;

        if let Some(old_cmd) = self.index.remove(&key) {
            self.uncompacted += old_cmd.len;
        }
        self.uncompacted += new_pos - pos;

        Ok(())
    }

    fn compact(&mut self) -> Result<()> {
        let compact_path = self.path.join("kvs.log.compact");
        let mut compact_writer = BufWriter::new(File::create(&compact_path)?);

        let mut new_pos = 0;
        for cmd_pos in self.index.values_mut() {
            self.reader.seek(SeekFrom::Start(cmd_pos.pos))?;
            let mut cmd_reader = (&mut self.reader).take(cmd_pos.len);
            let len = io::copy(&mut cmd_reader, &mut compact_writer)?;
            *cmd_pos = CommandPos { pos: new_pos, len };
            new_pos += len;
        }
        compact_writer.flush()?;

        let log_path = self.path.join("kvs.log");
        std::fs::rename(&compact_path, &log_path)?;

        self.log = BufWriter::new(OpenOptions::new().append(true).open(&log_path)?);
        self.reader = BufReader::new(File::open(&log_path)?);

        self.uncompacted = 0;

        Ok(())
    }
}

/// A command stored in the log
///
/// Serialized as JSON: human-readable, so the log is easy to inspect and debug.
/// A binary format like biincode would be smaller and faster.
#[derive(Serialize, Deserialize, Debug)]
enum Command {
    Set { key: String, value: String },
    Rm { key: String },
}

struct CommandPos {
    pos: u64,
    len: u64,
}
