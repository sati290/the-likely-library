//! A zero-copy GGUF v3 parser over one byte buffer (why ours: docs/decisions/0025-own-code-vs-crates.md). Metadata values and
//! tensor data are slices into the buffer; nothing is copied.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

pub const GGML_TYPE_F32: u32 = 0;
pub const GGML_TYPE_F16: u32 = 1;
pub const GGML_TYPE_Q8_0: u32 = 8;

/// Bytes in one Q8_0 block (an f16 scale, then 32 × i8) and the values it holds.
pub const Q8_0_BYTES: usize = 34;
pub const QK: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Truncated,
    BadMagic,
    Version(u32),
    BadUtf8,
    ValueType(u32),
    Alignment,
    TensorOutOfBounds,
    Missing(&'static str),
    Wrong(&'static str),
    /// A tensor the model needs, and what is wrong with it.
    Tensor(String, &'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated => write!(f, "file truncated"),
            Error::BadMagic => write!(f, "not a GGUF file"),
            Error::Version(v) => write!(f, "GGUF version {v} (only 3 is supported)"),
            Error::BadUtf8 => write!(f, "a string isn't UTF-8"),
            Error::ValueType(t) => write!(f, "unknown metadata value type {t}"),
            Error::Alignment => write!(f, "bad general.alignment"),
            Error::TensorOutOfBounds => write!(f, "a tensor lies outside the file"),
            Error::Missing(what) => write!(f, "missing {what}"),
            Error::Wrong(what) => write!(f, "unsupported or inconsistent {what}"),
            Error::Tensor(name, what) => write!(f, "tensor {name}: {what}"),
        }
    }
}

/// A metadata value. Arrays keep their raw bytes; [`Array::strings`] and friends read them.
#[derive(Debug, Clone, Copy)]
pub enum Value<'a> {
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    F32(f32),
    Bool(bool),
    Str(&'a str),
    Array(Array<'a>),
    U64(u64),
    I64(i64),
    F64(f64),
}

#[derive(Debug, Clone, Copy)]
pub struct Array<'a> {
    pub ty: u32,
    pub len: u64,
    pub raw: &'a [u8],
}

impl Value<'_> {
    /// Any integer value as u64 (negative ones refused).
    pub fn as_u64(&self) -> Option<u64> {
        Some(match *self {
            Value::U8(v) => v as u64,
            Value::U16(v) => v as u64,
            Value::U32(v) => v as u64,
            Value::U64(v) => v,
            Value::I8(v) if v >= 0 => v as u64,
            Value::I16(v) if v >= 0 => v as u64,
            Value::I32(v) if v >= 0 => v as u64,
            Value::I64(v) if v >= 0 => v as u64,
            _ => return None,
        })
    }

    pub fn as_f32(&self) -> Option<f32> {
        match *self {
            Value::F32(v) => Some(v),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        let id = match self {
            Value::U8(_) => 0,
            Value::I8(_) => 1,
            Value::U16(_) => 2,
            Value::I16(_) => 3,
            Value::U32(_) => 4,
            Value::I32(_) => 5,
            Value::F32(_) => 6,
            Value::Bool(_) => 7,
            Value::Str(_) => 8,
            Value::Array(_) => 9,
            Value::U64(_) => 10,
            Value::I64(_) => 11,
            Value::F64(_) => 12,
        };
        VALUE_TYPES[id]
    }
}

/// Metadata value type names, by GGUF type id.
const VALUE_TYPES: [&str; 13] = [
    "u8", "i8", "u16", "i16", "u32", "i32", "f32", "bool", "str", "array", "u64", "i64", "f64",
];

/// Numbers and strings as Rust prints them (strings quoted); arrays as `[len × type]`.
impl fmt::Display for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::U8(x) => write!(f, "{x}"),
            Value::I8(x) => write!(f, "{x}"),
            Value::U16(x) => write!(f, "{x}"),
            Value::I16(x) => write!(f, "{x}"),
            Value::U32(x) => write!(f, "{x}"),
            Value::I32(x) => write!(f, "{x}"),
            Value::U64(x) => write!(f, "{x}"),
            Value::I64(x) => write!(f, "{x}"),
            Value::F32(x) => write!(f, "{x:e}"),
            Value::F64(x) => write!(f, "{x:e}"),
            Value::Bool(x) => write!(f, "{x}"),
            Value::Str(s) => write!(f, "{s:?}"),
            Value::Array(a) => {
                let ty = VALUE_TYPES.get(a.ty as usize).unwrap_or(&"?");
                write!(f, "[{} × {ty}]", a.len)
            }
        }
    }
}

