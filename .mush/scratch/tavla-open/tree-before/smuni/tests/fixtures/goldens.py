# -*- coding: utf-8 -*-
"""Generate smuni's golden fixtures with the official implementation.

    uv venv --python 3.12 venv
    uv pip install model2vec numpy tokenizers
    ./venv/bin/python goldens.py <hf dir>

where <hf dir> holds the pinned revision of minishlab/potion-base-8M (see
README.md for the download). Writes corpus.json, tokens.json and
embeddings.json next to this file.

model2vec's StaticModel is the reference. Where this repo's docs and the
reference disagree, the reference wins and the fixture says so.
"""
import hashlib, json, os, sys, unicodedata

import numpy as np
import model2vec
from model2vec import StaticModel

FIX = os.path.dirname(os.path.abspath(__file__))
MODEL_DIR = os.path.join(FIX, "..", "..", "model", "potion-base-8M")
MAX_LENGTH = 512


CAFE_NFC = unicodedata.normalize("NFC", "caf\u00e9 na\u00efve r\u00e9sum\u00e9 \u00c5ngstr\u00f6m")
CAFE_NFD = unicodedata.normalize("NFD", CAFE_NFC)
assert CAFE_NFC != CAFE_NFD, "the two forms must differ, or the fixture proves nothing"

LONG_EN = (
    "The librarian keeps no state it did not derive. Every judgment is a "
    "function of the facts it was handed, and the version it was handed them "
    "under. When the model changes, the key changes, and the old answer is "
    "borrowed rather than mixed. This is the whole discipline: nothing is "
    "invalidated by time, only by a question that was never asked before. "
) * 12

