# What the index holds and how a query reads it

The first half gives the rules that decide which articles answer a query and in what order. Two
programs follow them: the engine in `crates/engine`, and `proof/naive.py`, which keeps every
article in memory and scores them all. The second half gives the bytes, which only the engine knows.

## Words

A text is cut into words in lower case. `œ` and `æ` become `oe` and `ae`, and the micro sign of `µg`
the Greek letter it stands for. Accents are kept.

- A run of letters is a word. Everything else separates, so `l'œuvre` gives `l` and `oeuvre`.
- A run of digits is a word, with what follows it: `1384-1`, `1er`. Groups of three digits after a
  space belong to the number: `15 000` gives `15000`.
- The number of an article is one word however it is typed: `L. 121-1`, `L121-1` and `l 121-1` give
  `l121-1`, `R.* 123-4` gives `r123-4`, `L.O. 6111-1` gives `lo6111-1`. A lone letter before a number
  is only read this way if it is a capital, has a point, touches the number, or if the number has a
  hyphen: `il a 12 ans` holds no article. A letter that touches the end of the number rules it out:
  `D21S11`, a marker of DNA, gives `d`, `21s` and `11`.

Single letters and 66 French words such as `de`, `les`, `pour` or `est` are function words. They
are not searchable alone.

Words are filed under their stem, computed by the French algorithm of the Snowball project and
then stripped of accents. Numbers are filed as they are.

## Score

An article has four fields. Each has a weight and a dilution.

| Field | Weight | Dilution |
| --- | --- | --- |
| its number | 3 | 0 |
| the nearest heading above it | 3 | 0.75 |
| the other headings, and the title of the code | 1.5 | 0.75 |
| its text | 1 | 0.5 |

For a word that stands `n` times in a field of `l` searchable words, when that field has `m` on
average over all articles:

    frequency = sum over the fields of  weight * n / (1 - dilution + dilution * l / m)
    standing  = 0.8 + 0.2 * c / (c + 4)          c: number of articles that cite this one
    level     = round(31 * standing * frequency / (1.4 + frequency)), and at least 1

This is BM25F with a part that does not depend on the query. The level is computed when the index
is built, in double precision, and only the level is stored. From there on, everything is integers.

    rarity(h) = floor(64 * log2((2N + 2) / (2h + 1)))     N articles, h of which hold the word

## Queries

- `"..."` or `«...»` asks for a phrase. The words must follow one another in one paragraph with the
  same function words between them. Function words before the first one are ignored.
- `-word` and `-"a phrase"` exclude. The hyphen must not follow a letter or a digit.
- Other words make the query less strict: an article may lack some of them. Fourteen words that
  ask more than they describe, `comment` or `pourquoi` for example, are dropped when others remain.

A typed word stands for all forms that have its spelling, accents aside. If accents were typed and
that very form exists, it alone counts. Then, in this order:

1. If the word is the last one and nothing follows it, it may be the start of a longer one: from
   three letters on, the four most used forms that begin with it are added, for 6/8 of the score.
2. If nothing was found, forms at one error (a letter added, removed, replaced, or two neighbours
   swapped) replace it, for 4/8 of the score. The three most used are kept. From eight letters on,
   two errors are tried if one gave nothing. The first letter must be right and words of fewer than
   four letters are left alone.
3. If nothing was found, the stem of the word is looked up.

Each word typed, and each word of a phrase, adds to the score of an article the largest
`level * weight` among the forms it may stand for, where `weight = rarity(h) * share` and `h` is the
largest number of holders among those forms. Without that last rule a rare misreading would weigh
more than the word that was meant. Equal scores are ordered by the place of the article in the
law.

A number typed with or without a code (`1240 code civil`, `L. 761-1 CJA`) also names articles. They
are shown apart, above the others, and their score does not change.

## Files

    root.bin              read once, when the page opens
    <edition>/0.bin       the data, cut every 8 MiB
    <edition>/1.bin       ...

`<edition>` is a hash of the data. A `root.bin` kept by some cache can therefore never be read with
the bytes of another index: it leads to its own files or to none, and the page then asks for the
root again.

The data has five areas, one after the other. Positions are bytes from the start of the data.

| Area | Unit that decodes alone | What tells where it is |
| --- | --- | --- |
| articles | a page: one slot of 1024 bytes, or several for a long article | the root |
| dictionary | a page of 160 forms | the root |
| lists | the head of a list, or one of its blocks | the dictionary, the head |
| occurrences | the same | the dictionary, the head |
| contents | the headings of a code | the root |

### Coding

Every unit is an arithmetic code of its own. There is one function per structure and it is used in
both directions: given an encoder it writes the value, given a decoder it ignores the value and
returns the one it reads. A reader cannot drift from its writer.

Small numbers go through adaptive bits: first how many bits the number has, then the two after
its leading one, then the rest raw. Texts go through a model that predicts each bit from the last one to five
bytes, the current word, the current word with the one before, and the last long repeat. A layer
of online weights mixes the predictions, as in the PAQ programs of Matt Mahoney. Every unit is
short, so the model does not start from nothing: `root.bin` begins with 64 kB of text chosen in the
corpus, compressed, and each unit starts from the model as those texts left it.

The model uses integers only. The page has to decode, in a browser, what another machine encoded.

### Articles

A page holds as many articles as fit in its slots. An article that needs more than four slots has
a page of its own: its first four are enough to show an excerpt, and no other article stands behind
it. Each one has its headings, coded as what changes
from the previous article, then its number, its identifier at Légifrance, its dates, its text, the
nota, the links and the articles that cite it. A link can only start at a word with a digit, so it
costs one yes or no for each of those and, when it is yes, the distance to the article it leads to.

### Dictionary

Forms are sorted by spelling without accents. Each comes with its number of uses, and the first
form of a stem comes with the entry of that stem: number of holders, position of its list and of
its occurrences, and the articles whose number it is. Up to four holders are given on the spot,
and there is no list. A prefix whose forms run over several pages has its four most used forms
written on the first of them, so completion never reads more than one page.

### Lists

A list gives the articles that hold a word, with the level of each. Up to 1024 holders it is one
block. Beyond, it is cut in windows of 128, 256, 512… articles, all of the same width, chosen so
that a block has about 64 holders. A head gives the size of each block and the best level in it.

Windows are aligned on powers of two, so the windows of two lists always nest. Occurrences are cut
at the same places, and give for each holder the position of the word, which form it was, and what
function words stood before it: a number for the 255 most frequent sequences, a 32-bit hash for the
others. The root holds a salt for which no two sequences of the corpus have the same hash, which
makes phrases exact and not merely probable.

## Reading

The engine never fetches anything. A question returns either its answer or the list of byte ranges
that are missing. The caller fetches them all at once, hands them over, and asks again from the
start. Decoded units are kept, so starting over costs little. Ranges less than 1 KiB apart are
joined.

A typical search takes four round trips:

1. the pages of the dictionary for the words typed,
2. the lists that are smaller than 16 KiB, and the heads of the longer ones,
3. the blocks of long lists that may matter, in rounds of 8 KiB, then of twice what was read so far,
4. the pages of the ten articles to show.

Step 3 works on windows of 128 articles. The best levels in the heads give an upper bound for each
window. Windows are visited from the highest bound down and what is known of their articles sets a
threshold, the tenth best score that is certain. A block is asked for only if an article in it
could still beat that threshold. The search ends when none can, and its result is then the one that
reading everything would give. This is the idea of block-max WAND. The traversal differs because
the cost does: a cursor that moves from one document to the next decides each step on what it has
just read, which costs nothing in memory and a round trip on a network.
