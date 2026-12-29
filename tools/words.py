#!/usr/bin/env python3
"""words/LANGUAGE.txt for the keyboard, the most frequent first.

    python3 -I tools/words.py DIRECTORY   # of LANGUAGE.txt with "word count" lines (FrequencyWords)
"""
import pathlib
import sys
import unicodedata

MOST = 32000
OUT = pathlib.Path(__file__).resolve().parent.parent / "words"
SR = dict(zip("abvgdđežzijklmnoprstćufhcčš", "абвгдђежзијклмнопрстћуфхцчш"))


def cyrillic(w):
    for a, b in (("dž", "џ"), ("lj", "љ"), ("nj", "њ")):
        w = w.replace(a, b)
    return "".join(SR.get(c, c) for c in w)


def fine(w):
    """Letters with their marks, and an apostrophe or a hyphen between them."""
    letter = lambda c: unicodedata.category(c)[0] in "LM" or c in "\u200c\u200d"
    if not w or not letter(w[0]) or not all(letter(c) or c in "'’-" for c in w) or w[-1] == "-":
        return False
    return len(w) < 25 and not any(a == b == c for a, b, c in zip(w, w[1:], w[2:]))


def put(lang, words):
    words = list(dict.fromkeys(words))[:MOST]
    (OUT / f"{lang}.txt").write_text("\n".join(words) + "\n", encoding="utf-8")
    print(lang, len(words))


def main():
    OUT.mkdir(exist_ok=True)
    # (The Georgian list there is broken: read in a wrong encoding.)
    for f in sorted(pathlib.Path(sys.argv[1]).glob("*.txt")):
        words = [unicodedata.normalize("NFC", l.split(" ")[0]) for l in f.read_text(encoding="utf-8").splitlines()]
        words = [w for w in words if fine(w)]
        # Other alphabets: what stands in Latin letters there is English.
        if sum(w[0] < "\u0250" for w in words[:500]) < 250:
            words = [w for w in words if w[0] >= "\u0250"]
        if f.stem == "sr":
            put("sr_latn", words)
            words = [cyrillic(w) for w in words if not set(w) & set("qwxy")]
        put(f.stem, words)


main()
