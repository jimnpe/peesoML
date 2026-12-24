mod bytes;
mod lines;
mod relation;
mod types;

use core::mem::size_of;
use core::slice;
use std::fs::File;
use std::io::{self, Error, ErrorKind};
use std::os::unix::io::AsRawFd;
use std::path::Path;

pub use bytes::MappedBytes;
pub use lines::SortedLines;
pub use hdc_math::HyperVector10k;
pub use relation::Relation;
pub use types::*;

/// Zero-copy memory-mapped reader for `.hdc` Cold binary images.
pub struct HdcMmap {
    ptr: *mut libc::c_void,
    len: usize,
}

// SAFETY: Mapping is read-only (`PROT_READ`, `MAP_PRIVATE`) over immutable POD records.
unsafe impl Send for HdcMmap {}
unsafe impl Sync for HdcMmap {}

impl HdcMmap {
    /// Maps an `.hdc` file read-only into virtual memory and hints sequential prefetching.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = usize::try_from(file.metadata()?.len())
            .map_err(|_| Error::new(ErrorKind::InvalidData, "file too large"))?;
        if len < PAGE_SIZE || !len.is_multiple_of(PAGE_SIZE) {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "hdc file size must be a positive multiple of 4096 bytes",
            ));
        }

        // SAFETY: `fd` is an open file descriptor and `len > 0` matches its size.
        let ptr = unsafe {
            libc::mmap(
                core::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_PRIVATE,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(Error::last_os_error());
        }

        // SAFETY: `ptr..ptr+len` is a valid mapping we just created.
        unsafe {
            libc::madvise(ptr, len, libc::MADV_WILLNEED);
        }

        let mapped = Self { ptr, len };
        mapped.validate()?;
        Ok(mapped)
    }

    fn validate(&self) -> io::Result<()> {
        if !(self.ptr as usize).is_multiple_of(PAGE_SIZE) {
            return Err(Error::new(ErrorKind::InvalidData, "unaligned mmap base"));
        }
        let sb = self.superblock();
        if sb.magic != HDC_MAGIC || !(HDC_MIN_VERSION..=HDC_VERSION).contains(&sb.version) {
            return Err(Error::new(ErrorKind::InvalidData, "invalid hdc header"));
        }
        if sb.total_bytes as usize != self.len {
            return Err(Error::new(ErrorKind::InvalidData, "total_bytes mismatch"));
        }
        let nodes = sb.node_count as usize;
        let edges = sb.edge_count as usize;
        let v_off = sb.vectors_offset as usize;
        let m_off = sb.meta_offset as usize;
        let e_off = sb.edges_offset as usize;

        if !v_off.is_multiple_of(64) || !m_off.is_multiple_of(32) || !e_off.is_multiple_of(8) {
            return Err(Error::new(ErrorKind::InvalidData, "unaligned sections"));
        }
        let v_end = v_off.checked_add(nodes * size_of::<HyperVector10k>());
        let m_end = m_off.checked_add(nodes * size_of::<NodeMeta>());
        let e_end = e_off.checked_add(edges * size_of::<SynapseEdge>());
        match (v_end, m_end, e_end) {
            (Some(ve), Some(me), Some(ee))
                if v_off >= size_of::<HdcSuperblock>()
                    && ve <= m_off
                    && me <= e_off
                    && ee <= self.len => {}
            _ => return Err(Error::new(ErrorKind::InvalidData, "corrupt section bounds")),
        }
        Ok(())
    }

    #[inline]
    pub fn superblock(&self) -> &HdcSuperblock {
        // SAFETY: `self.ptr` is 4 KB-aligned and `self.len >= 4096`.
        unsafe { &*self.ptr.cast::<HdcSuperblock>() }
    }

    #[inline]
    pub fn vectors(&self) -> &[HyperVector10k] {
        let sb = self.superblock();
        let count = sb.node_count as usize;
        let ptr = unsafe { self.ptr.cast::<u8>().add(sb.vectors_offset as usize) };
        unsafe { slice::from_raw_parts(ptr.cast::<HyperVector10k>(), count) }
    }

    #[inline]
    pub fn metas(&self) -> &[NodeMeta] {
        let sb = self.superblock();
        let count = sb.node_count as usize;
        let ptr = unsafe { self.ptr.cast::<u8>().add(sb.meta_offset as usize) };
        unsafe { slice::from_raw_parts(ptr.cast::<NodeMeta>(), count) }
    }

    #[inline]
    pub fn edges(&self) -> &[SynapseEdge] {
        let sb = self.superblock();
        let count = sb.edge_count as usize;
        let ptr = unsafe { self.ptr.cast::<u8>().add(sb.edges_offset as usize) };
        unsafe { slice::from_raw_parts(ptr.cast::<SynapseEdge>(), count) }
    }

    #[inline]
    pub fn edges_for_node(&self, node_idx: usize) -> &[SynapseEdge] {
        let Some(meta) = self.metas().get(node_idx) else {
            return &[];
        };
        let start = meta.edge_start as usize;
        let end = start.saturating_add(meta.edge_len as usize);
        self.edges().get(start..end).unwrap_or(&[])
    }
}

impl Drop for HdcMmap {
    fn drop(&mut self) {
        // SAFETY: `self.ptr` and `self.len` were returned by a successful `libc::mmap`.
        unsafe {
            libc::munmap(self.ptr, self.len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zero_copy_write_and_mmap_roundtrip() {
        let path = std::env::temp_dir().join("peesoml_storage_mmap_roundtrip.hdc");
        let vectors = [
            HyperVector10k::from_label("alpha"),
            HyperVector10k::from_label("beta"),
        ];
        let metas = [
            NodeMeta {
                concept_id: 10,
                edge_start: 0,
                edge_len: 1,
                flags: ReadOnlyBase as u16,
                base_potential: 0.25,
                base_salience_q16: RESTING_SALIENCE_Q16,
                plasticity_flags: 0,
                tag: 0xAA,
                last_spike_tick: 0,
            },
            NodeMeta {
                concept_id: 20,
                edge_start: 1,
                edge_len: 0,
                flags: 0,
                base_potential: 0.1,
                base_salience_q16: RESTING_SALIENCE_Q16,
                plasticity_flags: 0,
                tag: 0xBB,
                last_spike_tick: 0,
            },
        ];
        let edges = [SynapseEdge {
            target_idx: 1,
            weight_q15: 16_384,
            delay_ticks: 1,
            plasticity_flags: 0,
        }];

        write_hdc_file(&path, &vectors, &metas, &edges).expect("write .hdc failed");
        let mapped = HdcMmap::open(&path).expect("mmap .hdc failed");
        assert_eq!(mapped.superblock().node_count, 2);
        assert_eq!(mapped.superblock().edge_count, 1);
        assert_eq!(mapped.vectors(), &vectors);
        assert_eq!(mapped.metas(), &metas);
        assert_eq!(mapped.edges(), &edges);
        assert_eq!(mapped.edges_for_node(0), &edges);
        assert!(mapped.edges_for_node(1).is_empty());
        let _ = std::fs::remove_file(&path);
    }
}
