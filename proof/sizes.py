"""What general compressors would make of the same pages.

    python proof/sizes.py <snapshot.jsonl> <what `repere index` printed about it>

Takes everything that a page of the index holds, written as compactly as text allows, cut into as
many pages, and compresses each page on its own. The dictionary has the size of the primer that
the page of the site loads. Needs Python 3.14 for its zstd.
"""

import json
import re
import sys
import zlib
from compression import zstd
from concurrent.futures import ThreadPoolExecutor

DICTIONARY = 64 << 10


def records(path):
    with open(path, encoding="utf8") as lines:
        next(lines)
        articles = [json.loads(line) for line in lines]
    cited = [[] for _ in articles]
    for doc, article in enumerate(articles):
        for to in {to for _, _, to in article["links"]} - {doc}:
            cited[to].append(doc)
    above = []
    for doc, (article, citing) in enumerate(zip(articles, cited)):
        path = article["path"]
        shared = next((i for i, (a, b) in enumerate(zip(path, above)) if a != b), min(len(path), len(above)))
        links = " ".join(f"{start} {end - start} {to - doc}" for start, end, to in article["links"])
        steps = " ".join(str(b - a) for a, b in zip([doc, *citing], citing))
        fields = [str(shared), *path[shared:], article["num"], article["id"], article["from"], article["until"] or "", article["text"], article["note"], links, steps]
        above = path
        yield "\0".join(fields).encode()


def main():
    path, report = sys.argv[1:]
    with open(report, encoding="utf8") as text:
        ours, count, padding = map(int, re.search(r"(\d+) articles, (\d+) pages, of which (\d+)", text.read()).groups())
    items = list(records(path))
    total = sum(map(len, items))
    pages, size = [[]], 0
    for item in items:
        if size >= total / count * len(pages):
            pages.append([])
        pages[-1].append(item)
        size += len(item)
    pages = [b"\n".join(page) for page in pages]
    trained = zstd.train_dict(pages[::7], DICTIONARY)
    options = {zstd.CompressionParameter.compression_level: 19, zstd.CompressionParameter.checksum_flag: 0}
    zlib_like = zlib.compressobj(9, zlib.DEFLATED, -15, zdict=trained.dict_content[-32768:])

    def deflate(page):
        coder = zlib_like.copy()
        return coder.compress(page) + coder.flush()

    def sizes(compress):
        with ThreadPoolExecutor(4) as threads:
            return sum(map(len, threads.map(compress, pages)))

    print(f"{len(items)} articles, {total} bytes in {len(pages)} pages")
    for name, size in [
        ("zlib -9", sizes(lambda page: zlib.compress(page, 9))),
        ("zlib -9, 32 kB dictionary", sizes(deflate)),
        ("zstd -19", sizes(lambda page: zstd.compress(page, options=options))),
        ("zstd -19, 64 kB dictionary", sizes(lambda page: zstd.compress(page, options=options, zstd_dict=trained))),
        ("the index", ours - padding),
        ("the index and its padding", ours),
    ]:
        print(f"{name:<28} {size:>11} {8 * size / total:6.2f} bits a byte")


if __name__ == "__main__":
    main()
