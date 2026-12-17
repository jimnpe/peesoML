use core::mem::{align_of, size_of};
use core::slice;
use std::fs::File;
use std::io::{self, Error, ErrorKind, Write};
use std::path::Path;

use hdc_math::HyperVector10k;

pub const HDC_MAGIC: [u8; 8] = *b"PEESOHDC";
/// Current format. v2 stores an edge's relation in the upper 7 bits of
/// `SynapseEdge::plasticity_flags`; v1 files (relation bits always 0) read as untyped.
pub const HDC_VERSION: u32 = 2;
/// Oldest format still readable.
pub const HDC_MIN_VERSION: u32 = 1;
/// Bit 0 of `SynapseEdge::plasticity_flags`: the edge is plastic (personal overlay).
pub const EDGE_FLAG_PLASTIC: u8 = 1;
pub const PAGE_SIZE: usize = 4096;

pub const SUPERBLOCK_FLAG_READ_ONLY_BASE: u32 = 1;
pub const SUPERBLOCK_FLAG_PERSONAL_OVERLAY: u32 = 2;
pub const RESTING_SALIENCE_Q16: u16 = 6_554; // ~0.10 resting floor (0.10 * 65535)

#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeFlags {
    ReadOnlyBase = 1,
    PlasticPersonal = 2,
}

pub use NodeFlags::ReadOnlyBase;

/// 4 KB-aligned `.hdc` binary image header.
#[repr(C, align(4096))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HdcSuperblock {
    pub magic: [u8; 8],
    pub version: u32,
    pub flags: u32,
    pub node_count: u64,
    pub edge_count: u64,
    pub vectors_offset: u64,
    pub meta_offset: u64,
    pub edges_offset: u64,
    pub total_bytes: u64,
    pub checksum: u64,
    pub reserved: [u8; 4024],
}

/// 32-byte-aligned node metadata record stored contiguously after vectors.
#[repr(C, align(32))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeMeta {
    pub concept_id: u64,
    pub edge_start: u32,
    pub edge_len: u16,
    pub flags: u16,
    pub base_potential: f32,
    pub base_salience_q16: u16,
    pub plasticity_flags: u8,
    pub tag: u8,
    pub last_spike_tick: u64,
}

/// 8-byte-aligned directed synaptic edge between Cold nodes.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SynapseEdge {
    pub target_idx: u32,
    pub weight_q15: i16,
    pub delay_ticks: u8,
    pub plasticity_flags: u8,
}

const _: () = assert!(size_of::<HdcSuperblock>() == 4096);
const _: () = assert!(align_of::<HdcSuperblock>() == 4096);
const _: () = assert!(size_of::<HyperVector10k>() == 1280);
const _: () = assert!(align_of::<HyperVector10k>() == 64);
const _: () = assert!(size_of::<NodeMeta>() == 32);
const _: () = assert!(align_of::<NodeMeta>() == 32);
const _: () = assert!(size_of::<SynapseEdge>() == 8);
const _: () = assert!(align_of::<SynapseEdge>() == 8);

#[inline]
const fn align_up(value: usize, align: usize) -> usize {
    (value + (align - 1)) & !(align - 1)
}

#[inline]
fn as_bytes<T>(slice: &[T]) -> &[u8] {
    let byte_len = slice.len() * size_of::<T>();
    // SAFETY: `T` is a plain `#[repr(C)]` POD type with no uninitialized padding bytes.
    unsafe { slice::from_raw_parts(slice.as_ptr().cast::<u8>(), byte_len) }
}

fn fnv1a_step(mut hash: u64, data: &[u8]) -> u64 {
    for &b in data {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01B3);
    }
    hash
}

fn write_zero_pad(file: &mut File, mut remaining: usize) -> io::Result<()> {
    const ZEROS: [u8; 4096] = [0u8; 4096];
    while remaining > 0 {
        let chunk = remaining.min(ZEROS.len());
        file.write_all(&ZEROS[..chunk])?;
        remaining -= chunk;
    }
    Ok(())
}

/// Streams a 4 KB-aligned `.hdc` binary image to `path` with explicit superblock flags.
pub fn write_hdc_file_with_flags(
    path: &Path,
    superblock_flags: u32,
    vectors: &[HyperVector10k],
    metas: &[NodeMeta],
    edges: &[SynapseEdge],
) -> io::Result<()> {
    if vectors.len() != metas.len() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "vectors and metas length mismatch",
        ));
    }
    let has_plastic_personal = (superblock_flags & SUPERBLOCK_FLAG_PERSONAL_OVERLAY) != 0;
    if !has_plastic_personal {
        for meta in metas {
            let end = (meta.edge_start as usize).saturating_add(meta.edge_len as usize);
            if end > edges.len() {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "node meta edge slice exceeds edges length",
                ));
            }
        }
    }

    let vectors_offset = PAGE_SIZE;
    let vectors_bytes = vectors.len() * size_of::<HyperVector10k>();
    let meta_offset = align_up(vectors_offset + vectors_bytes, 64);
    let metas_bytes = metas.len() * size_of::<NodeMeta>();
    let edges_offset = align_up(meta_offset + metas_bytes, 64);
    let edges_bytes = edges.len() * size_of::<SynapseEdge>();
    let total_bytes = align_up(edges_offset + edges_bytes, PAGE_SIZE);

    let mut checksum = 0xCBF2_9CE4_8422_2325u64;
    checksum = fnv1a_step(checksum, as_bytes(vectors));
    checksum = fnv1a_step(checksum, as_bytes(metas));
    checksum = fnv1a_step(checksum, as_bytes(edges));

    let superblock = HdcSuperblock {
        magic: HDC_MAGIC,
        version: HDC_VERSION,
        flags: superblock_flags,
        node_count: vectors.len() as u64,
        edge_count: edges.len() as u64,
        vectors_offset: vectors_offset as u64,
        meta_offset: meta_offset as u64,
        edges_offset: edges_offset as u64,
        total_bytes: total_bytes as u64,
        checksum,
        reserved: [0u8; 4024],
    };

    let mut file = File::create(path)?;
    file.write_all(as_bytes(slice::from_ref(&superblock)))?;
    file.write_all(as_bytes(vectors))?;
    write_zero_pad(&mut file, meta_offset - (vectors_offset + vectors_bytes))?;
    file.write_all(as_bytes(metas))?;
    write_zero_pad(&mut file, edges_offset - (meta_offset + metas_bytes))?;
    file.write_all(as_bytes(edges))?;
    write_zero_pad(&mut file, total_bytes - (edges_offset + edges_bytes))?;
    file.sync_all()
}

/// Streams a 4 KB-aligned `.hdc` binary image to `path` with zero intermediate heap buffers.
pub fn write_hdc_file(
    path: &Path,
    vectors: &[HyperVector10k],
    metas: &[NodeMeta],
    edges: &[SynapseEdge],
) -> io::Result<()> {
    let flags = if !metas.is_empty() && metas.iter().all(|m| m.flags == ReadOnlyBase as u16) {
        SUPERBLOCK_FLAG_READ_ONLY_BASE
    } else {
        0
    };
    write_hdc_file_with_flags(path, flags, vectors, metas, edges)
}
