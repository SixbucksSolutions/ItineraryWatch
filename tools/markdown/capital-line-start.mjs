// A custom markdownlint rule: a line a human reads starts with a capital (AGENTS.md, "Writing";
// Terry's standing order of 2026-08-06; D69).
//
// RFC 2119 keywords; the capitals are load-bearing.
//
// What it checks. It MUST report the start of each of these when it begins with a lowercase letter:
//
// - A paragraph, which includes the first line of a list item and of a quotation;
// - A heading, ATX or Setext;
// - A table cell, in the header row and the body.
//
// The lines that continue a wrapped paragraph are not checked: a sentence wrapped at 100
// columns starts its next line mid-sentence, and a capital there would be wrong. Fenced and
// indented code, HTML and link reference definitions are not prose and are not checked.
//
// The carve-outs, from the table in the global instructions' "A line a human reads starts
// with a capital", where changing the case would change the meaning. A start is left alone when
//
// - It is not a letter: a digit, a quotation mark, a symbol, or the start of a code span, an
//   image, an autolink or inline HTML (an identifier, a flag or a path in code is how a document
//   writes one, so the code span is the carve-out for them);
// - Its first word is an identifier or a path written without code formatting: it holds a digit,
//   a slash, an underscore, a colon, an equals sign or a dot inside the word, or a capital after
//   its first letter (camelCase, `iPhone`). A hyphen is not enough: "read-only" and "well-known"
//   are ordinary words, so an identifier such as `x-amz-date` MUST be written as a code span;
// - Its first word is listed in the rule's `allowedWords` option, for a name that is lowercase
//   by its own spelling.
//
// "e.g." and "i.e." are not identifiers, since the dot rule would otherwise let them through.
// A phrase that opens with either MUST be reworded.
//
// A finding carries a fix, the capital letter, for `markdownlint-cli2 --fix`.

const names = ["IW001", "capital-line-start"];

// Opening punctuation that is skipped to reach the first word: emphasis, the bracket of a link's
// text, a parenthesis and quotation marks.
const OPENERS = /^(?:[*_~]+|\[(?!\^)|\(|["'‘“])+/u;
const LOWERCASE = /^\p{Ll}/u;
const SOURCE_LIKE_WORDS = /^(?:e\.g\.|i\.e\.)/iu;

/**
 * Whether a lowercase first word is an identifier, a flag or a path.
 * @param {string} word The first word, up to its first whitespace.
 * @param {Set<string>} allowed The words the configuration allows.
 * @returns {boolean} Whether it is.
 */
function looksLikeIdentifier(word, allowed) {
  // Trailing punctuation is not part of the word.
  // A possessive is not part of the name either: "agentspace's" is the word "agentspace".
  const bare = word.replace(/[*_~\]),.;:!?"'’”]+$/u, "").replace(/['’]s$/u, "");
  if (allowed.has(bare)) {
    return true;
  }
  if (SOURCE_LIKE_WORDS.test(word)) {
    return false;
  }
  return (
    /\d/u.test(bare) ||
    /[/\\_@=:<>{}[\]()#~]/u.test(bare) ||
    /\p{L}\.\p{L}/u.test(bare) ||
    /\p{Lu}/u.test(bare)
  );
}

/**
 * Tells the position of the problem in a block's text, or null when it is fine.
 * @param {string} text The block's text.
 * @param {Set<string>} allowed The words the configuration allows.
 * @returns {{offset: number, letter: string, word: string} | null} The finding.
 */
export function findLowercaseStart(text, allowed = new Set()) {
  const opened = text.match(OPENERS);
  const offset = opened ? opened[0].length : 0;
  const rest = text.slice(offset);
  if (!LOWERCASE.test(rest)) {
    return null;
  }
  const raw = rest.match(/^\S+/u)[0];
  if (looksLikeIdentifier(raw, allowed)) {
    return null;
  }
  // Closing markup and punctuation are not part of the word shown.
  const word = raw.replace(/[*_~\]),.;:!?"'’”]+$/u, "");
  return { offset, letter: rest[0], word };
}

/**
 * The tokens of the given types, anywhere in the tree.
 * @param {object[]} tokens The tokens.
 * @param {Set<string>} types The wanted types.
 * @param {object[]} found The tokens found so far.
 * @returns {object[]} The found tokens.
 */
function collect(tokens, types, found = []) {
  for (const token of tokens) {
    if (types.has(token.type)) {
      found.push(token);
    } else {
      collect(token.children, types, found);
    }
  }
  return found;
}

const BLOCKS = new Set(["paragraph", "atxHeadingText", "setextHeadingText", "tableContent"]);

export default {
  names,
  description: "A line a human reads starts with a capital",
  tags: ["capitalization", "writing"],
  parser: "micromark",
  function(params, onError) {
    const allowed = new Set(params.config?.allowedWords ?? []);
    // `tableContent` also fills the delimiter row's cells, which hold only dashes and colons, so
    // they never start with a lowercase letter. A table cell inside a paragraph cannot occur.
    for (const block of collect(params.parsers.micromark.tokens, BLOCKS)) {
      const found = findLowercaseStart(block.text, allowed);
      if (found) {
        const column = block.startColumn + found.offset;
        onError({
          lineNumber: block.startLine,
          detail: `Starts with "${found.word.slice(0, 20)}" in lowercase`,
          context: params.lines[block.startLine - 1].trim().slice(0, 40),
          range: [column, found.word.length],
          fixInfo: {
            lineNumber: block.startLine,
            editColumn: column,
            deleteCount: 1,
            insertText: found.letter.toLocaleUpperCase("en"),
          },
        });
      }
    }
  },
};
