//! The values of the `.npy` files here, for the tests (`#[path]`-included by each crate's): numpy's
//! version-1 layout, the header's length at bytes 8..10, then little-endian 4-byte values.

fn values(b: &[u8]) -> impl Iterator<Item = [u8; 4]> + '_ {
    let start = 10 + u16::from_le_bytes([b[8], b[9]]) as usize;
    b[start..].as_chunks::<4>().0.iter().copied()
}

pub fn i32s(b: &[u8]) -> Vec<i32> {
    values(b).map(i32::from_le_bytes).collect()
}

pub fn f32s(b: &[u8]) -> Vec<f32> {
    values(b).map(f32::from_le_bytes).collect()
}
