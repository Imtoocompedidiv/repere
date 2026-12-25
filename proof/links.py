"""Links found in the texts, against the citations that the DILA recorded by hand and by program.

    python proof/links.py <snapshot.jsonl>

The two do not aim at the same thing. The DILA leaves many citations out, and records some that
the text only implies. What matters is that few of its citations are missed, and that the ones
found on top of it are right: a random sample of those is printed to be read.
"""

import json
import os
import random
import re
import sys


def key(num):
    return re.sub("[^a-z0-9-]", "", num.lower())


def main():
    with open(sys.argv[1], encoding="utf8") as lines:
        codes = [code["id"] for code in json.loads(next(lines))["codes"]]
        articles = [json.loads(line) for line in lines]
    numbers = {}
    for doc, article in enumerate(articles):
        numbers.setdefault((article["code"], key(article["num"])), doc)
    recorded = shared = found = 0
    extra = []
    for doc, article in enumerate(articles):
        theirs = {numbers.get((codes.index(code), key(num))) for code, num in article["cites"] if code in codes} - {None, doc}
        ours = {to for _, _, to in article["links"]} - {doc}
        recorded += len(theirs)
        found += len(ours)
        shared += len(theirs & ours)
        if theirs:
            extra += [(doc, link) for link in article["links"] if link[2] not in theirs and link[2] != doc]
    print(f"recorded by the DILA {recorded}, found here too {shared} ({100 * shared / recorded:.1f}%), found here in all {found}")
    seed = int(os.environ.get("SEED", random.randrange(10**9)))
    print(f"SEED={seed}, links that the DILA does not have, in articles where it has others:")
    for doc, (start, end, to) in random.Random(seed).sample(extra, min(len(extra), 30)):
        text = articles[doc]["text"].encode()
        around = (text[max(0, start - 60) : start] + b"[" + text[start:end] + b"]" + text[end : end + 70]).decode(errors="ignore")
        there = articles[to]
        print(f"- {' '.join(around.split())}\n    from code {articles[doc]['code']} to {there['num']} of code {there['code']}")


if __name__ == "__main__":
    main()