impl<'a> Array<'a> {
    /// The elements, if it is an array of strings.
    pub fn strings(&self) -> Option<impl Iterator<Item = &'a str> + 'a> {
        if self.ty != 8 {
            return None;
        }
        let mut r = Reader {
            buf: self.raw,
            pos: 0,
        };
        let n = self.len;
        Some((0..n).map(move |_| r.string().expect("checked when parsed")))
    }
}

#[cfg(feature = "validation")]
pub fn type_name(ty: u32) -> &'static str {
    match ty {
        GGML_TYPE_F32 => "F32",
        GGML_TYPE_F16 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        6 => "Q5_0",
        7 => "Q5_1",
        GGML_TYPE_Q8_0 => "Q8_0",
        30 => "BF16",
        _ => "?",
    }
}

/// Bytes for `n` values of a ggml type, if we know its layout.
pub fn type_size(ty: u32, n: u64) -> Option<u64> {
    let (block, bytes) = match ty {
        GGML_TYPE_F32 => (1, 4),
        GGML_TYPE_F16 | 30 => (1, 2),
        2 => (32, 18),
        3 => (32, 20),
        6 => (32, 22),
        7 => (32, 24),
        GGML_TYPE_Q8_0 => (32, 34),
        _ => return None,
    };
    if !n.is_multiple_of(block) {
        return None;
    }
    Some(n / block * bytes)
}

#[derive(Debug, Clone, Copy)]
pub struct Tensor<'a> {
    pub name: &'a str,
    /// ggml order: `dims[0]` is the row length (contiguous), `dims[1]` the number of rows.
    pub dims: [u64; 4],
    pub n_dims: u32,
    pub ty: u32,
    /// Offset from the start of the file.
    pub offset: u64,
    /// The data, if the type's size is known.
    pub data: Option<&'a [u8]>,
}

impl Tensor<'_> {
    pub fn n_elements(&self) -> u64 {
        self.dims[..self.n_dims as usize].iter().product()
    }
}

pub struct Gguf<'a> {
    pub version: u32,
    pub metadata: Vec<(&'a str, Value<'a>)>,
    pub tensors: Vec<Tensor<'a>>,
    pub alignment: u64,
    pub data_offset: u64,
}

impl<'a> Gguf<'a> {
    pub fn parse(buf: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader { buf, pos: 0 };
        if r.bytes(4)? != b"GGUF" {
            return Err(Error::BadMagic);
        }
        let version = r.u32()?;
        if version != 3 {
            return Err(Error::Version(version));
        }
        let n_tensors = r.u64()?;
        let n_kv = r.u64()?;
        let mut metadata = Vec::new();
        for _ in 0..n_kv {
            let key = r.string()?;
            let ty = r.u32()?;
            metadata.push((key, r.value(ty)?));
        }
        let alignment = match metadata.iter().find(|(k, _)| *k == "general.alignment") {
            Some((_, v)) => v
                .as_u64()
                .filter(|a| a.is_power_of_two())
                .ok_or(Error::Alignment)?,
            None => 32,
        };
        let mut infos = Vec::new();
        for _ in 0..n_tensors {
            let name = r.string()?;
            let n_dims = r.u32()?;
            if n_dims == 0 || n_dims > 4 {
                return Err(Error::Wrong("tensor dimensions"));
            }
            let mut dims = [1u64; 4];
            for d in dims.iter_mut().take(n_dims as usize) {
                *d = r.u64()?;
            }
            let ty = r.u32()?;
            let offset = r.u64()?;
            infos.push((name, dims, n_dims, ty, offset));
        }
        let data_offset = (r.pos as u64).div_ceil(alignment) * alignment;
        let mut tensors = Vec::with_capacity(infos.len());
        for (name, dims, n_dims, ty, offset) in infos {
            let n: u64 = dims.iter().product();
            let start = data_offset
                .checked_add(offset)
                .ok_or(Error::TensorOutOfBounds)?;
            let data = match type_size(ty, n) {
                Some(size) => {
                    let end = start.checked_add(size).ok_or(Error::TensorOutOfBounds)?;
                    if end > buf.len() as u64 {
                        return Err(Error::TensorOutOfBounds);
                    }
                    Some(&buf[start as usize..end as usize])
                }
                None => None,
            };
            tensors.push(Tensor {
                name,
                dims,
                n_dims,
                ty,
                offset: start,
                data,
            });
        }
        Ok(Gguf {
            version,
            metadata,
            tensors,
            alignment,
            data_offset,
        })
    }

