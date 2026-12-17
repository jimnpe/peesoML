use core::mem::size_of;
use hdc_math::HyperVector10k;

pub const HOT_SLOTS: usize = 64;
pub const HOT_VECTOR_BYTES: usize = HOT_SLOTS * HyperVector10k::BYTES; // 81,920 B = 80 KiB

const _: () = assert!(size_of::<[HyperVector10k; HOT_SLOTS]>() == 81_920);

/// L2/L3-cache-friendly Hot ring buffer holding 64 active concepts (80 KiB of hypervectors),
/// pinned in RAM with `libc::mlock` when OS limits allow.
#[repr(C, align(64))]
pub struct HotRingBuffer {
    pub vectors: [HyperVector10k; HOT_SLOTS],
    pub concept_ids: [u64; HOT_SLOTS],
    pub potentials: [f32; HOT_SLOTS],
    pub spike_ticks: [u64; HOT_SLOTS],
    pub occupied: [bool; HOT_SLOTS],
    pub cursor: usize,
    pub pinned: bool,
}

impl HotRingBuffer {
    pub fn new() -> Self {
        let mut buf = Self {
            vectors: [HyperVector10k::zero(); HOT_SLOTS],
            concept_ids: [0; HOT_SLOTS],
            potentials: [0.0; HOT_SLOTS],
            spike_ticks: [0; HOT_SLOTS],
            occupied: [false; HOT_SLOTS],
            cursor: 0,
            pinned: false,
        };
        buf.pin_memory();
        buf
    }

    /// Attempts to lock the 80 KiB vector ring in physical memory via `libc::mlock`.
    pub fn pin_memory(&mut self) -> bool {
        // SAFETY: `self.vectors` is a valid, aligned 81,920-byte region owned by `self`.
        let rc = unsafe {
            libc::mlock(
                self.vectors.as_ptr().cast::<libc::c_void>(),
                HOT_VECTOR_BYTES,
            )
        };
        self.pinned = rc == 0;
        self.pinned
    }

    pub fn promote(
        &mut self,
        concept_id: u64,
        vector: HyperVector10k,
        potential: f32,
        spike_tick: u64,
    ) -> Option<u64> {
        if let Some(slot) = self.find_slot(concept_id) {
            self.vectors[slot] = vector;
            self.potentials[slot] = potential;
            self.spike_ticks[slot] = spike_tick;
            return None;
        }
        let slot = self
            .occupied
            .iter()
            .position(|&used| !used)
            .unwrap_or_else(|| {
                let s = self.cursor;
                self.cursor = (self.cursor + 1) % HOT_SLOTS;
                s
            });
        let evicted = if self.occupied[slot] {
            Some(self.concept_ids[slot])
        } else {
            None
        };
        self.vectors[slot] = vector;
        self.concept_ids[slot] = concept_id;
        self.potentials[slot] = potential;
        self.spike_ticks[slot] = spike_tick;
        self.occupied[slot] = true;
        evicted
    }

    pub fn decay(&mut self, factor: f32) {
        for i in 0..HOT_SLOTS {
            if self.occupied[i] {
                self.potentials[i] *= factor;
            }
        }
    }

    pub fn find_slot(&self, concept_id: u64) -> Option<usize> {
        (0..HOT_SLOTS).find(|&i| self.occupied[i] && self.concept_ids[i] == concept_id)
    }

    pub fn contains_concept(&self, concept_id: u64) -> bool {
        self.find_slot(concept_id).is_some()
    }

    pub fn active_count(&self) -> usize {
        self.occupied.iter().filter(|&&used| used).count()
    }

    pub fn evict_concept(&mut self, concept_id: u64) -> bool {
        if let Some(slot) = self.find_slot(concept_id) {
            self.occupied[slot] = false;
            self.potentials[slot] = 0.0;
            self.spike_ticks[slot] = 0;
            self.concept_ids[slot] = 0;
            return true;
        }
        false
    }

    pub fn top_concept(&self) -> Option<(u64, f32)> {
        self.iter_active()
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2)))
            .map(|(id, pot, _)| (id, pot))
    }

    pub fn iter_active(&self) -> impl Iterator<Item = (u64, f32, u64)> + '_ {
        (0..HOT_SLOTS)
            .filter(|&i| self.occupied[i])
            .map(|i| (self.concept_ids[i], self.potentials[i], self.spike_ticks[i]))
    }

    pub fn iter_active_with_vectors(
        &self,
    ) -> impl Iterator<Item = (u64, &HyperVector10k, f32, u64)> + '_ {
        (0..HOT_SLOTS)
            .filter(|&i| self.occupied[i])
            .map(|i| (self.concept_ids[i], &self.vectors[i], self.potentials[i], self.spike_ticks[i]))
    }
}

impl Default for HotRingBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for HotRingBuffer {
    fn drop(&mut self) {
        if self.pinned {
            unsafe {
                libc::munlock(
                    self.vectors.as_ptr().cast::<libc::c_void>(),
                    HOT_VECTOR_BYTES,
                );
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct WarmNode {
    pub concept_id: u64,
    pub cold_idx: usize,
    pub potential: f32,
    pub last_spike_tick: u64,
}

#[derive(Clone, Debug)]
pub struct PlasticSynapse {
    pub pre_concept: u64,
    pub post_concept: u64,
    pub weight: f32,
    pub plastic: bool,
}

#[derive(Clone, Debug)]
pub struct PlasticBridge {
    pub bridge_id: u64,
    pub query_vector: HyperVector10k,
    pub target_concept: u64,
    pub weight: f32,
}

#[derive(Default, Debug)]
pub struct WarmOverlay {
    pub nodes: Vec<WarmNode>,
    pub synapses: Vec<PlasticSynapse>,
    pub bridges: Vec<PlasticBridge>,
}
