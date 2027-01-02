//! What a source's facts are good for. The engine goes by the role and never by a source's name:
//! each source declares its roles in `data/sources.tsv`, or a pack in its own header.

use std::io;
use std::path::Path;

use storage_mmap::Relation;

use crate::graph::Graph;

/// Weakest first, so that a fact two sources give takes the stronger role.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// How concepts hang together. It shapes what is said and is never what a thing is.
    #[default]
    MetaPhrase,
    /// Dates, places, counts, who and where.
    Detail,
    /// What one particular thing is, in a line.
    Description,
    /// What a word or thing is.
    Definition,
    /// The same, and one sense of a word: judged as that sense, not as a claim of its own.
    WordDefinition,
    /// What a person said about their own life: for that person only, and first.
    Told,
}

/// Personal memory is no dataset, so its role is given here. Its records are read before any
/// fact (see `turn`).
pub const PERSONAL: Role = Role::Told;

impl Role {
    fn named(word: &str) -> Option<Self> {
        match word {
            "meta phrase" => Some(Self::MetaPhrase),
            "detail" => Some(Self::Detail),
            "description" => Some(Self::Description),
            "definition" => Some(Self::Definition),
            "word definition" => Some(Self::WordDefinition),
            "told" => Some(Self::Told),
            _ => None,
        }
    }
}

/// One source's roles: "meta phrase; definition=WordNet,Wiktionary". A kind is a dataset named
/// in a fact's credit, or a relation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    all: Role,
    kinds: Vec<(String, Role)>,
}

impl Roles {
    pub fn only(all: Role) -> Self {
        Self { all, kinds: Vec::new() }
    }

    pub fn parse(declared: &str) -> Option<Self> {
        let mut parts = declared.split(';').map(str::trim);
        let mut roles = Self::only(Role::named(parts.next()?)?);
        for part in parts {
            let (role, kinds) = part.split_once('=')?;
            let role = Role::named(role.trim())?;
            roles.kinds.extend(kinds.split(',').map(|k| (k.trim().to_string(), role)));
        }
        Some(roles)
    }

    /// The role of one fact: that of the strongest kind it is of, else the source's.
    pub fn of(&self, credit: &str, relation: Relation) -> Role {
        // "ConceptNet 5.7 (Verbosity, WordNet; CC BY 4.0)".
        let datasets = credit.split_once('(').map_or("", |(_, rest)| rest.split([';', ')']).next().unwrap_or(""));
        let is = |kind: &str| datasets.split(',').any(|d| d.trim() == kind) || relation.name() == kind;
        self.kinds.iter().filter(|(k, _)| is(k)).map(|(_, r)| *r).max().unwrap_or(self.all)
    }
}

/// The images that have roles: their own, else `otherwise`. One with neither isn't used.
pub(crate) fn declared<P: AsRef<Path>>(images: impl Iterator<Item = P>, otherwise: Option<Role>) -> io::Result<Vec<Graph>> {
    let mut out = Vec::new();
    for image in images {
        let mut graph = Graph::open(image.as_ref())?;
        graph.roles = graph.roles.or_else(|| otherwise.map(Roles::only));
        if graph.roles.is_some() {
            out.push(graph);
        } else {
            eprintln!("{}: its source declares no roles (data/sources.tsv, or a pack's \"# roles:\" line), so it isn't used", image.as_ref().display());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_belongs_to_a_kind_of_fact() {
        let r = Roles::parse("meta phrase; word definition=Wug book; description=IsA").unwrap();
        assert_eq!(r.of("Zorb 1 (Crowd; CC0)", Relation::UsedFor), Role::MetaPhrase);
        assert_eq!(r.of("Zorb 1 (Crowd, Wug book; CC0)", Relation::UsedFor), Role::WordDefinition);
        assert_eq!(r.of("Zorb 1 (Crowd; CC0)", Relation::IsA), Role::Description);
        assert_eq!(Roles::parse("gossip"), None);
        assert!(PERSONAL > Role::WordDefinition);
    }
}
