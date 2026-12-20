//! Reader for the Apple Bento container format that OMF Interchange files are built on.
//!
//! A Bento file is identified by a 24 byte label at the very end of the file. The label
//! points at a table of contents (TOC) that lists every (object, property, type) triple
//! together with where its value lives: either inline in the TOC ("immediate", up to 4
//! bytes) or as one or more (offset, length) segments elsewhere in the file.
//!
//! Format notes come from the Bento 1.0d5 specification as documented in the Omfoo project
//! (zlib-style licence) and the REAPER/Ardour OMF importer (zlib licence). This is an
//! independent implementation.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::Error;

const MAGIC: [u8; 8] = [0xa4, 0x43, 0x4d, 0xa5, 0x48, 0x64, 0x72, 0xd7];

/// Values at or below this size are read into memory when the file is opened. Anything
/// bigger (i.e. audio) stays on disk and is streamed when needed.
const INLINE_LIMIT: u64 = 1 << 20;

/// Bento standard IDs (Bento spec, appendix D).
pub const ID_7BIT_ASCII: u32 = 21;
pub const ID_8BIT_ASCII: u32 = 22;
pub const ID_GLOBAL_TYPE_NAME: u32 = 23;
pub const ID_GLOBAL_PROP_NAME: u32 = 24;

/// Where one piece of a value lives.
#[derive(Debug, Clone)]
pub enum Piece {
    /// Bytes stored in the TOC itself, at this offset into the TOC.
    Immediate(Vec<u8>, u64),
    Offset { offset: u64, len: u64 },
}

/// A property value. Small values are loaded eagerly, large ones keep their file pieces.
#[derive(Debug, Clone)]
pub enum Value {
    Bytes(Vec<u8>),
    Large(Vec<(u64, u64)>),
}

