//! Tests of the grammar (kept apart to keep grammar.rs short).

use super::*;
use crate::surface::ArticleCounts;

#[test]
fn articles_plurals_and_names() {
    let mut a = Articles::new();
    a.insert("water".into(), ArticleCounts { a: 0, an: 0, bare: 9, caps: 0, lower: 9 });
    a.insert("cherry".into(), ArticleCounts { a: 4, an: 0, bare: 2, caps: 0, lower: 6 });
    let mut g = Grammar::from_articles(a);
    // Wikipedia usage decides mass nouns; the bare ConceptNet count alone does not.
    g.usage.insert("water".into(), (500, 2));
    g.usage.insert("tumor".into(), (100, 20));
    g.nouns.extend(["dale", "cherry", "mouse", "news", "firewall"].map(String::from));
    g.adjectives.insert("african".into());
    g.singular_of.insert("mice".into(), "mouse".into());
    g.plural_of.insert("mouse".into(), "mice".into());
    g.proper.insert("paris".into());
    g.cased.insert("paris".into(), "Paris".into());
    g.cased.insert("jerusalem cherry".into(), "Jerusalem cherry".into());
    assert_eq!(g.with_article("firewall"), "a firewall");
    assert_eq!(g.with_article("hour"), "an hour");
    assert_eq!(g.with_article("usb"), "a usb");
    assert_eq!(g.with_article("unicorn"), "a unicorn");
    assert_eq!(g.with_article("water"), "water");
    assert_eq!(g.with_article("tumor"), "a tumor");
    assert_eq!(g.with_article("happiness"), "happiness");
    assert_eq!(g.with_article("jerusalem cherry"), "a Jerusalem cherry");
    assert_eq!(g.with_article("paris"), "Paris");
    assert_eq!(g.with_article("african"), "african");
    assert!(g.is_plural("dales") && g.is_plural("mice") && !g.is_plural("news") && !g.is_plural("glass"));
    assert_eq!((g.plural("mouse"), g.plural("cherry"), g.plural("box"), g.plural("day")), ("mice".into(), "cherries".into(), "boxes".into(), "days".into()));
}
