# `storage-mmap` Crate Contract

## Inputs
- File paths (`&Path`) and slices of `#[repr(C)]` records (`&[HyperVector10k]`, `&[NodeMeta]`, `&[SynapseEdge]`) for writing 4 KB-aligned `.hdc` binary images.
- Existing `.hdc` binary image paths for zero-copy memory mapping.

## Outputs
- Format v2 edge relations (`Relation`, packed into the upper 7 bits of `SynapseEdge::plasticity_flags`; bit 0 = plastic). v1 images still open, with every edge `Untyped`.
- Zero-copy memory-mapped views (`HdcMmap`) backed by `mmap` + `madvise` (`MADV_WILLNEED`).
- `MappedBytes`: a read-only map (`MADV_RANDOM`) of any sidecar file as `&[u8]`, for name tables and their sorted indexes.
- Typed zero-copy references and slices: `&HdcSuperblock`, `&[HyperVector10k]`, `&[NodeMeta]`, and `&[SynapseEdge]`.

## Forbidden Operations
- **NEVER deserialize** node vectors, metadata, or synapse edges from mapped `.hdc` files into heap-allocated `Vec` or `HashMap` collections.
- All reads from mapped `.hdc` storage must remain zero-copy slices directly backed by the `mmap` region.
- Must NEVER import SNN execution logic or language rule-pack parsers.