CORPUS = [
    # --- the ordinary middle ---------------------------------------------
    ("plain_simple", "The quick brown fox jumps over the lazy dog.",
     "the ordinary case: plain lowercase-able English, one sentence"),
    ("plain_model_card", "Example sentence",
     "the string the model card itself embeds"),
    ("plain_paragraph",
     "Talebox is a household box. It holds your photos, your notes and your "
     "people. Nothing leaves it unless you say so.",
     "several sentences, the shape most real evidence takes"),
    ("case_mixed", "MiXeD CaSe HeLLo WoRLD",
     "lowercasing: the normalizer folds this before the vocab is consulted"),
    ("repeated_token", "test test test test test",
     "the same row five times — the mean must still be that row"),
    ("single_char", "a",
     "one character, one token"),

    # --- nothing, and almost nothing --------------------------------------
    ("empty", "",
     "the empty string embeds to the zero vector, never an error"),
    ("single_space", " ",
     "one space: no pre-token survives, so this is the zero vector too"),
    ("whitespace_only", "   \t\n  ",
     "whitespace of several kinds and nothing else"),
    ("whitespace_leading_trailing", "   padded   ",
     "leading and trailing runs are dropped by the pre-tokenizer"),
    ("whitespace_interior", "leading   and\t\tinterior\n\nnewlines",
     "interior runs of tab and newline collapse like spaces"),

    # --- accents, both ways -----------------------------------------------
    ("accent_nfc", CAFE_NFC,
     "precomposed accents (NFC) — the form a keyboard usually produces"),
    ("accent_nfd", CAFE_NFD,
     "the same text decomposed (NFD): must tokenize identically to accent_nfc"),
    ("accent_uppercase", "CAF\u00c9 NA\u00cfVE R\u00c9SUM\u00c9",
     "uppercase accented Latin: lowercase and accent-strip in one pass"),
    ("accent_stacked", "e\u0301\u0308 o\u0327\u0304 stacked",
     "two combining marks on one base letter"),
    ("accent_cyrillic_breve", "\u0419\u043e\u0448\u043a\u0430\u0440-\u041e\u043b\u0430",
     "non-Latin accents: Cyrillic short-i carries a breve"),

    # --- punctuation -------------------------------------------------------
    ("punctuation_run", "!!!???...,,,;;;:::",
     "every punctuation character splits into its own pre-token"),
    ("punctuation_only", "!@#$%^&*()",
     "a string of nothing but punctuation"),
    ("punct_inside_word", "don't can't it's e-mail co-operate",
     "apostrophes and hyphens split the word around them"),
    ("quote_forms", "\u201cSmart quotes\u201d and 'straight' and \u2018curly\u2019",
     "curly vs straight quotes are different codepoints, both punctuation"),
    ("math_symbols", "\u2200x \u2208 \u211d: x\u00b2 \u2265 0 \u27f9 \u221ax \u2208 \u2102",
     "mathematical symbols: punctuation by category, mostly out of vocab"),
    ("currency", "\u20ac100 \u00a350 \u00a51000 \u20b9500 $25",
     "currency signs are symbols, not letters"),

    # --- CJK and friends ---------------------------------------------------
    ("cjk_chinese", "\u4f60\u597d\u4e16\u754c\uff0c\u8fd9\u662f\u4e00\u4e2a\u6d4b\u8bd5\u3002",
     "Chinese: each han character is padded into its own pre-token"),
    ("cjk_japanese",
     "\u3053\u3093\u306b\u3061\u306f\u4e16\u754c\u3002\u65e5\u672c\u8a9e\u306e\u30c6\u30b9\u30c8\u3002",
     "Japanese: kana are NOT in the CJK range, only the kanji are split"),
    ("cjk_korean", "\uc548\ub155\ud558\uc138\uc694 \uc138\uacc4",
     "Hangul syllables are outside handle_chinese_chars' ranges"),
    ("cjk_mixed_latin", "Hello \u4e16\u754c world \u4f60\u597d",
     "Latin and han in one text, no space between script changes"),

    # --- emoji -------------------------------------------------------------
    ("emoji_simple", "I love pizza \U0001f355",
     "one emoji at the end of ordinary text"),
    ("emoji_zwj_family", "family \U0001f468\u200d\U0001f469\u200d\U0001f467\u200d\U0001f466 here",
     "a ZWJ sequence: four people and three zero-width joiners"),
    ("emoji_skin_tone", "wave \U0001f44b\U0001f3fd hello",
     "an emoji plus a skin-tone modifier — two codepoints, one glyph"),
    ("emoji_only", "\U0001f389\U0001f38a\u2728",
     "nothing but emoji"),
    ("zero_width", "zero\u200bwidth\u200cjoiner\u200d",
     "zero-width space, non-joiner and joiner inside words"),

    # --- the caps ----------------------------------------------------------
    ("long_word_99", "a" * 99,
     "just under max_input_chars_per_word (100)"),
    ("long_word_100", "b" * 100,
     "exactly at the cap"),
    ("long_word_101", "c" * 101,
     "one over the cap: the whole word becomes [UNK]"),
    ("long_word_300", "d" * 300,
     "the 300-character word the doc names"),
    ("long_word_300_in_text", "before " + "e" * 300 + " after",
     "an over-cap word between two ordinary ones"),
    ("truncate_512", LONG_EN,
     "far more than 512 tokens: the truncation contract"),
    ("char_cap_gap", "alpha" + " " * 4000 + "omega",
     "over 3072 characters with almost no tokens in them"),

    # --- control characters -------------------------------------------------
    ("control_chars", "bell\x07 vtab\x0b formfeed\x0c text",
     "control characters: clean_text drops them"),
    ("null_byte", "before\x00after",
     "a NUL in the middle of a word"),
    ("replacement_char", "broken \ufffd bytes",
     "U+FFFD, what a bad decode leaves behind"),

    # --- shapes this repo actually hands the librarian -----------------------
    ("numbers_dates", "On 2024-03-15 we spent $1,234.56 (about 3.14%).",
     "numbers, a date and money, all punctuation-split"),
    ("url", "https://example.com/path?q=1&r=2#frag",
     "a URL: every separator is its own pre-token"),
    ("file_path", "/home/rubend/p/talebox/docs/smuni.md",
     "a POSIX path, the shape dacru hands in"),
    ("windows_path", "C:\\Users\\Ruben\\Documents\\file.txt",
     "backslashes, for the other kind of mount"),
    ("proquint", "losab_barub babab_dabab",
     "this repo's IDs: underscores inside a word"),
    ("hyphen_numbers", "COVID-19 GPT-4 Model2Vec potion-base-8M",
     "names with digits and hyphens, the model's own included"),
    ("newline_separated", "line one\nline two\nline three",
     "newlines as separators, the shape a caption block takes"),
    ("tab_separated", "col1\tcol2\tcol3",
     "tabs as separators"),

    # --- literals that look special -------------------------------------------
    ("cls_literal", "[CLS] this is not a special token [SEP]",
     "the special tokens written out: added_tokens still match them"),
    ("unk_literal", "[UNK] [MASK] [PAD]",
     "a literal [UNK] in the text is the [UNK] token, and is dropped"),
    ("cls_lowercase", "[cls] lower [CLS] upper",
     "added tokens match before lowercasing, so only the upper one matches"),
    ("special_midword", "x[SEP]y and [MASK]ed",
     "added tokens are not single_word: they split a word around them"),
    ("hash_prefix_literal", "##ing ## hash",
     "the continuation prefix in the raw text cannot be spoofed"),

    # --- scripts the vocab does not cover --------------------------------------
    ("rare_script_only", "\u13e3\u13b3\u13a9",
     "Cherokee alone: every word is [UNK], so this is the zero vector"),
    ("rare_script_mixed", "hello \u13e3\u13b3\u13a9 world",
     "one out-of-vocab word among covered ones"),
    ("mixed_scripts",
     "Hello \u041f\u0440\u0438\u0432\u0435\u0442 \u0645\u0631\u062d\u0628\u0627 "
     "\u05e9\u05dc\u05d5\u05dd \u3053\u3093\u306b\u3061\u306f",
     "five scripts, one line, right-to-left included"),
]

