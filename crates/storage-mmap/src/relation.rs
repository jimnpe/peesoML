//! Edge relation ids (format v2), packed into `SynapseEdge::plasticity_flags`.

use crate::types::{EDGE_FLAG_PLASTIC, SynapseEdge};

/// Semantic relation of an edge (format v2). `Untyped` is every v1 edge and any edge whose
/// compiler did not record a relation.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Relation {
    Untyped = 0,
    IsA = 1,
    RelatedTo = 2,
    AtLocation = 3,
    PartOf = 4,
    Causes = 5,
    HasPrerequisite = 6,
    UsedFor = 7,
    HasProperty = 8,
    CapableOf = 9,
    MotivatedByGoal = 10,
    Synonym = 11,
    Antonym = 12,
    DistinctFrom = 13,
}

impl Relation {
    /// Every relation, indexed by its id.
    pub const ALL: [Relation; 14] = [
        Self::Untyped, Self::IsA, Self::RelatedTo, Self::AtLocation, Self::PartOf, Self::Causes,
        Self::HasPrerequisite, Self::UsedFor, Self::HasProperty, Self::CapableOf,
        Self::MotivatedByGoal, Self::Synonym, Self::Antonym, Self::DistinctFrom,
    ];

    pub fn id(self) -> u8 {
        self as u8
    }

    /// Unknown ids read as `Untyped`.
    pub fn from_id(id: u8) -> Self {
        Self::ALL.get(id as usize).copied().unwrap_or(Self::Untyped)
    }

    /// ConceptNet name without the `/r/` prefix (`"Untyped"` for untyped edges).
    pub fn name(self) -> &'static str {
        match self {
            Self::Untyped => "Untyped",
            Self::IsA => "IsA",
            Self::RelatedTo => "RelatedTo",
            Self::AtLocation => "AtLocation",
            Self::PartOf => "PartOf",
            Self::Causes => "Causes",
            Self::HasPrerequisite => "HasPrerequisite",
            Self::UsedFor => "UsedFor",
            Self::HasProperty => "HasProperty",
            Self::CapableOf => "CapableOf",
            Self::MotivatedByGoal => "MotivatedByGoal",
            Self::Synonym => "Synonym",
            Self::Antonym => "Antonym",
            Self::DistinctFrom => "DistinctFrom",
        }
    }

    /// Parses a name with or without `/r/`.
    pub fn from_name(name: &str) -> Option<Self> {
        let n = name.strip_prefix("/r/").unwrap_or(name);
        Self::ALL.iter().copied().find(|r| r.name().eq_ignore_ascii_case(n))
    }
}

impl SynapseEdge {
    pub fn is_plastic(&self) -> bool {
        self.plasticity_flags & EDGE_FLAG_PLASTIC != 0
    }

    pub fn relation(&self) -> Relation {
        Relation::from_id(self.plasticity_flags >> 1)
    }

    /// Returns a copy with `relation` recorded (plastic bit kept).
    pub fn with_relation(mut self, relation: Relation) -> Self {
        self.plasticity_flags = (self.plasticity_flags & EDGE_FLAG_PLASTIC) | (relation.id() << 1);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relation_bits_coexist_with_plastic_bit() {
        let e = SynapseEdge { target_idx: 3, weight_q15: 100, delay_ticks: 1, plasticity_flags: 1 };
        assert_eq!(e.relation(), Relation::Untyped, "v1 edges read as untyped");
        let typed = e.with_relation(Relation::DistinctFrom);
        assert!(typed.is_plastic());
        assert_eq!(typed.relation(), Relation::DistinctFrom);
        let plain = SynapseEdge { plasticity_flags: 0, ..e }.with_relation(Relation::Causes);
        assert!(!plain.is_plastic());
        for (i, r) in Relation::ALL.iter().enumerate() {
            assert_eq!(r.id() as usize, i);
            assert_eq!(Relation::from_name(&format!("/r/{}", r.name())), Some(*r));
        }
    }
}
