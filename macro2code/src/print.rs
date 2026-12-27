//! Tokens to source text in which a token that came from line `n` of the source is on line `n`,
//! so that panics and compiler errors name the line to edit.
use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};
use std::collections::HashMap;

struct Word {
    text: String,
    line: usize,
    /// No space may follow.
    joint: bool,
    /// A name or literal, which a compiler error or panic can be about.
    name: bool,
}

fn flatten(stream: TokenStream, words: &mut Vec<Word>) {
    for token in stream {
        let line = token.span().start().line;
        match token {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("", ""),
                };
                let close_line = group.span_close().start().line;
                words.push(Word {
                    text: open.to_owned(),
                    line,
                    joint: false,
                    name: false,
                });
                flatten(group.stream(), words);
                words.push(Word {
                    text: close.to_owned(),
                    line: close_line,
                    joint: false,
                    name: false,
                });
            }
            TokenTree::Punct(punct) => words.push(Word {
                text: punct.as_char().to_string(),
                line,
                joint: punct.spacing() == Spacing::Joint,
                name: false,
            }),
            token => words.push(Word {
                text: token.to_string(),
                line,
                joint: false,
                name: true,
            }),
        }
    }
}

/// The words that decide line breaks: names and literals the human wrote at that line, in a longest
/// run whose lines never go back. Macros reuse the spans of the last tokens on code they put first,
/// which must not push the human's code off its lines.
fn in_order(words: &[Word], written: &[Word]) -> Vec<bool> {
    let mut left: HashMap<(usize, &str), usize> = HashMap::new();
    for word in written.iter().filter(|w| w.name) {
        *left.entry((word.line, &word.text)).or_default() += 1;
    }
    let mut tails: Vec<usize> = Vec::new();
    let mut previous = vec![None; words.len()];
    for (at, word) in words.iter().enumerate() {
        match left.get_mut(&(word.line, word.text.as_str())) {
            Some(count) if word.name && *count > 0 => *count -= 1,
            _ => continue,
        }
        let length = tails.partition_point(|&tail| words[tail].line <= word.line);
        previous[at] = length.checked_sub(1).map(|shorter| tails[shorter]);
        if length == tails.len() {
            tails.push(at);
        } else {
            tails[length] = at;
        }
    }
    let mut chosen = vec![false; words.len()];
    let mut next = tails.last().copied();
    while let Some(at) = next {
        chosen[at] = true;
        next = previous[at];
    }
    chosen
}

/// Append to `text`, whose last line is line `line`, what a macro wrote from `input`.
pub fn append(stream: TokenStream, input: TokenStream, text: &mut String, line: &mut usize) {
    let (mut words, mut written) = (Vec::new(), Vec::new());
    flatten(stream, &mut words);
    flatten(input, &mut written);
    let chosen = in_order(&words, &written);
    let mut joint = false;
    for (word, chosen) in words.iter().zip(chosen) {
        if chosen && word.line > *line {
            text.extend(std::iter::repeat_n('\n', word.line - *line));
            *line = word.line;
        } else if !joint {
            text.push(' ');
        }
        text.push_str(&word.text);
        *line += word.text.matches('\n').count();
        joint = word.joint;
    }
}
