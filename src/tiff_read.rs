//! Present palette and white-is-zero pixels to the TIFF decoder without changing the file.
//! The original photometric values remain available to the caller as display metadata.
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
};

pub(crate) struct TiffRead {
    reader: BufReader<File>,
    patches: BTreeMap<u64, u8>,
    pub photometric: Vec<Option<u16>>,
    pub little_endian: bool,
}

impl TiffRead {
    pub fn new(file: File) -> io::Result<Self> {
        let mut reader = BufReader::new(file);
        let mut header = [0u8; 16];
        reader.read_exact(&mut header[..8])?;
        let little = match &header[..2] {
            b"II" => true,
            b"MM" => false,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "TIFF 字节序无效",
                ));
            }
        };
        let short = |b: &[u8]| {
            if little {
                u16::from_le_bytes([b[0], b[1]])
            } else {
                u16::from_be_bytes([b[0], b[1]])
            }
        };
        let word = |b: &[u8]| {
            if little {
                u32::from_le_bytes(b[..4].try_into().unwrap())
            } else {
                u32::from_be_bytes(b[..4].try_into().unwrap())
            }
        };
        let long = |b: &[u8]| {
            if little {
                u64::from_le_bytes(b[..8].try_into().unwrap())
            } else {
                u64::from_be_bytes(b[..8].try_into().unwrap())
            }
        };
        let big = match short(&header[2..]) {
            42 => false,
            43 => true,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "TIFF 文件头无效",
                ));
            }
        };
        let mut offset = if big {
            reader.read_exact(&mut header[8..16])?;
            if short(&header[4..]) != 8 || short(&header[6..]) != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "BigTIFF 偏移格式无效",
                ));
            }
            long(&header[8..])
        } else {
            u64::from(word(&header[4..]))
        };
        let mut patches = BTreeMap::new();
        let mut photometric = Vec::new();
        let mut visited = HashSet::new();
        while offset != 0 {
            if !visited.insert(offset) || visited.len() > 1_000_000 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "TIFF 页面索引循环或过多",
                ));
            }
            reader.seek(SeekFrom::Start(offset))?;
            let mut count_bytes = [0u8; 8];
            let count_size = if big { 8 } else { 2 };
            reader.read_exact(&mut count_bytes[..count_size])?;
            let count = if big {
                long(&count_bytes)
            } else {
                u64::from(short(&count_bytes))
            };
            if count > 65536 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "TIFF 页面标签过多",
                ));
            }
            let entry_size = if big { 20u64 } else { 12 };
            let mut photo = None;
            for _ in 0..count {
                let pos = reader.stream_position()?;
                let mut entry = [0u8; 20];
                reader.read_exact(&mut entry[..entry_size as usize])?;
                let entries = if big {
                    long(&entry[4..])
                } else {
                    u64::from(word(&entry[4..]))
                };
                let value_offset = if big { 12 } else { 8 };
                if short(&entry) == 262 && short(&entry[2..]) == 3 && entries == 1 {
                    let value = short(&entry[value_offset..]);
                    photo = Some(value);
                    if value == 0 || value == 3 {
                        let bytes = if little {
                            1u16.to_le_bytes()
                        } else {
                            1u16.to_be_bytes()
                        };
                        patches.insert(pos + value_offset as u64, bytes[0]);
                        patches.insert(pos + value_offset as u64 + 1, bytes[1]);
                    }
                }
            }
            photometric.push(photo);
            let mut next = [0u8; 8];
            reader.read_exact(&mut next[..if big { 8 } else { 4 }])?;
            offset = if big {
                long(&next)
            } else {
                u64::from(word(&next))
            };
        }
        reader.seek(SeekFrom::Start(0))?;
        Ok(Self {
            reader,
            patches,
            photometric,
            little_endian: little,
        })
    }
}
impl Read for TiffRead {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let start = self.reader.stream_position()?;
        let count = self.reader.read(buf)?;
        for (&pos, &value) in self
            .patches
            .range(start..start.saturating_add(count as u64))
        {
            buf[(pos - start) as usize] = value;
        }
        Ok(count)
    }
}
impl Seek for TiffRead {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.reader.seek(pos)
    }
}
