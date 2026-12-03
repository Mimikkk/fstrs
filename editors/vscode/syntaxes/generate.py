"""Generates fstrs.injection.json (the VS Code/Cursor grammar). Run: python generate.py fstrs.injection.json"""

import json
import sys

SPEC = r"(?:[^{}](?=[<^>]))?[<^>]?[+-]?#?(?:0(?!\$))?(?:\d+\$?|[A-Za-z_]\w*\$)?(?:\.(?:\*|\d+\$?|[A-Za-z_]\w*\$))?(?:\?|[xX]\?|[A-Za-z_]\w*)?"
SIMPLE = "f|format|print|println|eprint|eprintln|format_args|panic|unreachable|todo|unimplemented"
PREFIXED = "write|writeln|assert|debug_assert|assert_eq|assert_ne|debug_assert_eq|debug_assert_ne"
HEAD = r"(?:\b(fstrs)(::))?\b(" + SIMPLE + r")(!)\s*([(\[{])\s*"
QUOTE = "string.quoted.double.rust punctuation.definition.string.rust"

head_captures = {
    "1": {"name": "entity.name.namespace.rust"},
    "2": {"name": "keyword.operator.namespace.rust"},
    "3": {"name": "entity.name.function.macro.rust"},
    "4": {"name": "entity.name.function.macro.rust"},
    "5": {"name": "punctuation.brackets.round.rust"},
}


def format_string(flavor, begin, begin_captures, hashes_group=None):
    """A format string region. flavor: 'cooked' ("...") or 'raw' (r#"..."#)."""
    if flavor == "cooked":
        end, end_captures = '(")', {"1": {"name": QUOTE}}
        text = r'[^{}"\\]+'
        escapes = [{"include": "source.rust#escapes"}]
    else:
        end = '(")(\\' + str(hashes_group) + ")"
        end_captures = {"1": {"name": QUOTE}, "2": {"name": "string.quoted.double.rust punctuation.definition.string.raw.rust"}}
        text = r'[^{}"]+|"'
        escapes = []
    return {
        "name": "meta.fstrs.format-string.rust",
        "begin": begin,
        "beginCaptures": begin_captures,
        "end": end,
        "endCaptures": end_captures,
        "patterns": [
            {"name": "constant.character.escape.rust", "match": r"\{\{|\}\}"},
            *escapes,
            {"include": f"#placeholder-{flavor}"},
            {"name": "string.quoted.double.rust", "match": text},
        ],
    }


def placeholder(flavor):
    # Stop at the end of the string even if the placeholder is unterminated.
    bail = r'|(?=(?<!\\)")' if flavor == "cooked" else r'|(?="#*\s*[,)\]}])'
    return {
        "name": "meta.interpolation.rust",
        "begin": r"\{",
        "beginCaptures": {"0": {"name": "punctuation.definition.interpolation.rust"}},
        "end": r"(?:(?<!:)(:)(?!:)(" + SPEC + r"))?(\})" + bail,
        "endCaptures": {
            "1": {"name": "constant.other.placeholder.rust"},
            "2": {"name": "constant.other.placeholder.rust"},
            "3": {"name": "punctuation.definition.interpolation.rust"},
        },
        "patterns": [{"include": f"#expr-{flavor}"}],
    }


def expr(flavor):
    if flavor == "cooked":
        # Inside a "..." format string, nested strings are written \"...\".
        string = {"name": "string.quoted.double.rust", "begin": r'\\"', "end": r'\\"', "patterns": [{"match": r"\\\\[^\"]"}]}
    else:
        string = {"name": "string.quoted.double.rust", "begin": '"', "end": '"', "patterns": [{"include": "source.rust#escapes"}]}

    def nested(open_, close, scope):
        return {
            "begin": open_,
            "end": close,
            "beginCaptures": {"0": {"name": scope}},
            "endCaptures": {"0": {"name": scope}},
            "patterns": [{"include": f"#expr-{flavor}"}],
        }

    return {
        "patterns": [
            string,
            {"name": "string.quoted.single.char.rust", "match": r"'(?:\\.|[^\\'])'"},
            nested(r"\(", r"\)", "punctuation.brackets.round.rust"),
            nested(r"\[", r"\]", "punctuation.brackets.square.rust"),
            nested(r"\{", r"\}", "punctuation.brackets.curly.rust"),
            {
                "match": r"\b(?:r#)?([A-Za-z_][A-Za-z0-9_]*)(?=\s*(?:\(|::<))",
                "captures": {"1": {"name": "entity.name.function.rust"}},
            },
            {"include": "source.rust#lvariables"},
            {"include": "source.rust#constants"},
            {"include": "source.rust#gtypes"},
            {"include": "source.rust#types"},
            {"include": "source.rust#keywords"},
            {"include": "source.rust#lifetimes"},
            {"include": "source.rust#macros"},
            {"include": "source.rust#namespaces"},
            {"include": "source.rust#punctuation"},
            {"include": "source.rust#variables"},
        ]
    }


comma = {"name": "punctuation.comma.rust"}
string_part = {"name": "string.quoted.double.rust"}
prefixed_call = {
    "begin": r"\b(" + PREFIXED + r")(!)\s*(\()",
    "beginCaptures": {
        "1": {"name": "entity.name.function.macro.rust"},
        "2": {"name": "entity.name.function.macro.rust"},
        "3": {"name": "punctuation.brackets.round.rust"},
    },
    "end": r"\)",
    "endCaptures": {"0": {"name": "punctuation.brackets.round.rust"}},
    "patterns": [
        format_string("cooked", r'(,)\s*(")', {"1": comma, "2": {"name": QUOTE}}),
        format_string("raw", r'(,)\s*(r)(#*)(")', {"1": comma, "2": string_part, "3": string_part, "4": string_part}, hashes_group=3),
        {"begin": r"\(", "end": r"\)", "patterns": [{"include": "source.rust"}]},
        {"begin": r"\[", "end": r"\]", "patterns": [{"include": "source.rust"}]},
        {"include": "source.rust"},
    ],
}

grammar = {
    "scopeName": "fstrs.injection",
    "injectionSelector": "L:source.rust -string -comment -meta.fstrs",
    "patterns": [
        format_string("cooked", HEAD + '(")', {**head_captures, "6": {"name": QUOTE}}),
        format_string(
            "raw",
            HEAD + '(r)(#*)(")',
            {**head_captures, "6": string_part, "7": string_part, "8": string_part},
            hashes_group=7,
        ),
        prefixed_call,
    ],
    "repository": {
        "placeholder-cooked": placeholder("cooked"),
        "placeholder-raw": placeholder("raw"),
        "expr-cooked": expr("cooked"),
        "expr-raw": expr("raw"),
    },
}

with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as f:
    json.dump(grammar, f, indent=2)
    f.write("\n")
