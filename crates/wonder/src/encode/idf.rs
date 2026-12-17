//! Inverse document frequency of concepts over paragraphs, used to down-weight very common
//! concepts in paragraph bundles. Counts only: one `u32` per concept seen, so memory is
//! bounded by the size of the concept images, not by how much is read.

use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct ConceptIdf {
    paragraphs: u32,
    df: HashMap<u64, u32>,
}

impl ConceptIdf {
    /// Counts one paragraph's distinct concepts.
    pub fn add_paragraph(&mut self, concepts: &[(u64, u16)]) {
        if concepts.is_empty() {
            return;
        }
        self.paragraphs += 1;
        for (id, _) in concepts {
            *self.df.entry(*id).or_insert(0) += 1;
        }
    }

    pub fn paragraphs(&self) -> u32 {
        self.paragraphs
    }

    /// `ln((N + 1) / (df + 1))`: 0 for a concept in every paragraph, highest for unseen ones.
    pub fn weight(&self, concept_id: u64) -> f32 {
        let df = self.df.get(&concept_id).copied().unwrap_or(0);
        ((self.paragraphs as f32 + 1.0) / (df as f32 + 1.0)).ln()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_concepts_weigh_less() {
        let mut idf = ConceptIdf::default();
        idf.add_paragraph(&[(1, 1), (2, 1)]);
        idf.add_paragraph(&[(1, 2), (3, 1)]);
        idf.add_paragraph(&[(1, 1)]);
        idf.add_paragraph(&[]);
        assert_eq!(idf.paragraphs(), 3);
        assert_eq!(idf.weight(1), 0.0);
        assert!(idf.weight(2) > idf.weight(1));
        assert!(idf.weight(99) > idf.weight(2));
    }
}
