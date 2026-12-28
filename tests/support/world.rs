//! A small, complete, made-up answer to every query of the wide Wikidata import: the country
//! Zorbia in Wugland, its capital, Daxton, and Wug Works, based at Wug Field. Used by `golden_world` and, for the check of the built image
//! (`scripts/check-world-build.sh`), by the example `world_cache` of the `wikidata` crate.

use std::io;

use wikidata::fetch::Endpoint;

/// (question, answer) that nothing but `world.almanac` knows.
#[allow(dead_code)]
pub const ASK: (&str, &str) = ("What is the capital of Zorbia?", "The capital of Zorbia is Daxton.");

const VALUES: [(&str, &str, &str); 8] = [
    ("Q1", "P31", "Q6256"), ("Q2", "P31", "Q515"), ("Q7", "P31", "Q4830453"),
    ("Q1", "P36", "Q2"), ("Q1", "P17", "Q1"), ("Q2", "P17", "Q1"), ("Q1", "P30", "Q701"), ("Q7", "P159", "Q710"),
];

pub struct Tiny;

fn ent(q: &str) -> String {
    format!("<http://www.wikidata.org/entity/{q}>")
}

fn st(s: &str) -> String {
    format!("<http://www.wikidata.org/entity/statement/{s}>")
}

fn en(name: &str) -> String {
    format!("\"{name}\"@en")
}

impl Endpoint for Tiny {
    fn query(&mut self, q: &str) -> io::Result<String> {
        let best_known = q.contains("?links {") && q.contains(" 60 ");
        let rows: Vec<Vec<String>> = if q.contains("VALUES ?item {") && q.contains("rdfs:label ?text") {
            [("Q6256", "country"), ("Q515", "city"), ("Q4830453", "business"), ("Q701", "Wugland"), ("Q710", "Wug Field")].map(|(i, n)| vec![ent(i), en(n), "\"en\"".into()]).to_vec()
        } else if !best_known {
            Vec::new()
        } else if q.contains("rdfs:label ?text") {
            [("Q1", "Zorbia"), ("Q2", "Daxton"), ("Q7", "Wug Works")].map(|(i, n)| vec![ent(i), "60".into(), en(n), "\"en\"".into()]).to_vec()
        } else if q.contains("?st ?value WHERE") {
            VALUES.iter().filter(|v| q.contains(&format!("(\"{}\"", v.1))).map(|v| vec![ent(v.0), format!("\"{}\"", v.1), st(&format!("{}-{}", v.0, v.1)), ent(v.2)]).collect()
        } else {
            Vec::new()
        };
        Ok(std::iter::once("?header".to_string()).chain(rows.iter().map(|r| r.join("\t"))).map(|l| l + "\n").collect())
    }
}
