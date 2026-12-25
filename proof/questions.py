"""Relevance judgements written by the French administration, for the French administration.

Every practical sheet of service-public.gouv.fr answers one question and lists the articles of law
it rests on. Its title makes a query, those articles make the expected answers. Nobody here chose
either. Data: DILA, open licence 2.0.

    python proof/questions.py data/sheets.zip data/questions.jsonl
"""

import json
import re
import sys
import xml.etree.ElementTree as ET
import zipfile

NUMBER = r"(?:[LRDA]\.?\s?O?\.?\s?\*?\s?)?\d+(?:-\d+)*(?:\s(?:bis|ter|quater|quinquies|sexies|septies|octies|nonies|decies)\b)?(?:\s(?:[A-Z]{1,2}\b)(?!'))?"
RANGE = re.compile(rf"({NUMBER})(?:\s+à\s+({NUMBER}))?")


def number(text):
    """'L. 121-1' and 'L121-1' name the same article."""
    return re.sub(r"[\s.*]", "", text) if re.match(r"[LRDA]", text) else re.sub(r"\s+", " ", text)


def references(sheet):
    for ref in sheet.iter("Reference"):
        title = " ".join("".join(ref.find("Titre").itertext()).split())
        match = re.match(r"(Code .*?)\s*:\s*articles?\s+(.+)$", title)
        if not match:
            continue
        code, list_of_articles = match.groups()
        articles = [[number(a), number(b or a)] for a, b in RANGE.findall(list_of_articles)]
        subject = ref.find("Complement")
        yield {
            "code": code.replace("’", "'"),
            "articles": articles,
            "subject": " ".join("".join(subject.itertext()).split()) if subject is not None else "",
        }


def main(source, target):
    kept = 0
    with zipfile.ZipFile(source) as sheets, open(target, "w", encoding="utf-8", newline="\n") as out:
        for name in sorted(n for n in sheets.namelist() if re.fullmatch(r"F\d+\.xml", n)):
            sheet = ET.fromstring(sheets.read(name))
            title = sheet.findtext("{http://purl.org/dc/elements/1.1/}title")
            found = [r for r in references(sheet) if r["articles"]]
            if found:
                kept += 1
                line = {"id": name[:-4], "question": " ".join(title.split()), "references": found}
                out.write(json.dumps(line, ensure_ascii=False) + "\n")
    print(f"{kept} sheets with at least one article of a code")


if __name__ == "__main__":
    main(*sys.argv[1:])
