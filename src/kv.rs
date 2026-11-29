use crate::{KvsError, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{BufReader, BufWriter, Write},
    path::PathBuf,
};

/// The key-value store.
pub struct KvStore {
    log: BufWriter<File>,
    index: HashMap<String, String>,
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

        let reader = BufReader::new(File::open(path.join("kvs.log"))?);

        let mut index = HashMap::new();

        // Replay the log one command at a time. The BufReader reads the file in chunks
        // (few system calls), and the stream deserializer yields one Command at a time,
        // so memory stays constant regardless of log size.
        let stream = serde_json::Deserializer::from_reader(reader).into_iter::<Command>();
        for cmd in stream {
            match cmd? {
                Command::Set { key, value } => {
                    index.insert(key, value);
                }
                Command::Rm { key } => {
                    index.remove(&key);
                }
            }
        }

        Ok(KvStore {
            log: BufWriter::new(file),
            index,
        })
    }

    /// Set the value of a string key to a string.
    pub fn set(&mut self, key: String, value: String) -> Result<()> {
        let cmd = Command::Set {
            key: key.clone(),
            value: value.clone(),
        };

        serde_json::to_writer(&mut self.log, &cmd)?;
        self.log.flush()?;
        self.index.insert(key, value);

        Ok(())
    }

    /// Get the string value of a string key. Returns `None` if the key doesn't exist.
    pub fn get(&mut self, key: String) -> Result<Option<String>> {
        Ok(self.index.get(&key).cloned())
    }

    /// Remove a given key. Errors if the key doesn't exist.
    pub fn remove(&mut self, key: String) -> Result<()> {
        if !self.index.contains_key(&key) {
            return Err(KvsError::KeyNotFound);
        }
        let cmd = Command::Rm { key: key.clone() };
        serde_json::to_writer(&mut self.log, &cmd)?;
        self.log.flush()?;

        self.index.remove(&key);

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