impl Value {
    pub fn len(&self) -> u64 {
        match self {
            Value::Bytes(b) => b.len() as u64,
            Value::Large(p) => p.iter().map(|(_, l)| *l).sum(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(b) => Some(b),
            Value::Large(_) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Property {
    pub prop_id: u32,
    pub type_id: u32,
    pub value: Value,
    /// Where the value's bytes are in the file, piece by piece (offset, length), so that a
    /// value can be changed in place.
    pub locs: Vec<(u64, u64)>,
    /// For each piece, its TOC byte code and where its arguments start within the TOC, so
    /// that a copy of the TOC can point the value somewhere else.
    pub toc: Vec<(u8, u64)>,
}

/// A parsed Bento container: objects with their properties, plus the global name table.
pub struct Bento {
    pub big_endian: bool,
    pub objects: HashMap<u32, Vec<Property>>,
    pub names: HashMap<u32, String>,
    pub file_len: u64,
    pub toc_off: u64,
    pub toc_len: u64,
    /// Bento 1.0d5 (OMF 2): the TOC can be copied and edited.
    pub toc_v2: bool,
}

struct RawItem {
    object: u32,
    property: u32,
    data_type: u32,
    piece: Piece,
    continued: bool,
    code: u8,
    arg: u64,
}

fn rd_u16(b: &[u8], be: bool) -> u16 {
    let a = [b[0], b[1]];
    if be { u16::from_be_bytes(a) } else { u16::from_le_bytes(a) }
}
fn rd_u32(b: &[u8], be: bool) -> u32 {
    let a = [b[0], b[1], b[2], b[3]];
    if be { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) }
}
fn rd_u64(b: &[u8], be: bool) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[..8]);
    if be { u64::from_be_bytes(a) } else { u64::from_le_bytes(a) }
}

/// Number of argument bytes that follow each TOC byte code (Bento 1.0d5).
fn arg_len(code: u8) -> Option<usize> {
    Some(match code {
        1 => 12,
        2 => 8,
        3 | 4 => 4,
        5 | 6 => 8,
        7 | 8 => 12,
        9 => 0,
        10..=17 => 4,
        18..=20 => 8,
        21..=23 => 12,
        24 => 0,
        25 | 26 => 16,
        _ => return None,
    })
}

impl Bento {
    pub fn open(path: &Path) -> Result<Bento, Error> {
        let mut f = File::open(path)?;
        let file_len = f.metadata()?.len();
        if file_len < 256 {
            return Err(Error::NotOmf("file is too small to be an OMF file".into()));
        }
        // Extended label (48 bytes) = extra label (24) + standard label (24).
        let mut tail = [0u8; 48];
        f.seek(SeekFrom::Start(file_len - 48))?;
        f.read_exact(&mut tail)?;
        let label = &tail[24..];
        if label[..8] != MAGIC {
            return Err(Error::NotOmf("no Bento/OMF signature at the end of the file".into()));
        }
        let major_raw = u16::from_le_bytes([label[12], label[13]]);
        let big_endian = match major_raw {
            0x0001 | 0x0002 => false,
            0x0100 | 0x0200 => true,
            _ => return Err(Error::NotOmf(format!("unknown Bento version {major_raw:#06x}"))),
        };
        let be = big_endian;
        let block_size = rd_u16(&label[10..], be) as u64 * 1024;
        let major = rd_u16(&label[12..], be);
        let minor = rd_u16(&label[14..], be);
        let mut toc_off = rd_u32(&label[16..], be) as u64;
        let mut toc_len = rd_u32(&label[20..], be) as u64;
        // 64-bit "extra" label used by large files.
        let extra_magic: [u8; 8] = [0xa5, 0x43, 0x4d, 0xa5, 0x48, 0x64, 0x72, 0xd7];
        if toc_len == 0 && minor == 1 && tail[..8] == extra_magic {
            toc_off = rd_u64(&tail[8..], be);
            toc_len = rd_u64(&tail[16..], be);
        }
        if toc_len < 16 || toc_off.checked_add(toc_len).map_or(true, |e| e > file_len) {
            return Err(Error::Corrupt("table of contents is out of range".into()));
        }
        let mut toc = vec![0u8; toc_len as usize];
        f.seek(SeekFrom::Start(toc_off))?;
        f.read_exact(&mut toc)?;

        let raw = if major == 1 {
            Self::parse_v1(&toc, be)?
        } else {
            Self::parse_v2(&toc, be, block_size.max(1024))?
        };

        // Group pieces by (object, property, type). A value split over several TOC entries
        // ("continued" entries) is joined in TOC order. OMF never stores two separate values
        // of the same type under one property, so joining every piece with the same key is
        // safe and also tolerates writers that set the continuation flags inconsistently.
        let mut objects: HashMap<u32, Vec<Property>> = HashMap::new();
        let mut pending: Vec<(u32, u32, u32, Vec<Piece>, Vec<(u8, u64)>)> = Vec::new();
        let mut index: HashMap<(u32, u32, u32), usize> = HashMap::new();
        for item in raw {
            let _ = item.continued;
            let key = (item.object, item.property, item.data_type);
            match index.get(&key) {
                Some(&i) => {
                    pending[i].3.push(item.piece);
                    pending[i].4.push((item.code, item.arg));
                }
                None => {
                    index.insert(key, pending.len());
                    pending.push((key.0, key.1, key.2, vec![item.piece], vec![(item.code, item.arg)]));
                }
            }
        }

        for (object, property, data_type, pieces, toc) in pending {
            let locs: Vec<(u64, u64)> = pieces
                .iter()
                .map(|p| match p {
                    Piece::Immediate(b, at) => (toc_off + at, b.len() as u64),
                    Piece::Offset { offset, len } => (*offset, *len),
                })
                .collect();
            let total: u64 = pieces
                .iter()
                .map(|p| match p {
                    Piece::Immediate(b, _) => b.len() as u64,
                    Piece::Offset { len, .. } => *len,
                })
                .sum();
            let value = if total <= INLINE_LIMIT {
                let mut buf = Vec::with_capacity(total as usize);
                for p in &pieces {
                    match p {
                        Piece::Immediate(b, _) => buf.extend_from_slice(b),
                        Piece::Offset { offset, len } => {
                            if offset + len > file_len {
                                return Err(Error::Corrupt(format!(
                                    "value of object {object} points past the end of the file"
                                )));
                            }
                            let start = buf.len();
                            buf.resize(start + *len as usize, 0);
                            f.seek(SeekFrom::Start(*offset))?;
                            f.read_exact(&mut buf[start..])?;
                        }
                    }
                }
                Value::Bytes(buf)
            } else {
                let mut segs = Vec::new();
                for p in pieces {
                    match p {
                        Piece::Offset { offset, len } => {
                            if offset + len > file_len {
                                return Err(Error::Corrupt(format!(
                                    "media of object {object} points past the end of the file"
                                )));
                            }
                            segs.push((offset, len))
                        }
                        Piece::Immediate(..) => {
                            return Err(Error::Corrupt("mixed immediate/large value".into()))
                        }
                    }
                }
                Value::Large(segs)
            };
            objects.entry(object).or_default().push(Property {
                prop_id: property,
                type_id: data_type,
                value,
                locs,
                toc,
            });
        }

        // Global names: objects carrying a property/type name string.
        let mut names = HashMap::new();
        for (id, props) in &objects {
            for p in props {
                if (p.prop_id == ID_GLOBAL_PROP_NAME || p.prop_id == ID_GLOBAL_TYPE_NAME)
                    && (p.type_id == ID_7BIT_ASCII || p.type_id == ID_8BIT_ASCII)
                {
                    if let Value::Bytes(b) = &p.value {
                        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                        names.insert(*id, String::from_utf8_lossy(&b[..end]).into_owned());
                    }
                }
            }
        }

        Ok(Bento { big_endian, objects, names, file_len, toc_off, toc_len, toc_v2: major != 1 })
    }

