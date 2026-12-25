// SPDX-License-Identifier: AGPL-3.0-only
import { normalize } from './model.ts';

type Predicate = (text: string) => boolean;
type Pattern = { test?: Predicate; literal?: string };

export function parseQuery(text: string) {
  const wanted: string[] = [],
    excluded: string[] = [];
  for (const part of normalize(text).match(/-?"[^"]+"|\S+/g) ?? []) {
    const negative = part.startsWith('-') && part.length > 1;
    const term = (negative ? part.slice(1) : part).replace(/^"|"$/g, '');
    if (term) (negative ? excluded : wanted).push(term);
  }
  return { wanted, excluded };
}

function simple(text: string): Pattern {
  const { wanted, excluded } = parseQuery(text);
  if (!wanted.length && !excluded.length) return {};
  if (wanted.length === 1 && !excluded.length) {
    const literal = wanted[0];
    return { literal, test: (value) => value.includes(literal) };
  }
  return {
    test: (value) => {
      for (const term of wanted) if (!value.includes(term)) return false;
      for (const term of excluded) if (value.includes(term)) return false;
      return true;
    },
  };
}

type Token = { kind: 'term'; value: string } | { kind: '(' | ')' | 'or' | '-' };
function tokensOf(input: string) {
  const tokens: Token[] = [];
  let i = 0;
  while (i < input.length) {
    if (tokens.length >= 256) return null;
    const char = input[i];
    if (/\s/.test(char)) {
      i++;
      continue;
    }
    if (char === '(' || char === ')' || char === '-') {
      tokens.push({ kind: char });
      i++;
      continue;
    }
    if (input.startsWith('||', i)) {
      tokens.push({ kind: 'or' });
      i += 2;
      continue;
    }
    if (char === '"') {
      const end = input.indexOf('"', i + 1);
      if (end === -1) return null;
      if (end > i + 1) tokens.push({ kind: 'term', value: input.slice(i + 1, end) });
      i = end + 1;
      continue;
    }
    const start = i++;
    while (i < input.length && !/[\s()"]/.test(input[i]) && !input.startsWith('||', i)) i++;
    const value = input.slice(start, i);
    tokens.push(value === 'or' ? { kind: 'or' } : { kind: 'term', value });
  }
  return tokens;
}

// Build one short-circuit predicate per query. Never expand grouped ORs into
// a product of all possible alternatives, even when pasted text is malformed.
function expression(tokens: Token[]): Predicate | undefined {
  let i = 0;
  function group(depth: number): Predicate | undefined {
    if (depth > 24) return;
    const alternatives: Predicate[] = [];
    let conjunction: Predicate[] = [];
    const finish = () => {
      const parts = conjunction;
      if (!parts.length) return false;
      alternatives.push(
        parts.length === 1
          ? parts[0]
          : (text) => {
              for (const part of parts) if (!part(text)) return false;
              return true;
            },
      );
      conjunction = [];
      return true;
    };
    while (i < tokens.length && tokens[i].kind !== ')') {
      let current = tokens[i++];
      if (current.kind === 'or') {
        if (!finish()) return;
        continue;
      }
      const negate = current.kind === '-';
      if (negate) current = tokens[i++];
      if (!current) return;
      let test: Predicate;
      if (current.kind === '(') {
        const nested = group(depth + 1);
        if (!nested || tokens[i++]?.kind !== ')') return;
        test = nested;
      } else if (current.kind === 'term') {
        const word = current.value;
        test = (text) => text.includes(word);
      } else return;
      conjunction.push(negate ? (text) => !test(text) : test);
    }
    if (!finish()) return;
    return alternatives.length === 1
      ? alternatives[0]
      : (text) => {
          for (const alternative of alternatives) if (alternative(text)) return true;
          return false;
        };
  }
  const test = group(0);
  return i === tokens.length ? test : undefined;
}
export function compileQuery(input: string): Pattern {
  if (!input) return {};
  const text = normalize(input);
  if (!/[()]|\|\||(?:^|\s)or(?:$|\s)/.test(text)) return simple(text);
  const tokens = tokensOf(text);
  const test = tokens && expression(tokens);
  return test ? { test } : simple(text);
}
