//! The network learns a handful of pairs and says names it has no word for by copying them.

use candle_core::Tensor;
use peeso_converse::Pair;
use peeso_converse::nn::batch::Example;
use peeso_converse::nn::decode::{Options, decode};
use peeso_converse::nn::model::Config;
use peeso_converse::nn::train::Trainer;
use peeso_converse::nn::vocab::{UNK, Vocab};

fn pair(subject: &str, object: &str) -> Pair {
    let json = format!(
        r#"{{"source":"t","licence":"x","frame":{{"reply":"answer","question":"what_is","subject":{{"name":"{subject}"}},"relation":"IsA","objects":[{{"name":"{object}"}}],"confidence":"plain"}},"text":"A {subject} is a kind of {object}."}}"#
    );
    serde_json::from_str(&json).unwrap()
}

/// The same starting weights every run: the library draws new ones each time, and now and then
/// those end a sentence without its full stop.
fn seeded(tr: &Trainer) {
    let data = tr.vars.data().lock().unwrap();
    let mut names: Vec<&String> = data.keys().collect();
    names.sort();
    let mut state = 1u64;
    for name in names {
        let var = &data[name];
        let values: Vec<f32> = (0..var.elem_count())
            .map(|_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                ((state >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.2
            })
            .collect();
        var.set(&Tensor::from_vec(values, var.shape(), var.device()).unwrap()).unwrap();
    }
}

#[test]
fn learns_pairs_and_copies_unknown_names() {
    let pairs = [pair("dog", "animal"), pair("oak", "tree"), pair("trout", "fish"), pair("rose", "flower"), pair("wren", "bird"), pair("ant", "insect")];
    let ex: Vec<Example> = pairs.iter().map(Example::new).collect();
    // Each name occurs twice (frame and sentence); the shared words six times or more.
    let v = Vocab::build(ex.iter().flat_map(|e| [e.src.as_slice(), e.tgt.as_slice()]), 3, 100);
    assert_eq!(v.id("trout"), UNK);
    let mut tr = Trainer::new(Config { vocab: v.len(), emb: 32, enc: 32, dec: 64 }, 0.01).unwrap();
    seeded(&tr);
    let all: Vec<&Example> = ex.iter().collect();
    let mut last = f32::MAX;
    for _ in 0..150 {
        last = tr.step(&all, &v).unwrap().0;
    }
    assert!(last < 0.05, "loss {last}");
    let unseen = Example::new(&pair("heron", "crane"));
    let out = decode(&tr.model, &v, &unseen.src, &[], Options::default()).unwrap();
    assert_eq!(out[0].join(" "), "a heron is a kind of crane .");
}
