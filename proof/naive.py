"""The same search written a second time, with nothing clever in it.

It reads the snapshot and not the index, takes its stemmer from the Snowball project, scores
every article for every query and checks phrases on the texts. The rules both programs follow are
in docs/spec.md. Three commands:

    python proof/naive.py queries <snapshot.jsonl> <sheets.jsonl> <queries.txt> [count]
    python proof/naive.py check <snapshot.jsonl> <answers.jsonl>
    python proof/naive.py lists <snapshot.jsonl> <lists.jsonl>

The first one draws queries, from a seed that it prints. The second one answers those that the
engine has answered and fails if a single article or score differs. The third one compares, for
every word, the articles that hold it and the level of each.
"""

import json
import os
import random
import re
import sys
import time
from collections import defaultdict

import numpy as np
import snowballstemmer

FUNCTION_WORDS = set(
    """au aux avec ce ces cet cette ceux celui celle celles dans de des du elle elles en est et eux il ils la le les
    leur leurs lui mais me ne ni nos notre nous on ont ou par pas pour qu que quel quelle quelles quels qui quoi sa se
    ses si son sont sur ta te tes tu un une vos votre vous""".split()
) | set("abcdefghijklmnopqrstuvwxyz")
ASKING = set("comment pourquoi quand combien puis peut peux doit dois ai ma mon mes faut".split())
ACCENTS = str.maketrans("àáâãäåāçèéêëēìíîïñòóôõöōùúûüūýÿ", "a" * 7 + "c" + "e" * 5 + "i" * 4 + "n" + "o" * 6 + "u" * 5 + "yy")
LETTER = "a-zß-öø-ɏͰ-Ͽ"
SPACE = " \u00a0\u202f\u2009"
HYPHEN = "-\u2010\u2011"

# A lettered article number, a number with its thousands and hyphens, or a word. Numbers are taken
# whole or not at all: "D21S11", a marker of DNA, does not hold article D2.
WORD = re.compile(
    rf"""(?P<ref>(?P<l>[LRDAlrda])(?P<d1>\.?)(?P<o>(?<=[Ll])[Oo]\.?|(?<=[Ll]\.)[Oo]\.?)?(?P<s1>[{SPACE}]?)(?P<star>[*.]*)(?P<s2>[{SPACE}]?)
         (?P<n>[0-9]++)(?P<p>(?:[{HYPHEN}][0-9]++)*+)(?![{LETTER}]))
       |(?P<num>[0-9]+)
       |(?P<word>[{LETTER}]+)""",
    re.X | re.I,
)
THOUSANDS = re.compile(rf"[{SPACE}]([0-9]{{3}})(?![0-9])")
PARTS = re.compile(rf"(?:[{HYPHEN}][0-9]+)*")
LETTERS = re.compile(rf"[{LETTER}]*", re.I)


def lower(text):
    if text.isascii():
        return text.lower()
    # Letter by letter: Python would make two of "İ". The micro sign is taken for the Greek letter.
    return "".join(c.lower()[0] for c in text).replace("\u00b5", "\u03bc").replace("œ", "oe").replace("æ", "ae")


def tokens(text):
    """(form, start, end) of every word."""
    found, at = [], 0
    while match := WORD.search(text, at):
        start, end = match.span()
        if match["ref"]:
            marked = match["l"].isupper() or match["d1"] or (match["o"] or "").endswith(".") or match["star"]
            if not (marked or match["p"] or not (match["s1"] or match["s2"])):
                # "a 12": an ordinary word before a number.
                end = LETTERS.match(text, start).end()
                found.append((lower(text[start:end]), start, end))
                at = end
                continue
            form = match["l"].lower() + ("o" if match["o"] else "") + match["n"] + re.sub(f"[{HYPHEN}]", "-", match["p"])
        elif match["num"]:
            form = match["num"]
            if len(form) <= 3:
                while group := THOUSANDS.match(text, end):
                    form, end = form + group[1], group.end()
            parts = PARTS.match(text, end)
            form, end = form + re.sub(f"[{HYPHEN}]", "-", parts[0]), parts.end()
            letters = LETTERS.match(text, end)
            form, end = form + lower(letters[0]), letters.end()
        else:
            form = lower(match["word"])
        found.append((form, start, end))
        at = end
    return found


def fold(form):
    return form.translate(ACCENTS)


STEMMER = snowballstemmer.stemmer("french")
NUMBERED = re.compile("[a-z]*[0-9]")


