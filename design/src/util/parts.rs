use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use anyhow::Error;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Parts {
    #[serde(default)]
    pub resistors: Vec<f64>,

    #[serde(default)]
    pub capacitors: Vec<f64>,

    #[serde(default)]
    pub inductors: Vec<f64>,
}

impl Parts {
    pub fn from_reader(reader: impl Read) -> Result<Self, Error> {
        let parts: Self = serde_json::from_reader(reader)?;
        Ok(parts)
    }

    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, Error> {
        let reader = BufReader::new(File::open(&path)?);
        Self::from_reader(reader)
    }
}
