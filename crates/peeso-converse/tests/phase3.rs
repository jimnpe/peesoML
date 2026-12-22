//! Phase 3: routing, required words and the faithfulness check.

use std::path::Path;

use candle_core::DType;
use candle_nn::{VarBuilder, VarMap};
use peeso_converse::Frame;
use peeso_converse::allowed::Allowed;
use peeso_converse::check::Checker;
use peeso_converse::frame::ReplyType;
use peeso_converse::grammar::Grammar;
use peeso_converse::nn::model::{Config, Network, device};
use peeso_converse::nn::train::Loaded;
use peeso_converse::nn::vocab::Vocab;
use peeso_converse::phrasing::{Variants, fill};
use peeso_converse::required::Rules;
use peeso_converse::route::{Route, route};
use peeso_converse::speak::{Path as Way, Speaker};
use peeso_converse::split::parse_list;

fn root(p: &str) -> String {
    format!("{}/../../{p}", env!("CARGO_MANIFEST_DIR"))
}

fn checker() -> Checker {
    let v = Variants::load(Path::new(&root("data/converse/phrasing.lang"))).unwrap();
    let extras = std::fs::read_to_string(root("data/converse/allowed.txt")).unwrap();
    Checker { rules: Rules::load(Path::new(&root("data/converse/required.txt"))).unwrap(), allowed: Allowed::build(&v, &extras).unwrap(), memory: None, grammar: None, content: None, spans: None }
}

fn frame(json: &str) -> Frame {
    serde_json::from_str(json).unwrap()
}