# ids must be unique — they are the fixture's keys
assert len(set(i for i, _t, _n in CORPUS)) == len(CORPUS)


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: goldens.py <hf dir>")
    HF = sys.argv[1]
    import tokenizers
    versions = {
        "model2vec": model2vec.__version__,
        "tokenizers": tokenizers.__version__,
        "numpy": np.__version__,
        "python": "%d.%d.%d" % sys.version_info[:3],
    }
    print("versions:", versions)

    model = StaticModel.from_pretrained(HF)
    tok = model.tokenizer
    print("dim:", model.dim, "rows:", model.embedding.shape,
          "dtype:", model.embedding_dtype)
    print("normalize:", model.normalize, "unk_token_id:", model.unk_token_id)
    print("weights (vocab quantization):", model.weights,
          "token_mapping:", model.token_mapping)
    print("median_token_length:", model.median_token_length,
          "-> char pre-truncation at", MAX_LENGTH * model.median_token_length)
    char_cap = MAX_LENGTH * model.median_token_length

    texts = [t for _i, t, _n in CORPUS]
    ids_ref = model.tokenize(texts, max_length=MAX_LENGTH)
    # One text at a time, deliberately. The reference stacks a batch through
    # `np.zeros(dim)` (float64) for any text with no tokens, which promotes
    # the whole batch's normalize to float64 and moves every other row by
    # ~1.5e-8. Per-text is the answer that doesn't depend on its neighbours.
    embs = np.stack([
        model.encode([t], max_length=MAX_LENGTH, use_multiprocessing=False)[0]
        .astype(np.float32)
        for t in texts
    ])
    assert embs.shape == (len(texts), model.dim), embs.shape

    # and a bare string agrees with its one-element list
    for k in (0, 5, 20, len(texts) - 1):
        one = model.encode(texts[k], max_length=MAX_LENGTH).astype(np.float32)
        assert np.array_equal(one, embs[k]), "the single-string path moved %d" % k

    # the committed f16 weights, decoded — how much headroom the gate has
    w16 = np.fromfile(os.path.join(MODEL_DIR, "weights.f16le"), dtype="<f2")
    w16 = w16.reshape(model.embedding.shape).astype(np.float32)

    unk = model.unk_token_id
    entries, tokens_out, embs_out = [], [], []
    min_headroom, worst_headroom = 2.0, None
    n_char_capped, n_truncated, n_unk_dropped, n_zero = 0, 0, 0, 0

    for k, (fid, text, note) in enumerate(CORPUS):
        # the tokenizer alone, over the whole text — seam 2's gate
        enc = tok.encode(text, add_special_tokens=False)
        ids_raw, toks_raw = list(enc.ids), list(enc.tokens)

        # what the reference actually feeds the lookup — seam 3's gate
        ids = list(ids_ref[k])

        # the reference truncates the *string* before tokenizing
        capped = text[:char_cap]
        ids_capped = list(tok.encode(capped, add_special_tokens=False).ids)
        char_capped = ids_capped != ids_raw
        n_char_capped += char_capped
        kept = [i for i in ids_capped if i != unk]
        assert ids == kept[:MAX_LENGTH], (fid, "our model of tokenize() is wrong")
        dropped = len(ids_capped) - len(kept)
        n_unk_dropped += dropped > 0
        truncated = len(kept) > MAX_LENGTH
        n_truncated += truncated
        n_zero += len(ids) == 0
        # skipping the char cap would give this — does this fixture catch it?
        naive = [i for i in ids_raw if i != unk][:MAX_LENGTH]
        catches_char_cap = naive != ids

        emb = embs[k].astype(np.float32)
        if len(ids):
            ours = w16[ids].mean(axis=0)
            n = np.linalg.norm(ours) + 1e-32
            ours = ours / n
            a, b = emb.astype(np.float64), ours.astype(np.float64)
            cos = float(a.dot(b) / (np.linalg.norm(a) * np.linalg.norm(b)))
        else:
            assert not emb.any(), (fid, "an empty id list must be the zero vector")
            cos = 1.0
        if cos < min_headroom:
            min_headroom, worst_headroom = cos, fid

        entries.append({
            "id": fid,
            "text": text,
            "note": note,
            "chars": len(text),
            "char_truncated": char_capped,
            "catches_char_cap": catches_char_cap,
            "unk_dropped": dropped,
            "token_truncated": truncated,
            "tokens": len(ids),
            "zero_vector": len(ids) == 0,
        })
        tokens_out.append({
            "id": fid,
            "ids_raw": ids_raw,
            "tokens_raw": toks_raw,
            "ids": ids,
        })
        embs_out.append({"id": fid, "embedding": [float(v) for v in emb]})

    hdr = {
        "model": "minishlab/potion-base-8M",
        "revision": "bf8b056651a2c21b8d2565580b8569da283cab23",
        "identity": "potion-base-8M-f16",
        "produced_by": "model2vec (the Python reference), method (a)",
        "versions": versions,
        "command": "python goldens.py <hf dir>",
        "max_length": MAX_LENGTH,
        "median_token_length": int(model.median_token_length),
        "char_pre_truncation": int(char_cap),
        "add_special_tokens": False,
        "unk_token_id": int(unk),
        "unk_dropped_before_mean": True,
        "normalize": bool(model.normalize),
        "per_token_weights": model.weights is None and "none" or "present",
        "rule": "the reference wins; if smuni disagrees with a golden, smuni is wrong",
    }

    os.makedirs(FIX, exist_ok=True)
    write(os.path.join(FIX, "corpus.json"), {"header": hdr, "texts": entries})
    write(os.path.join(FIX, "tokens.json"), {"header": hdr, "tokens": tokens_out})
    write(os.path.join(FIX, "embeddings.json"),
          {"header": hdr, "dims": int(model.dim), "embeddings": embs_out})

    print("fixtures: %d texts" % len(CORPUS))
    print("  char-pre-truncated: %d, token-truncated: %d, unk-dropped: %d, zero vectors: %d"
          % (n_char_capped, n_truncated, n_unk_dropped, n_zero))
    print("  f16 headroom: min cosine %.9f (%s)" % (min_headroom, worst_headroom))
    for name in ("corpus.json", "tokens.json", "embeddings.json"):
        p = os.path.join(FIX, name)
        h = hashlib.sha256(open(p, "rb").read()).hexdigest()
        print("  %-16s %8d bytes  sha256 %s" % (name, os.path.getsize(p), h))

    # --- the diagnostics the report needs --------------------------------
    print("\n--- normalization the doc would get wrong ---")
    nfc = unicodedata.normalize("NFC", "café")
    nfd = unicodedata.normalize("NFD", "café")
    print("NFC café ->", tok.encode(nfc, add_special_tokens=False).tokens)
    print("NFD café ->", tok.encode(nfd, add_special_tokens=False).tokens)
    print("accents stripped:",
          tok.encode(nfc, add_special_tokens=False).tokens
          == tok.encode("cafe", add_special_tokens=False).tokens)
    for probe in ("[UNK]", "\U0001f355", "\U0001f44b\U0001f3fd", "你好",
                  "ᏣᎳᎩ", "d" * 300, "\x00", "​"):
        e = tok.encode(probe, add_special_tokens=False)
        print("%-14r -> ids %s tokens %s" % (probe[:14], e.ids[:12], e.tokens[:12]))


def write(path, obj):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(obj, f, ensure_ascii=False, indent=1, sort_keys=False)
        f.write("\n")


if __name__ == "__main__":
    main()
