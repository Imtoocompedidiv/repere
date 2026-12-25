//! Every word of the Snowball project's French list, against the stem it publishes.
//! `data/snowball` is filled by `scripts/snowball.sh`.

use std::fs;
use std::path::Path;

#[test]
fn agrees_with_the_published_list() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/snowball");
    let read = |name| fs::read_to_string(folder.join(name)).expect("run scripts/snowball.sh first");
    let (words, stems) = (read("voc.txt"), read("output.txt"));
    let pairs: Vec<_> = words.lines().zip(stems.lines()).collect();
    assert!(pairs.len() > 20_000);
    let wrong: Vec<_> = pairs
        .iter()
        .map(|(word, stem)| (word, stem, repere::stem::stem(word)))
        .filter(|(_, stem, ours)| *stem != ours)
        .collect();
    assert!(wrong.is_empty(), "{} of {} differ: {:?}", wrong.len(), pairs.len(), &wrong[..wrong.len().min(20)]);
}