fn fact(rel: &str, objects: &[&str], extra: &str) -> Frame {
    let objs: Vec<String> = objects.iter().map(|o| format!(r#"{{"name":"{o}"}}"#)).collect();
    frame(&format!(r#"{{"reply":"answer","question":"what_is","subject":{{"name":"dog"}},"relation":"{rel}","objects":[{}],"confidence":"plain"{extra}}}"#, objs.join(",")))
}

#[test]
fn every_phrasing_variant_passes_the_check() {
    let v = Variants::load(Path::new(&root("data/converse/phrasing.lang"))).unwrap();
    let g = Grammar::from_articles(Default::default());
    let mut c = checker();
    let rels = ["IsA", "HasProperty", "UsedFor", "CapableOf", "PartOf", "AtLocation", "Synonym", "RelatedTo", "Causes", "HasPrerequisite", "Antonym", "DistinctFrom", "MotivatedByGoal"];
    let mut frames: Vec<Frame> = Vec::new();
    for r in rels {
        frames.push(fact(r, &["animal"], ""));
        frames.push(fact(r, &["animal", "pet"], ""));
    }
    frames.push(fact("Causes", &["barking"], r#","incoming":true"#));
    for r in ["UsedFor", "CapableOf", "AtLocation", "PartOf", "Causes"] {
        frames.push(fact(r, &["guarding"], r#","parent":"mammal""#).with_confidence("probably"));
    }
    frames.push(frame(r#"{"reply":"answer","question":"is_property","subject":{"name":"dog"},"other":{"name":"friendly"},"relation":"HasProperty","yes":true,"objects":[{"name":"friendly"}],"confidence":"plain"}"#));
    frames.push(frame(r#"{"reply":"answer","question":"is_property","subject":{"name":"dog"},"other":{"name":"cruel"},"relation":"Antonym","yes":false,"objects":[{"name":"kind"}],"confidence":"plain"}"#));
    frames.push(peeso_converse::generate::none_known("dog", "green"));
    frames.push(frame(r#"{"reply":"answer","question":"is_property","subject":{"name":"dog"},"other":{"name":"animal"},"relation":"IsA","yes":true,"objects":[{"name":"animal"}],"confidence":"plain"}"#));
    for f in [fact("HasProperty", &["friendly"], ""), frame(r#"{"reply":"answer","question":"is_property","subject":{"name":"dog"},"other":{"name":"friendly"},"relation":"HasProperty","yes":true,"objects":[{"name":"friendly"}],"confidence":"plain"}"#)] {
        frames.push(Frame { maybe: true, ..f });
    }
    let mut checked = 0;
    for f in &frames {
        let key = v.key(f).unwrap_or_else(|| panic!("no variants for {f:?}"));
        for body in v.get(&key, f.objects.len()) {
            let Some(s) = fill(body, f, &g, "and") else { continue };
            let verdict = c.check(f, &s);
            assert!(verdict.ok(), "{key}: {s:?} failed: {:?}", verdict.reasons);
            checked += 1;
        }
    }
    assert!(checked > 80, "only {checked} variants checked");
}

#[test]
fn rejects_anything_added_or_dropped() {
    let mut c = checker();
    let isa = fact("IsA", &["animal"], "");
    let fails = |c: &mut Checker, f: &Frame, s: &str, why: &str| {
        let v = c.check(f, s);
        assert!(v.reasons.iter().any(|r| r.starts_with(why)), "{s:?}: expected {why}, got {:?}", v.reasons);
    };
    assert!(c.check(&isa, "A dog is an animal.").ok());
    assert!(c.check(&isa, "A dog is a kind of animal.").ok());
    fails(&mut c, &isa, "A dog is an animal and a pet.", "new word: pet");
    fails(&mut c, &isa, "A dog is an animal with 4 legs.", "new number: 4");
    fails(&mut c, &isa, "A dog is probably an animal.", "hedge added");
    fails(&mut c, &isa, "A dog is not an animal.", "negation added");
    fails(&mut c, &isa, "It is an animal.", "missing: dog");
    fails(&mut c, &fact("HasProperty", &["friendly"], ""), "A dog is a kind of friendly.", "new word: kind");
    fails(&mut c, &fact("CapableOf", &["bark"], ""), "A dog will bark.", "missing: can");
    let probably = fact("UsedFor", &["guarding"], r#","parent":"mammal""#).with_confidence("probably");
    fails(&mut c, &probably, "As a mammal, a dog is used for guarding.", "missing: probably");
    let credited = frame(r#"{"reply":"answer","question":"what_is","subject":{"name":"dog"},"relation":"IsA","objects":[{"name":"animal","label":0}],"confidence":"plain","credit_labels":["[read: X]"]}"#);
    assert!(c.check(&credited, "A dog is an animal {credit1}.").ok());
    fails(&mut c, &credited, "A dog is an animal.", "missing: {credit1}");
    fails(&mut c, &credited, "A dog is an animal {credit1} {credit2}.", "credit marker not in the frame");
    let none = peeso_converse::generate::none_known("dog", "green");
    assert!(c.check(&none, "Not that I know of: nothing I know says a dog is green.").ok());
    // The subject is always required, so a sentence about another subject never passes.
    fails(&mut c, &none, "Not that I know of.", "missing: dog");
    let mut maybe = fact("HasProperty", &["friendly"], "");
    maybe.maybe = true;
    assert!(c.check(&maybe, "A dog can be friendly.").ok());
    fails(&mut c, &maybe, "A dog is friendly.", "missing: can");
    let yes = frame(r#"{"reply":"answer","question":"is_property","subject":{"name":"dog"},"other":{"name":"friendly"},"relation":"HasProperty","yes":true,"objects":[{"name":"friendly"}],"confidence":"plain"}"#);
    assert!(c.check(&yes, "Yes, a dog is friendly.").ok());
    fails(&mut c, &yes, "Yes, it is: a dog is friendly.", "old yes form");
    fails(&mut c, &none, "Yes, a dog is green.", "missing: not");
}

fn speaker() -> Speaker {
    let words: Vec<String> = ["<pad>", "<unk>", "<s>", "</s>", "a", "dog", "is", "an", "animal", "."].iter().map(|s| s.to_string()).collect();
    let vocab = Vocab::from_words(words);
    let vars = VarMap::new();
    let model = Network::new(Config { vocab: vocab.len(), emb: 8, enc: 8, dec: 16 }, VarBuilder::from_varmap(&vars, DType::F32, &device())).unwrap();
    let sensitive = parse_list(&std::fs::read_to_string(root("data/converse/sensitive.txt")).unwrap());
    Speaker { loaded: Loaded { model, vocab, casing: Vec::new() }, checker: checker(), names: Default::default(), sensitive, beam: 3, budget_ms: f64::INFINITY }
}

#[test]
fn bypassed_replies_never_reach_the_engine() {
    let mut sp = speaker();
    let social = [ReplyType::Greeting, ReplyType::Thanks, ReplyType::Farewell, ReplyType::Sympathy];
    let template = [ReplyType::DontKnow, ReplyType::Ack, ReplyType::Credit, ReplyType::Audit, ReplyType::Memory];
    for r in social.iter().chain(&template) {
        let f = Frame::social(*r);
        let want = if social.contains(r) { Route::HandWritten } else { Route::Template };
        assert_eq!(route(&f, &sp.sensitive), want, "{r:?}");
        let s = sp.say(&f, "the template").unwrap();
        assert_eq!((s.path, s.text.as_str(), s.rejections.len()), (Way::Bypass, "the template", 0), "{r:?}");
    }
    // Sensitive: marked by chat, or naming a listed topic.
    let mut marked = fact("IsA", &["animal"], "");
    marked.sensitive = true;
    let listed = fact("IsA", &[sp.sensitive[0].join(" ").as_str()], "");
    for f in [&marked, &listed] {
        assert_eq!(route(f, &sp.sensitive), Route::Template);
        assert_eq!(sp.say(f, "careful template").unwrap().path, Way::Bypass);
    }
    // An ordinary answer does reach it (an untrained model fails, so the template is used).
    let s = sp.say(&fact("IsA", &["animal"], ""), "A dog is an animal.").unwrap();
    assert_eq!(route(&fact("IsA", &["animal"], ""), &sp.sensitive), Route::Converse);
    assert_ne!(s.path, Way::Bypass);
}

trait WithConfidence {
    fn with_confidence(self, c: &str) -> Self;
}

impl WithConfidence for Frame {
    fn with_confidence(mut self, c: &str) -> Self {
        self.confidence = serde_json::from_value(serde_json::Value::String(c.into())).unwrap();
        self
    }
}

#[test]
fn content_words_need_the_frame_and_the_account() {
    let lists = content::Lists::load(Path::new(&root("data"))).unwrap();
    let mut c = checker();
    let organ = frame(r#"{"reply":"answer","question":"what_is","subject":{"name":"penis"},"relation":"IsA","objects":[{"name":"organ"}],"confidence":"plain"}"#);
    let off = content::Allowance::default();
    let adult = content::Allowance { adult_factual: true, ..off };
    let all = content::Allowance { profanity: true, adult_factual: true };
    c.content = Some((lists.clone(), adult));
    assert!(c.check(&organ, "A penis is an organ.").ok());
    c.content = Some((lists.clone(), off));
    let v = c.check(&organ, "A penis is an organ.");
    assert!(v.reasons.iter().any(|r| r.starts_with("content not allowed: penis")), "{:?}", v.reasons);
    // Allowed on the account but not in the frame: still rejected.
    c.content = Some((lists, all));
    let v = c.check(&fact("IsA", &["animal"], ""), "A dog is a fucking animal.");
    assert!(v.reasons.iter().any(|r| r.starts_with("content not allowed: fucking")), "{:?}", v.reasons);
}

#[test]
fn articles_follow_the_next_word() {
    use peeso_converse::speak::a_or_an;
    assert_eq!(a_or_an("A ember is a kind of fire."), "An ember is a kind of fire.");
    assert_eq!(a_or_an("It is an useful tool, an hour long."), "It is a useful tool, an hour long.");
    assert_eq!(a_or_an("Water is a liquid."), "Water is a liquid.");
}