    fn parse_v2(toc: &[u8], be: bool, block: u64) -> Result<Vec<RawItem>, Error> {
        let mut out = Vec::new();
        let (mut obj, mut prop, mut typ) = (0u32, 0u32, 0u32);
        let mut pos = 0usize;
        while pos < toc.len() {
            let code = toc[pos];
            if code == 0xff {
                pos += 1;
                continue;
            }
            if code == 24 {
                // end of this TOC buffer: continue at the next block boundary
                pos = ((pos as u64 / block + 1) * block) as usize;
                continue;
            }
            if code == 0 {
                // padding at the end of a block (seen in some writers)
                pos = ((pos as u64 / block + 1) * block) as usize;
                continue;
            }
            let n = arg_len(code)
                .ok_or_else(|| Error::Corrupt(format!("bad TOC byte code {code} at {pos}")))?;
            let a = pos + 1;
            if a + n > toc.len() {
                return Err(Error::Corrupt("table of contents ends mid-entry".into()));
            }
            let arg = &toc[a..a + n];
            let mut push = |piece: Piece, continued: bool| {
                out.push(RawItem { object: obj, property: prop, data_type: typ, piece, continued, code, arg: a as u64 })
            };
            match code {
                1 => {
                    obj = rd_u32(arg, be);
                    prop = rd_u32(&arg[4..], be);
                    typ = rd_u32(&arg[8..], be);
                }
                2 => {
                    prop = rd_u32(arg, be);
                    typ = rd_u32(&arg[4..], be);
                }
                3 => typ = rd_u32(arg, be),
                4 => {} // explicit generation
                5 | 6 => push(
                    Piece::Offset { offset: rd_u32(arg, be) as u64, len: rd_u32(&arg[4..], be) as u64 },
                    code == 6,
                ),
                7 | 8 => push(
                    Piece::Offset { offset: rd_u64(arg, be), len: rd_u32(&arg[8..], be) as u64 },
                    code == 8,
                ),
                25 | 26 => push(
                    Piece::Offset { offset: rd_u64(arg, be), len: rd_u64(&arg[8..], be) },
                    code == 26,
                ),
                9 => push(Piece::Immediate(Vec::new(), a as u64), false),
                10..=13 => push(Piece::Immediate(arg[..(code - 9) as usize].to_vec(), a as u64), false),
                14 => push(Piece::Immediate(arg[..4].to_vec(), a as u64), true),
                15 => {} // reference list id (object reference bookkeeping)
                _ => {}   // reserved codes
            }
            pos = a + n;
        }
        Ok(out)
    }

    /// Bento 1.0d4 (OMF 1.x): fixed 24-byte TOC entries.
    fn parse_v1(toc: &[u8], be: bool) -> Result<Vec<RawItem>, Error> {
        let mut out = Vec::new();
        for (k, e) in toc.chunks_exact(24).enumerate() {
            let object = rd_u32(e, be);
            let property = rd_u32(&e[4..], be);
            let data_type = rd_u32(&e[8..], be);
            let field = &e[12..16];
            let len = rd_u32(&e[16..], be) as u64;
            let flags = rd_u16(&e[22..], be);
            let (imm, cont) = if be {
                (flags & 0x0100 != 0, flags & 0x0200 != 0)
            } else {
                (flags & 0x0001 != 0, flags & 0x0002 != 0)
            };
            let piece = if imm {
                Piece::Immediate(field[..(len.min(4)) as usize].to_vec(), (k * 24 + 12) as u64)
            } else {
                Piece::Offset { offset: rd_u32(field, be) as u64, len }
            };
            out.push(RawItem { object, property, data_type, piece, continued: cont, code: 0, arg: (k * 24 + 12) as u64 });
        }
        Ok(out)
    }

    pub fn name(&self, id: u32) -> Option<&str> {
        self.names.get(&id).map(|s| s.as_str())
    }
}

/// Copies a large value from the OMF file into a writer.
pub fn copy_value(path: &Path, value: &Value, out: &mut dyn std::io::Write) -> Result<u64, Error> {
    match value {
        Value::Bytes(b) => {
            out.write_all(b)?;
            Ok(b.len() as u64)
        }
        Value::Large(segs) => {
            let mut f = File::open(path)?;
            let mut buf = vec![0u8; 1 << 20];
            let mut total = 0;
            for (off, len) in segs {
                f.seek(SeekFrom::Start(*off))?;
                let mut left = *len;
                while left > 0 {
                    let n = left.min(buf.len() as u64) as usize;
                    f.read_exact(&mut buf[..n])?;
                    out.write_all(&buf[..n])?;
                    left -= n as u64;
                    total += n as u64;
                }
            }
            Ok(total)
        }
    }
}

/// Reads the first `n` bytes of a value (used to sniff audio headers of large values).
pub fn read_prefix(path: &Path, value: &Value, n: usize) -> Result<Vec<u8>, Error> {
    match value {
        Value::Bytes(b) => Ok(b[..n.min(b.len())].to_vec()),
        Value::Large(segs) => {
            let mut f = File::open(path)?;
            let mut out = Vec::with_capacity(n);
            for (off, len) in segs {
                if out.len() >= n {
                    break;
                }
                let take = (n - out.len()).min(*len as usize);
                let start = out.len();
                out.resize(start + take, 0);
                f.seek(SeekFrom::Start(*off))?;
                f.read_exact(&mut out[start..])?;
            }
            Ok(out)
        }
    }
}
