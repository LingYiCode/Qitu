// SPDX-License-Identifier: AGPL-3.0-only
//! Match the web search grammar. Invalid groups are literal input, so typing
//! an opening parenthesis never disables filtering or runs an unchecked regex.
use super::query::normalize;

pub(super) enum Expression {
    Word(String),
    Not(Box<Self>),
    All(Vec<Self>),
    Any(Vec<Self>),
}

impl Expression {
    pub fn compile(text: &str) -> Option<Self> {
        let text = normalize(text);
        if (text.contains(['(', ')'])
            || text.contains("||")
            || text.split_whitespace().any(|w| w == "or"))
            && let Some(mut tokens) = tokens(&text)
            && let Some(test) = group(&mut tokens, 0)
            && tokens.is_empty()
        {
            return Some(test);
        }
        let mut rest = text.as_str();
        let mut terms = Vec::new();
        while !rest.is_empty() {
            let neg = rest.starts_with('-')
                && rest[1..].chars().next().is_some_and(|c| !c.is_whitespace());
            let input = if neg { &rest[1..] } else { rest };
            let end = input
                .strip_prefix('"')
                .and_then(|s| s.find('"'))
                .filter(|&n| n > 0)
                .map(|n| n + 2)
                .unwrap_or_else(|| input.find(char::is_whitespace).unwrap_or(input.len()));
            let word = input[..end].trim_matches('"');
            if !word.is_empty() {
                terms.push(Self::Word(word.into()).negate(neg));
            }
            rest = input[end..].trim_start();
        }
        Self::join(terms, true)
    }
    fn negate(self, negative: bool) -> Self {
        if negative {
            Self::Not(Box::new(self))
        } else {
            self
        }
    }
    fn join(mut parts: Vec<Self>, all: bool) -> Option<Self> {
        if parts.len() < 2 {
            parts.pop()
        } else if all {
            Some(Self::All(parts))
        } else {
            Some(Self::Any(parts))
        }
    }
    pub fn matches(&self, text: &str) -> bool {
        match self {
            Self::Word(word) => text.contains(word),
            Self::Not(test) => !test.matches(text),
            Self::All(parts) => parts.iter().all(|test| test.matches(text)),
            Self::Any(parts) => parts.iter().any(|test| test.matches(text)),
        }
    }
}

#[derive(PartialEq)]
enum Token<'a> {
    Word(&'a str),
    Or,
    Not,
    Open,
    Close,
}
fn tokens(mut input: &str) -> Option<Vec<Token<'_>>> {
    let mut result = Vec::new();
    while !input.is_empty() {
        if result.len() >= 256 {
            return None;
        }
        let token = match input.as_bytes()[0] {
            b'(' => {
                input = &input[1..];
                Token::Open
            }
            b')' => {
                input = &input[1..];
                Token::Close
            }
            b'-' => {
                input = &input[1..];
                Token::Not
            }
            b'|' if input.starts_with("||") => {
                input = &input[2..];
                Token::Or
            }
            b'"' => {
                let (word, rest) = input[1..].split_once('"')?;
                input = rest.trim_start();
                if word.is_empty() {
                    continue;
                }
                Token::Word(word)
            }
            _ => {
                let end = input
                    .char_indices()
                    .find(|(i, c)| {
                        c.is_whitespace()
                            || matches!(c, '(' | ')' | '"')
                            || input[*i..].starts_with("||")
                    })
                    .map_or(input.len(), |(i, _)| i);
                let (word, rest) = input.split_at(end);
                input = rest;
                if word == "or" {
                    Token::Or
                } else {
                    Token::Word(word)
                }
            }
        };
        result.push(token);
        input = input.trim_start();
    }
    result.reverse();
    Some(result)
}

fn group(tokens: &mut Vec<Token<'_>>, depth: u8) -> Option<Expression> {
    if depth > 24 {
        return None;
    }
    let mut alternatives = Vec::new();
    let mut parts = Vec::new();
    while !matches!(tokens.last(), None | Some(Token::Close)) {
        let mut token = tokens.pop()?;
        if token == Token::Or {
            alternatives.push(Expression::join(std::mem::take(&mut parts), true)?);
            continue;
        }
        let negative = token == Token::Not;
        if negative {
            token = tokens.pop()?
        }
        let part = match token {
            Token::Word(word) => Expression::Word(word.to_owned()),
            Token::Open => {
                let nested = group(tokens, depth + 1)?;
                if tokens.pop() != Some(Token::Close) {
                    return None;
                }
                nested
            }
            _ => return None,
        };
        parts.push(part.negate(negative));
    }
    alternatives.push(Expression::join(parts, true)?);
    Expression::join(alternatives, false)
}

#[test]
fn groups_phrases_and_partial_queries() {
    let test = |q: &str, s: &str| Expression::compile(q).unwrap().matches(s);
    assert!(test("(山谷 OR 森林) -海报", "森林 写生"));
    assert!(!test("(山谷 OR 森林) -海报", "山谷\n海报"));
    assert!(test("ＡＢ || (\"北 方\" -(云 OR 海))", "北 方 风景"));
    assert!(!test("a || (\"北 方\" -(云 OR 海))", "北 方 云"));
    assert!(test("\"blue sky\" -\"low res\"", "blue sky"));
    assert!(!test("\"blue sky\" -\"low res\"", "sky blue"));
    assert!(test("a OR", "a or"));
    assert!(test("(abc", "(abc"));
    assert!(!test(&"(".repeat(10_000), "abc"));
    assert!(!test(&"a or ".repeat(500), "a"));
    assert!(Expression::compile("").is_none());
}
