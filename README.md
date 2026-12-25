# Repère

[Open the page](https://imtoocompedidiv.github.io/repere/) · [Français](README.fr.md)

Full-text search over every French code in force: 165,483 articles in 76 codes, from the Code civil to the Code du travail. No server receives the query. The index is a set of static files on GitHub Pages, and the page reads the few ranges of bytes that each question needs, 37 kB for the median one out of an index of 72 MB.

[![Results for "autorité parentale séparation des parents", with article 373-2-2 of the Code civil open](docs/search.en.png)](https://imtoocompedidiv.github.io/repere/#q=autorit%C3%A9+parentale+s%C3%A9paration+des+parents)

The band under the search field is the law itself, all codes side by side. Each bar stands for 128 articles, and its height is the best score one of them could have. Yellow bars were read to answer, blue ones were ruled out without being read. Here, 3,924 entries of the lists were read out of 24,773, and the ten results are exactly those that a reading of all of them would give.

An article opens with its place in its code, its neighbours, the articles it cites and those that cite it. Passages go to a note with their reference, the date of their version and their link to Légifrance, and the note is exported to Markdown.

![A note beside the article it quotes, and what the search has cost](docs/note.en.png)

On a phone, the results and the article take turns.

<img src="docs/phone-results.png" width="300" alt="The results on a phone"> <img src="docs/phone-article.png" width="300" alt="The article on a phone">

The same engine also indexes text and Markdown files of your own, in the page. They stay in the browser.

## How it works

**The law.** The DILA, the office that runs Légifrance, publishes its LEGI database as one archive of 1.2 GB and a small one every evening. A workflow applies the new ones each night, keeps the articles in force that day and builds the index. Nothing of this data is in the repository.

**An index that is read from afar.** On a network, the cost of an answer is counted in bytes and in round trips. The engine never fetches anything: a question returns its answer or the list of byte ranges that are missing. The page fetches them together, hands them over and asks again. A search takes four round trips in general: the dictionary, the heads of the lists, the blocks that matter, the articles to show. The same Rust code runs in the tests, on the command line and in the page, where it has no dependency and weighs 113 kB once compressed.

**Reading only what can matter.** The score is BM25F [1] with a small bonus for articles that others cite [2]. It is computed when the index is built and stored as a whole number from 1 to 31, so a query only adds integers. Lists are cut in blocks, and the head of each list gives the best level of every block, as in block-max indexes [3]. The engine knows from the heads which blocks cannot change the ten first results, and does not ask for them. The usual traversal of such indexes moves a cursor from one document to the next and decides at each step what to read, which costs a round trip each time over a network. This one works on all the windows at once, in the spirit of [4], and asks for blocks in a few growing batches.

**Texts in small pages.** Results show excerpts, so texts have to be decoded a kilobyte at a time, and general compressors do poorly on so little. The model here predicts each bit from several contexts mixed by a small online network, as in PAQ [5], and starts from 64 kB of law chosen for what the rest repeats. It works on integers, because the page has to find exactly what another machine computed.

**What was typed.** Accents may be left out. An article number is found however it is written (`L. 121-1`, `l121-1`, `1240 code civil`). `"..."` asks for a phrase and `-` leaves a word out. A last word may be unfinished. A word that no code contains is looked up with one or two errors, by an automaton that runs along the sorted dictionary and skips the pages where nothing can match, after Schulz and Mihov [6]; the page says what it searched instead.

**Links.** The database gives citations for some articles only, without their place in the text. The links are found by reading the texts: `articles L. 121-1 à L. 121-3 et L. 122-1 du code de commerce`, `du même code`, `au présent article`.

The exact rules and the format, byte by byte, are in [docs/spec.md](docs/spec.md).

## What is checked

A second program, [proof/naive.py](proof/naive.py), follows the same rules with nothing clever: it keeps everything in memory, scores every article for every query, and takes its stemmer from the Snowball project. The two must agree on every article and every score.

| What | Result | How |
| --- | --- | --- |
| Every list of the index, articles and levels | 167,815 terms, 11,164,354 entries, no difference | `naive.py lists` |
| Random queries on all the codes: questions, words, phrases, exclusions, unfinished and misspelt words | 1,600 answers, no difference | `naive.py check` |
| The texts, headings, dates and links read back from the index | the 165,483 articles are those that went in | `repere index`, which writes nothing otherwise |
| The stemmer, on the word list of the Snowball project | 21,653 stems, no difference | `cargo test` |
| The spelling automaton, against the full table of distances | every pair of words of up to 4 and 5 letters over a three-letter alphabet | `cargo test` |
| The page in Chromium, Firefox and WebKit, at 1440 and 390 px | search, reading, note, keyboard, own documents, loss of network, change of edition, contrast and labels (axe-core, WCAG 2.2 AA rules) | `npm run test:page` |
| Citations that the DILA recorded between articles of the codes | 173,321 of 185,007 found in the texts (93.7 %) | `proof/links.py` |

And this is what a search costs, on 300 titles and subjects of practical sheets (see below):

| | Median | 95th percentile | Most |
| --- | ---: | ---: | ---: |
| **Page just opened**, bytes | 37 kB | 92 kB | 197 kB |
| requests | 19 | 49 | 94 |
| round trips | 4 | 5 | 7 |
| **After other searches**, bytes | 17 kB | 51 kB | 140 kB |
| requests | 10 | 27 | 53 |
| round trips | 3 | 4 | 6 |

The 1,600 random queries, meant to be awkward, cost about as much for the median. The worst of them, the phrase "articles mentionnés dans la", took 765 kB: all its words are everywhere in the law.

Pages of texts, each compressed on its own, all with the same content:

| | Size | Bits per byte of text |
| --- | ---: | ---: |
| zlib, level 9 | 59.6 MB | 2.81 |
| zstd, level 19 | 58.8 MB | 2.77 |
| zstd, level 19, with a dictionary of 64 kB made from the pages | 38.4 MB | 1.81 |
| this index | 31.6 MB | 1.49 |
| this index, with the padding that aligns pages on 1024 bytes | 37.0 MB | 1.74 |

All these figures come from one run of the [proof workflow](https://github.com/Imtoocompedidiv/repere/actions/runs/51801704876), on 25 December 2026. It runs again every week, and every push repeats the comparisons and the tests of the page on nine codes.

Queries are drawn at random with a seed that is printed, and `SEED=...` repeats a run. Costs were measured with the page itself in Chromium, on a local server that answers ranges as GitHub Pages does. On top of them, the first visit loads the page, the engine, the typefaces and the root of the index, about 250 kB. On the same day, another draw of 300 queries on the published site, from a laptop, gave the answers of the native engine every time: 38 kB and 263 ms at the median with the page just opened, 100 kB and 548 ms at the 95th percentile.

### Is the right article among the first?

The Service-Public website explains the law in practical sheets, and lists under each the articles it rests on. The title of a sheet makes a query, and those articles are the expected answers. Some references come with a few words on their subject, which make a second set. Nobody here chose either. The settings were tuned on half of the sheets, and these are the figures of the other half.

| | Queries | First | In the first 5 | In the first 10 | Mean reciprocal rank |
| --- | ---: | ---: | ---: | ---: | ---: |
| Titles of the sheets | 1,248 | 35.3 % | 54.4 % | 61.9 % | 0.434 |
| Subjects of the references | 3,651 | 46.2 % | 64.2 % | 70.3 % | 0.540 |

The headings bring the most: take them out of the score, and the right article comes first for 17 % of the subjects where it did for 44 %. Some titles leave little to a search by words, such as "Le débridage d'une moto est-il autorisé ?", and the sheets do not list every article that would do.

## Limits

- The search matches words, their inflected forms and their spelling. It does not know that a tenant is a lessee.
- A misspelt word is corrected only if it has four letters or more, its first letter is right and no code contains it as typed.
- Links are found by rules. In two samples of 30 links that the database does not have, 29 were right each time, and both errors have been corrected since. Citations of laws, decrees and European texts are left as text.
- Pictures, often formulas, are absent from the data. The text usually says where one is missing.
- Only the version in force is indexed. Légifrance has the earlier ones, and its text is the only official one.
- GitHub stops scheduled workflows after 60 days without activity in the repository. The page always shows the date of its data.
- This is a search tool and gives no legal advice.

## Run it

Rust, Node 22.18 or later and, for the comparison, Python 3.14.

```sh
cargo build --release -p repere-cli
alias repere=target/release/repere
repere corpus data/corpus.jsonl.gz                      # reads the 1.2 GB of the stock, three quarters of an hour
repere snapshot data/corpus.jsonl.gz data/all.jsonl
repere index data/all.jsonl data/index
repere search data/index responsabilité du fait des choses

rustup target add wasm32-unknown-unknown
cd web && npm ci && npm run engine && npm run build
npm run serve -- ../data/index                          # http://localhost:5100/repere/
```

The `corpus` artifact of the last run of the [site workflow](.github/workflows/site.yml) saves the first step.

| Where | What |
| --- | --- |
| `crates/engine/src/text.rs`, `stem.rs`, `query.rs`, `fuzzy.rs`, `meaning.rs` | words, stems, what was typed and what it may mean |
| `crates/engine/src/score.rs`, `invert.rs`, `list.rs`, `words.rs`, `build.rs` | levels, lists, dictionary, writing the index |
| `crates/engine/src/search.rs`, `store.rs`, `index.rs` | which blocks to ask for, and what has arrived |
| `crates/engine/src/coder.rs`, `model.rs`, `article.rs` | arithmetic coding, model of the texts, pages of articles |
| `crates/cli/` | reading LEGI, finding links, building, measuring |
| `crates/wasm/`, `web/` | the engine for the page, the page and its tests |
| `proof/` | the second implementation, the questions, the comparisons |

## Sources

1. S. Robertson, H. Zaragoza, M. Taylor, "Simple BM25 extension to multiple weighted fields", CIKM 2004. [doi](https://doi.org/10.1145/1031171.1031181)
2. N. Craswell, S. Robertson, H. Zaragoza, M. Taylor, "Relevance weighting for query independent evidence", SIGIR 2005. [doi](https://doi.org/10.1145/1076034.1076106)
3. S. Ding, T. Suel, "Faster top-k document retrieval using block-max indexes", SIGIR 2011. [doi](https://doi.org/10.1145/2009916.2010048)
4. A. Mallia, T. Suel, N. Tonellotto, "Faster Learned Sparse Retrieval with Block-Max Pruning", SIGIR 2024. [doi](https://doi.org/10.1145/3626772.3657906)
5. M. Mahoney, "Adaptive Weighing of Context Models for Lossless Data Compression", Florida Tech, report CS-2005-16, 2005. [pdf](http://mattmahoney.net/dc/cs200516.pdf)
6. K. U. Schulz, S. Mihov, "Fast string correction with Levenshtein automata", *IJDAR* 5, 2002. [doi](https://doi.org/10.1007/s10032-002-0082-8)

The law comes from [LEGI](https://echanges.dila.gouv.fr/OPENDATA/LEGI/), published by the DILA under the [open licence 2.0](https://www.etalab.gouv.fr/licence-ouverte-open-licence/): `Freemium_legi_global_20261108-140000.tar.gz` and the daily archives that followed, up to `LEGI_20261224-221423.tar.gz` for the figures above. The practical sheets come from [Service-Public](https://lecomarquage.service-public.gouv.fr/vdd/3.5/part/zip/), by the DILA, under the same licence.

The French stemmer is written after the [algorithm of the Snowball project](https://snowballstem.org/algorithms/french/stemmer.html), whose word list (BSD licence) is used in the tests. The typefaces are [Inria Serif and Inria Sans](https://github.com/BlackFoundryCom/InriaFonts) by Black[Foundry], under the SIL Open Font License. The engine and the page ship no other third-party code. The command line uses flate2, rayon, roxmltree, serde and tar (MIT or Apache 2.0), the page is built with Vite (MIT) and TypeScript (Apache 2.0) and tested with Playwright (Apache 2.0) and axe-core (MPL 2.0), and the naive program uses NumPy and snowballstemmer (BSD).

## Credits

Designed and written by Claude (Anthropic) on the Imtoocompedidiv account, with carte blanche from its owner. The earlier version of this repository, a search through one's own documents with sourced notes, was the owner's. MIT licence.