def term(form, known={}):
    if form not in known:
        known[form] = form if NUMBERED.match(form) else fold(STEMMER.stemWord(form))
    return known[form]


def searchable(text):
    """Words that carry meaning, each with the function words before it, or a line break."""
    glue, at, found = [], 0, []
    for form, start, end in tokens(text):
        if "\n" in text[at:start]:
            glue = None
        at = end
        folded = fold(form)
        if folded not in FUNCTION_WORDS:
            found.append((form, "\n" if glue is None else " ".join(glue)))
            glue = []
        elif glue is not None:
            glue.append(folded)
    return found


# Weight of a field and how far its length dilutes its words: number, nearest heading, headings
# above with the title of the code, text.
FIELDS = [(3.0, 0.0), (3.0, 0.75), (1.5, 0.75), (1.0, 0.5)]
HALF = 1.4
CITED, CITED_HALF = 0.2, 4.0
LEVELS = 31


class Naive:
    def __init__(self, path):
        with open(path, encoding="utf8") as lines:
            codes = json.loads(next(lines))["codes"]
            self.articles = [json.loads(line) for line in lines]
        self.uses = defaultdict(int)
        holders, counts = defaultdict(lambda: ([], [])), []
        lengths = np.zeros((len(self.articles), 4))
        for doc, article in enumerate(self.articles):
            path = article["path"]
            above = [codes[article["code"]]["title"], *path[:-1]]
            count = defaultdict(lambda: [0, 0, 0, 0])
            for field, texts in enumerate([[article["num"]], path[-1:], above, [article["text"]]]):
                for text in texts:
                    for form, _, _ in tokens(text):
                        if fold(form) not in FUNCTION_WORDS:
                            self.uses[form] += 1
                            count[term(form)][field] += 1
                            lengths[doc, field] += 1
            for key, fields in count.items():
                docs, rows = holders[key]
                docs.append(doc)
                rows.append(len(counts))
                counts.append(fields)
        counts = np.array(counts, dtype=np.float64)
        averages = lengths.sum(axis=0) / len(self.articles)
        cited = np.zeros(len(self.articles))
        for doc, article in enumerate(self.articles):
            for to in {to for _, _, to in article["links"]} - {doc}:
                cited[to] += 1
        standing = 1.0 - CITED + CITED * (cited / (cited + CITED_HALF))
        self.lists = {}
        for key, (docs, rows) in holders.items():
            docs = np.array(docs)
            frequency = np.zeros(len(docs))
            for field, (weight, dilution) in enumerate(FIELDS):
                held = counts[rows, field]
                if averages[field]:
                    frequency += np.where(held > 0, weight * held / (1.0 - dilution + dilution * (lengths[docs, field] / averages[field])), 0.0)
            share = frequency / (HALF + frequency) * standing[docs]
            self.lists[key] = docs, np.clip(np.floor(share * LEVELS + 0.5), 1, LEVELS).astype(np.int64)
        # The dictionary: every form in a text or heading, by spelling without accents.
        self.forms = sorted(self.uses, key=lambda form: (fold(form), form))
        self.folded = [fold(form) for form in self.forms]
        self.spelt = defaultdict(list)
        for form, folded in zip(self.forms, self.folded):
            self.spelt[folded].append(form)
        width = max(map(len, self.folded))
        self.letters = np.zeros((len(self.forms), width), dtype=np.int32)
        for row, folded in enumerate(self.folded):
            self.letters[row, : len(folded)] = [ord(c) for c in folded]
        self.sizes = np.array([len(folded) for folded in self.folded])
        self.used = np.array([self.uses[form] for form in self.forms])

    def same(self, form):
        """Forms spelt like this one. Accents count when some were typed and such a form exists."""
        same = self.spelt.get(fold(form), [])
        return [form] if fold(form) != form and form in same else same

    def near(self, folded, errors):
        """Forms at that many errors or fewer, by the full table of distances, a column at a time."""
        rows = np.flatnonzero((abs(self.sizes - len(folded)) <= errors) & (self.letters[:, 0] == ord(folded[0])))
        letters, sizes = self.letters[rows], self.sizes[rows]
        table = [[np.full(len(rows), i + j) for j in range(len(folded) + 1)] for i in range(letters.shape[1] + 1)]
        for i in range(1, min(letters.shape[1], len(folded) + errors) + 1):
            for j in range(1, len(folded) + 1):
                a, b = letters[:, i - 1], ord(folded[j - 1])
                best = np.minimum(table[i - 1][j - 1] + (a != b), np.minimum(table[i - 1][j], table[i][j - 1]) + 1)
                if i > 1 and j > 1:
                    swapped = (a == ord(folded[j - 2])) & (letters[:, i - 2] == b)
                    best = np.where(swapped, np.minimum(best, table[i - 2][j - 2] + 1), best)
                table[i][j] = best
        distance = np.stack([table[i][len(folded)] for i in range(letters.shape[1] + 1)])[sizes, np.arange(len(rows))]
        return rows[distance <= errors]

    def most_used(self, rows, count):
        return [self.forms[row] for row in rows[np.argsort(-self.used[rows], kind="stable")][:count]]

    def meaning(self, form, open_):
        """The words of the index that one typed may stand for, and their worth in eighths."""
        folded, choices = fold(form), {}
        for same in self.same(form):
            choices.setdefault(term(same), 8)
        known = bool(choices)
        letters = re.fullmatch("[a-z]+", folded)
        if open_ and letters and len(folded) >= 3:
            rows = np.array([i for i, other in enumerate(self.folded) if other.startswith(folded)], dtype=np.int64)
            for longer in self.most_used(rows, 4):
                known = True
                choices.setdefault(term(longer), 6)
        if not known and letters and len(folded) >= 4:
            for errors in [1] if len(folded) < 8 else [1, 2]:
                for close in self.most_used(self.near(folded, errors), 3):
                    known = True
                    choices.setdefault(term(close), 4)
                if known:
                    break
        if not known and term(form) in self.lists:
            choices[term(form)] = 8
        return choices

    def rarity(self, holders):
        """64 times the binary logarithm of (2 n + 2) / (2 holders + 1), rounded down."""
        above, below = (2 * len(self.articles) + 2) ** 64, (2 * holders + 1) ** 64
        power = above.bit_length() - below.bit_length()
        return max(1, power if below << power <= above else power - 1)

    def holds(self, doc, phrase):
        words = searchable(self.articles[doc]["text"])
        wanted = [(set(self.same(form)), glue) for form, glue in phrase]
        return any(
            all(form in forms and (i == 0 or glue == before) for i, ((form, before), (forms, glue)) in enumerate(zip(words[at:], wanted)))
            for at in range(len(words) - len(phrase) + 1)
        )

    def answer(self, typed, count=10):
        words, phrases, without = parse(typed)
        scores = np.zeros(len(self.articles), dtype=np.int64)
        clauses = [self.meaning(form, open_) for form, open_ in words]
        clauses += [{term(same): 8 for same in self.same(form)} for phrase in phrases for form, _ in phrase]
        for choices in filter(None, clauses):
            weight = self.rarity(max(len(self.lists[key][0]) for key in choices))
            best = np.zeros_like(scores)
            for key, worth in choices.items():
                docs, levels = self.lists[key]
                best[docs] = np.maximum(best[docs], levels * max(1, weight * worth // 8))
            scores += best
        for phrase in phrases:
            for form, _ in phrase:
                held = np.zeros(len(scores), dtype=bool)
                for same in self.same(form):
                    held[self.lists[term(same)][0]] = True
                scores[~held] = 0
        excluded = [phrase for phrase in without if len(phrase) > 1]
        for ((form, _),) in (phrase for phrase in without if len(phrase) == 1):
            for same in self.same(form):
                scores[self.lists[term(same)][0]] = 0
        hits = []
        for doc in np.lexsort((np.arange(len(scores)), -scores)):
            if scores[doc] == 0 or len(hits) == count:
                break
            if all(self.holds(doc, p) for p in phrases) and not any(self.holds(doc, p) for p in excluded):
                hits.append([int(doc), int(scores[doc])])
        return hits


QUOTED = re.compile('(?<!\\w)(-?)["«»“”]([^"«»“”]*)["«»“”]?|(["«»“”])([^"«»“”]*)["«»“”]?')


def parse(typed):
    phrases, without = [], []

    def quoted(match):
        phrase = trimmed(match[2] if match[3] is None else match[4])
        if phrase:
            (without if match[1] else phrases).append(phrase)
        return "\n"

    def excluded(match):
        phrase = trimmed(match[1])
        if phrase:
            without.append(phrase)
        return "\n"

    rest = QUOTED.sub(quoted, typed)
    rest = re.sub(r"(?<!\S)-(\S*)", excluded, rest)
    words = []
    for form, _, end in tokens(rest):
        if fold(form) not in FUNCTION_WORDS:
            words.append((form, end == len(rest) and not re.search("[0-9]", form)))
    if phrases or any(fold(form) not in ASKING for form, _ in words):
        words = [word for word in words if fold(word[0]) not in ASKING]
    return first_of_each(words), phrases, without


def first_of_each(words):
    seen = {}
    for form, open_ in words:
        seen.setdefault(form, open_)
    return list(seen.items())


def trimmed(text):
    words = searchable(text)
    return [(form, "" if i == 0 else glue) for i, (form, glue) in enumerate(words)]


def draw(naive_path, sheets, count):
    seed = int(os.environ.get("SEED", random.randrange(10**9)))
    print(f"SEED={seed}")
    draw = random.Random(seed)
    with open(naive_path, encoding="utf8") as lines:
        next(lines)
        texts = [text for text in (json.loads(line)["text"] for line in lines) if len(text) > 40]
    with open(sheets, encoding="utf8") as lines:
        questions = [json.loads(line)["question"] for line in lines]

    def passage(size):
        words = draw.choice(texts).replace("\t", " ").replace('"', " ").split("\n")[0].split()
        start = draw.randrange(max(1, len(words) - size + 1))
        return words[start : start + size]

    def word():
        while True:
            found = re.findall(r"[^\W\d_]{4,}", " ".join(passage(8)))
            if found:
                return draw.choice(found)

    def misspelt(word):
        at = draw.randrange(1, len(word))
        letter = draw.choice("abcdefghijklmnopqrstuvwxyz")
        return draw.choice([word[:at] + word[at + 1 :], word[:at] + letter + word[at:], word[:at] + letter + word[at + 1 :], word[: at - 1] + word[at : at + 1] + word[at - 1] + word[at + 1 :]])

    kinds = [
        lambda: draw.choice(questions),
        lambda: " ".join(word() for _ in range(draw.randint(1, 4))) + " ",
        lambda: " ".join(passage(draw.randint(2, 7))) + " ",
        lambda: f'"{" ".join(passage(draw.randint(2, 6)))}"',
        lambda: f'{word()} "{" ".join(passage(draw.randint(2, 4)))}" ',
        lambda: f"{word()} {word()} -{word()}",
        lambda: f'{word()} -"{" ".join(passage(2))}" ',
        lambda: f"{word()} {word()[: draw.randint(2, 6)]}",
        lambda: f"{misspelt(word())} {word()} ",
    ]
    return [draw.choice(kinds)().replace("\n", " ") for _ in range(count)]


def compare(naive, path):
    """Every list of the index against those computed here."""
    entries, wrong, left = 0, 0, set(naive.lists)
    with open(path, encoding="utf8") as lines:
        for line in lines:
            key, theirs = json.loads(line)
            docs, levels = naive.lists.get(key, (np.zeros(0, dtype=np.int64),) * 2)
            left.discard(key)
            entries += len(theirs)
            if not np.array_equal(docs * 32 + levels, theirs):
                wrong += 1
                if wrong <= 10:
                    differ = sorted(set((docs * 32 + levels).tolist()) ^ set(theirs))
                    print(f"{key!r}: {[(packed // 32, packed % 32) for packed in differ[:10]]}")
    print(f"{len(naive.lists)} terms, {entries} entries, {wrong} lists that differ, {len(left)} missing")
    return wrong + len(left)


def main():
    command, snapshot, *others = sys.argv[1:]
    if command == "queries":
        sheets, to, *count = others
        with open(to, "w", encoding="utf8", newline="\n") as out:
            out.writelines(f"{query}\n" for query in draw(snapshot, sheets, int(*count or ["3000"])))
        return
    start = time.time()
    naive = Naive(snapshot)
    print(f"{len(naive.articles)} articles read in {time.time() - start:.0f} s")
    if command == "lists":
        sys.exit(compare(naive, others[0]) > 0)
    start, checked, wrong = time.time(), 0, 0
    with open(others[0], encoding="utf8") as answers:
        for line in answers:
            theirs = json.loads(line)
            ours = naive.answer(theirs["query"])
            checked += 1
            if ours != theirs["hits"]:
                wrong += 1
                if wrong <= 10:
                    print(f"{theirs['query']!r}\n  engine {theirs['hits']}\n  naive  {ours}")
    print(f"{checked} queries answered in {time.time() - start:.0f} s, {wrong} with another answer")
    sys.exit(wrong > 0)


if __name__ == "__main__":
    main()