    pub fn get(&self, key: &str) -> Option<&Value<'a>> {
        self.metadata
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    }

    /// A string value: `Missing` if the key isn't there, `Wrong` if it holds something else.
    pub fn str(&self, key: &'static str) -> Result<&'a str, Error> {
        match self.get(key) {
            Some(Value::Str(s)) => Ok(*s),
            Some(_) => Err(Error::Wrong(key)),
            None => Err(Error::Missing(key)),
        }
    }

    /// An array of strings, as [`Gguf::str`] does a string.
    pub fn strings(&self, key: &'static str) -> Result<impl Iterator<Item = &'a str> + 'a, Error> {
        match self.get(key) {
            Some(Value::Array(a)) => a.strings().ok_or(Error::Wrong(key)),
            Some(_) => Err(Error::Wrong(key)),
            None => Err(Error::Missing(key)),
        }
    }

    pub fn tensor(&self, name: &str) -> Option<&Tensor<'a>> {
        self.tensors.iter().find(|t| t.name == name)
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.pos.checked_add(n).ok_or(Error::Truncated)?;
        let s = self.buf.get(self.pos..end).ok_or(Error::Truncated)?;
        self.pos = end;
        Ok(s)
    }

    fn arr<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        Ok(self.bytes(N)?.try_into().unwrap())
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.arr()?))
    }

    fn u64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.arr()?))
    }

    fn string(&mut self) -> Result<&'a str, Error> {
        let n = self.u64()?;
        let n = usize::try_from(n).map_err(|_| Error::Truncated)?;
        core::str::from_utf8(self.bytes(n)?).map_err(|_| Error::BadUtf8)
    }

    fn value(&mut self, ty: u32) -> Result<Value<'a>, Error> {
        Ok(match ty {
            0 => Value::U8(self.arr::<1>()?[0]),
            1 => Value::I8(self.arr::<1>()?[0] as i8),
            2 => Value::U16(u16::from_le_bytes(self.arr()?)),
            3 => Value::I16(i16::from_le_bytes(self.arr()?)),
            4 => Value::U32(self.u32()?),
            5 => Value::I32(i32::from_le_bytes(self.arr()?)),
            6 => Value::F32(f32::from_le_bytes(self.arr()?)),
            7 => Value::Bool(self.arr::<1>()?[0] != 0),
            8 => Value::Str(self.string()?),
            9 => {
                let ety = self.u32()?;
                let len = self.u64()?;
                let start = self.pos;
                for _ in 0..len {
                    if ety == 9 {
                        return Err(Error::Wrong("nested array"));
                    }
                    self.value(ety)?;
                }
                Value::Array(Array {
                    ty: ety,
                    len,
                    raw: &self.buf[start..self.pos],
                })
            }
            10 => Value::U64(self.u64()?),
            11 => Value::I64(i64::from_le_bytes(self.arr()?)),
            12 => Value::F64(f64::from_le_bytes(self.arr()?)),
            t => return Err(Error::ValueType(t)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn s(out: &mut Vec<u8>, x: &str) {
        out.extend((x.len() as u64).to_le_bytes());
        out.extend(x.as_bytes());
    }

    #[test]
    fn parses_a_small_file() {
        let mut f = vec![];
        f.extend(b"GGUF");
        f.extend(3u32.to_le_bytes());
        f.extend(1u64.to_le_bytes()); // tensors
        f.extend(3u64.to_le_bytes()); // kv
        s(&mut f, "general.architecture");
        f.extend(8u32.to_le_bytes());
        s(&mut f, "llama");
        s(&mut f, "llama.block_count");
        f.extend(4u32.to_le_bytes());
        f.extend(2u32.to_le_bytes());
        s(&mut f, "tokens");
        f.extend(9u32.to_le_bytes());
        f.extend(8u32.to_le_bytes());
        f.extend(2u64.to_le_bytes());
        s(&mut f, "a");
        s(&mut f, "bc");
        s(&mut f, "t");
        f.extend(2u32.to_le_bytes());
        f.extend(2u64.to_le_bytes());
        f.extend(3u64.to_le_bytes());
        f.extend(GGML_TYPE_F32.to_le_bytes());
        f.extend(0u64.to_le_bytes());
        while f.len() % 32 != 0 {
            f.push(0);
        }
        let data_at = f.len();
        for i in 0..6 {
            f.extend((i as f32).to_le_bytes());
        }
        let g = Gguf::parse(&f).unwrap();
        assert!(matches!(
            g.get("general.architecture"),
            Some(Value::Str("llama"))
        ));
        assert_eq!(g.get("llama.block_count").unwrap().as_u64(), Some(2));
        let Some(Value::Array(a)) = g.get("tokens") else {
            panic!()
        };
        assert_eq!(a.strings().unwrap().collect::<Vec<_>>(), ["a", "bc"]);
        let t = g.tensor("t").unwrap();
        assert_eq!(t.n_elements(), 6);
        assert_eq!(t.offset as usize, data_at);
        assert_eq!(t.data.unwrap().len(), 24);
        assert!(Gguf::parse(&f[..f.len() - 1]).is_err());
    }
}
