//! What must never go wrong, proven by Verus: `verus --crate-type=lib src/proven.rs`.
//!
//! Written in Verus, so that what is proven is the code that runs.
//!
//! Promises:
//! - [`decide`]: generating keeps every line of yours, in order, and the kind of line ends; only
//!   files that carry this tool's header are overwritten or deleted; a file counts as up to date
//!   exactly when it is
//! - [`strip`]: removes pairs of a gate line and an `include!("*.m2c");` line and nothing else. Every
//!   such pair counts as this tool's, even one in a string or comment
//! - [`lay_out`]: every token a macro wrote is printed whole and in order, and a space separates two
//!   tokens exactly when the macro did not join them
//!
//! Not covered: reading and writing files, parsing (`syn`), what is marked, running macros, `adopt`,
//! and the check inside generated files that their source is unchanged.
//!
//! Texts are bytes. The wording it looks for comes from the caller, in [`Wording`].
#[cfg(any(macro2code, verus_keep_ghost))]
use vstd::prelude::*;

#[cfg(any(macro2code, verus_keep_ghost))]
verus! {

pub struct Wording<'a> {
    /// The whole line above an `include!`, without indentation.
    pub gate: &'a [u8],
    /// An `include!` line up to the file name, and after it.
    pub open: &'a [u8],
    pub close: &'a [u8],
    /// How every generated file starts.
    pub header: &'a [u8],
}

#[derive(Clone, Copy)]
pub enum Kind {
    /// Written by a human; gets `include!` lines.
    Source,
    /// Written by a human; `adopt` puts marks in it.
    Adopted,
    Generated,
}

pub enum Action {
    Keep,
    /// The exact bytes to write.
    Write(Vec<u8>),
    Delete,
    /// Writing would lose something a human wrote.
    Refuse,
}

pub open spec fn is_blank(b: u8) -> bool {
    b == 32 || b == 9 || b == 10 || b == 13
}

/// Without the `\r` of each `\r\n`.
pub open spec fn unix(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        s
    } else if s.len() >= 2 && s[0] == 13 && s[1] == 10 {
        unix(s.skip(1))
    } else {
        seq![s[0]] + unix(s.skip(1))
    }
}

/// With `\r` before each `\n`.
pub open spec fn dos(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        s
    } else if s[0] == 10 {
        seq![13u8, 10u8] + dos(s.skip(1))
    } else {
        seq![s[0]] + dos(s.skip(1))
    }
}

/// Length of the first line with its `\n`.
pub open spec fn line_len(s: Seq<u8>) -> nat
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else if s[0] == 10 {
        1
    } else {
        1 + line_len(s.skip(1))
    }
}

/// `line` is `middle` with only blanks around it.
pub open spec fn holds_only(line: Seq<u8>, from: int, to: int) -> bool {
    &&& 0 <= from <= to <= line.len()
    &&& forall|i: int| 0 <= i < from ==> is_blank(#[trigger] line[i])
    &&& forall|i: int| to <= i < line.len() ==> is_blank(#[trigger] line[i])
    &&& from < to ==> !is_blank(line[from]) && !is_blank(line[to - 1])
}

pub open spec fn is_gate(w: Wording, line: Seq<u8>) -> bool {
    exists|from: int, to: int| #[trigger] holds_only(line, from, to) && line.subrange(from, to) == w.gate@
}

/// `text` is `open`, a name without quotes, `close`.
pub open spec fn includes(w: Wording, text: Seq<u8>) -> bool {
    &&& text.len() >= w.open@.len() + w.close@.len()
    &&& w.open@ == text.take(w.open@.len() as int)
    &&& w.close@ == text.skip(text.len() - w.close@.len())
    &&& forall|i: int| w.open@.len() <= i < text.len() - w.close@.len() ==> #[trigger] text[i] != 34
}

pub open spec fn is_include(w: Wording, line: Seq<u8>) -> bool {
    exists|from: int, to: int| #[trigger] holds_only(line, from, to) && includes(w, line.subrange(from, to))
}

/// What the human wrote: all lines but each gate line directly followed by an `include!` line.
pub open spec fn human(w: Wording, s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
    when true
    via human_decreases
{
    if s.len() == 0 {
        s
    } else {
        let first = line_len(s) as int;
        let rest = s.skip(first);
        let second = line_len(rest) as int;
        if is_gate(w, s.take(first)) && is_include(w, rest.take(second)) {
            human(w, rest.skip(second))
        } else {
            s.take(first) + human(w, rest)
        }
    }
}

#[via_fn]
proof fn human_decreases(w: Wording, s: Seq<u8>) {
    if s.len() > 0 {
        line_len_fits(s);
        line_len_fits(s.skip(line_len(s) as int));
    }
}

proof fn line_len_fits(s: Seq<u8>)
    ensures
        line_len(s) <= s.len(),
        s.len() > 0 ==> line_len(s) > 0,
    decreases s.len(),
{
    if s.len() > 0 && s[0] != 10 {
        line_len_fits(s.skip(1));
    }
}

pub open spec fn starts(s: Seq<u8>, prefix: Seq<u8>) -> bool {
    prefix.len() <= s.len() && s.take(prefix.len() as int) == prefix
}

pub open spec fn same(old: Option<&[u8]>, new: Option<&[u8]>) -> bool {
    match (old, new) {
        (None, None) => true,
        (Some(old), Some(new)) => unix(old@) == unix(new@),
        _ => false,
    }
}

/// Whether replacing `old` by `new`, or deleting it, loses nothing a human wrote.
pub open spec fn safe(w: Wording, kind: Kind, old: Option<&[u8]>, new: Option<&[u8]>) -> bool {
    match kind {
        Kind::Generated => old is Some ==> starts(old->0@, w.header@),
        Kind::Source => old is Some && new is Some && human(w, unix(old->0@)) == human(w, unix(new->0@)),
        Kind::Adopted => old is Some && new is Some,
    }
}

fn blank(b: u8) -> (r: bool)
    ensures
        r == is_blank(b),
{
    b == 32 || b == 9 || b == 10 || b == 13
}

fn equal(a: &[u8], b: &[u8]) -> (r: bool)
    ensures
        r == (a@ == b@),
{
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len()
        invariant
            a.len() == b.len(),
            i <= a.len(),
            forall|j: int| 0 <= j < i ==> a@[j] == b@[j],
        decreases a.len() - i,
    {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    assert(a@ =~= b@);
    true
}

fn starts_with(s: &[u8], prefix: &[u8]) -> (r: bool)
    ensures
        r == starts(s@, prefix@),
{
    s.len() >= prefix.len() && equal(&s[0..prefix.len()], prefix)
}

fn to_unix(s: &[u8]) -> (out: Vec<u8>)
    ensures
        out@ == unix(s@),
{
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let mut i = 0;
    assert(s@.skip(0) =~= s@);
    while i < s.len()
        invariant
            i <= s.len(),
            out@ + unix(s@.skip(i as int)) == unix(s@),
        decreases s.len() - i,
    {
        let ghost rest = s@.skip(i as int);
        assert(rest.skip(1) =~= s@.skip(i + 1));
        if s[i] == 13 && i + 1 < s.len() && s[i + 1] == 10 {
            assert(rest[1] == 10);
        } else {
            let ghost before = out@;
            out.push(s[i]);
            assert(out@ + unix(rest.skip(1)) =~= before + (seq![rest[0]] + unix(rest.skip(1))));
        }
        i += 1;
    }
    assert(out@ + unix(s@.skip(i as int)) =~= out@);
    out
}

fn to_dos(s: &[u8]) -> (out: Vec<u8>)
    ensures
        out@ == dos(s@),
{
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let mut i = 0;
    assert(s@.skip(0) =~= s@);
    while i < s.len()
        invariant
            i <= s.len(),
            out@ + dos(s@.skip(i as int)) == dos(s@),
        decreases s.len() - i,
    {
        let ghost rest = s@.skip(i as int);
        let ghost before = out@;
        assert(rest.skip(1) =~= s@.skip(i + 1));
        if s[i] == 10 {
            out.push(13);
        }
        out.push(s[i]);
        assert(out@ + dos(rest.skip(1)) =~= before + dos(rest));
        i += 1;
    }
    assert(out@ + dos(s@.skip(i as int)) =~= out@);
    out
}

proof fn dos_and_back(s: Seq<u8>)
    ensures
        unix(dos(s)) == s,
        dos(s).len() > 0 ==> dos(s)[0] != 10,
    decreases s.len(),
{
    if s.len() > 0 {
        let rest = dos(s.skip(1));
        dos_and_back(s.skip(1));
        if s[0] == 10 {
            assert(dos(s).skip(1) =~= seq![10u8] + rest);
            assert((seq![10u8] + rest).skip(1) =~= rest);
            assert(unix(seq![10u8] + rest) == seq![10u8] + unix(rest));
        } else {
            assert(dos(s).skip(1) =~= rest);
        }
        assert(unix(dos(s)) =~= s);
    }
}

pub open spec fn has_dos(s: Seq<u8>) -> bool {
    exists|i: int| 1 <= i < s.len() && s[i - 1] == 13 && #[trigger] s[i] == 10
}

fn has_dos_line(s: &[u8]) -> (r: bool)
    ensures
        r == has_dos(s@),
{
    let mut i = 1;
    while i < s.len()
        invariant
            1 <= i,
            forall|j: int| 1 <= j < i && j < s@.len() ==> !(s@[j - 1] == 13 && #[trigger] s@[j] == 10),
        decreases s.len() - i,
    {
        if s[i - 1] == 13 && s[i] == 10 {
            assert(s@[i as int] == 10);
            return true;
        }
        i += 1;
    }
    false
}

fn copy(s: &[u8]) -> (out: Vec<u8>)
    ensures
        out@ == s@,
{
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    out.extend_from_slice(s);
    assert(out@ =~= s@);
    out
}

fn dos_of(s: Vec<u8>) -> (out: Vec<u8>)
    ensures
        unix(out@) == s@,
        out@ == dos(s@),
{
    proof {
        dos_and_back(s@);
    }
    to_dos(s.as_slice())
}

/// Where the line that starts at `from` ends.
fn line_end(s: &[u8], from: usize) -> (end: usize)
    requires
        from <= s.len(),
    ensures
        end == from + line_len(s@.skip(from as int)),
        from <= end <= s.len(),
        from < s.len() ==> from < end,
{
    let mut i = from;
    proof {
        line_len_fits(s@.skip(from as int));
    }
    while i < s.len()
        invariant
            from <= i <= s.len(),
            i - from + line_len(s@.skip(i as int)) == line_len(s@.skip(from as int)),
        decreases s.len() - i,
    {
        assert(s@.skip(i as int).skip(1) =~= s@.skip(i + 1));
        i += 1;
        if s[i - 1] == 10 {
            return i;
        }
    }
    i
}

fn trim(line: &[u8]) -> (r: (usize, usize))
    ensures
        holds_only(line@, r.0 as int, r.1 as int),
{
    let mut from = 0;
    while from < line.len() && blank(line[from])
        invariant
            from <= line.len(),
            forall|i: int| 0 <= i < from ==> is_blank(#[trigger] line@[i]),
        decreases line.len() - from,
    {
        from += 1;
    }
    let mut to = line.len();
    while from < to && blank(line[to - 1])
        invariant
            from <= to <= line.len(),
            forall|i: int| to <= i < line.len() ==> is_blank(#[trigger] line@[i]),
            from < line.len() ==> !is_blank(line@[from as int]),
        decreases to,
    {
        to -= 1;
    }
    (from, to)
}

/// Trimming has one result, except where on a blank line it is empty.
proof fn trim_once(line: Seq<u8>, a: int, b: int, c: int, d: int)
    requires
        holds_only(line, a, b),
        holds_only(line, c, d),
    ensures
        line.subrange(a, b) == line.subrange(c, d),
{
    if a < b {
        assert(!is_blank(line[a]) && !is_blank(line[b - 1]));
        if c == d {
            assert(a < c || a >= d);
        }
    }
    if c < d {
        assert(!is_blank(line[c]) && !is_blank(line[d - 1]));
        if a == b {
            assert(c < a || c >= b);
        }
    }
    assert(line.subrange(a, b) =~= line.subrange(c, d));
}

fn gate(w: &Wording, line: &[u8]) -> (r: bool)
    ensures
        r == is_gate(*w, line@),
{
    let (from, to) = trim(line);
    let r = equal(&line[from..to], w.gate);
    proof {
        if is_gate(*w, line@) {
            let (a, b) = choose|a: int, b: int| #[trigger] holds_only(line@, a, b) && line@.subrange(a, b) == w.gate@;
            trim_once(line@, a, b, from as int, to as int);
        }
    }
    r
}

fn include_text(w: &Wording, text: &[u8]) -> (r: bool)
    ensures
        r == includes(*w, text@),
{
    if text.len() < w.open.len() || text.len() - w.open.len() < w.close.len() {
        return false;
    }
    let end = text.len() - w.close.len();
    assert(text@.subrange(0, w.open@.len() as int) =~= text@.take(w.open@.len() as int));
    assert(text@.subrange(end as int, text@.len() as int) =~= text@.skip(end as int));
    if !equal(&text[0..w.open.len()], w.open)
        || !equal(&text[end..text.len()], w.close) {
        return false;
    }
    let mut i = w.open.len();
    while i < end
        invariant
            w.open@.len() <= i <= end,
            end == text@.len() - w.close@.len(),
            forall|j: int| w.open@.len() <= j < i ==> #[trigger] text@[j] != 34,
        decreases end - i,
    {
        if text[i] == 34 {
            return false;
        }
        i += 1;
    }
    true
}

fn include(w: &Wording, line: &[u8]) -> (r: bool)
    ensures
        r == is_include(*w, line@),
{
    let (from, to) = trim(line);
    let r = include_text(w, &line[from..to]);
    proof {
        if is_include(*w, line@) {
            let (a, b) = choose|a: int, b: int| #[trigger] holds_only(line@, a, b) && includes(*w, line@.subrange(a, b));
            trim_once(line@, a, b, from as int, to as int);
        }
    }
    r
}

/// `s` without this tool's `include!` lines.
pub fn strip(w: &Wording, s: &[u8]) -> (out: Vec<u8>)
    ensures
        out@ == human(*w, s@),
{
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let mut at = 0;
    assert(s@.skip(0) =~= s@);
    while at < s.len()
        invariant
            at <= s.len(),
            out@ + human(*w, s@.skip(at as int)) == human(*w, s@),
        decreases s.len() - at,
    {
        let ghost rest = s@.skip(at as int);
        let middle = line_end(s, at);
        let end = line_end(s, middle);
        let first = &s[at..middle];
        let second = &s[middle..end];
        proof {
            assert(rest.take(middle - at) =~= first@);
            assert(rest.skip(middle - at) =~= s@.skip(middle as int));
            assert(s@.skip(middle as int).take(end - middle) =~= second@);
            assert(s@.skip(middle as int).skip(end - middle) =~= s@.skip(end as int));
        }
        if gate(w, first) && include(w, second) {
            at = end;
        } else {
            let ghost before = out@;
            out.extend_from_slice(first);
            assert(out@ =~= before + first@);
            assert(out@ + human(*w, s@.skip(middle as int)) =~= before + (first@ + human(*w, s@.skip(middle as int))));
            at = middle;
        }
    }
    assert(out@ + human(*w, s@.skip(at as int)) =~= out@);
    out
}

/// What to do with a file that holds `old` and should hold `new`; `None` is no file.
pub fn decide(w: &Wording, kind: Kind, old: Option<&[u8]>, new: Option<&[u8]>) -> (action: Action)
    ensures
        action is Keep <==> same(old, new),
        action is Refuse <==> !same(old, new) && !safe(*w, kind, old, new),
        action is Delete ==> new is None && old is Some,
        action is Write ==> new is Some && unix(action->Write_0@) == unix(new->0@),
        action is Write ==> action->Write_0@ == if old is Some && has_dos(old->0@) {
            dos(unix(new->0@))
        } else {
            new->0@
        },
{
    match (old, new) {
        (None, None) => Action::Keep,
        (None, Some(new)) => match kind {
            Kind::Generated => Action::Write(copy(new)),
            _ => Action::Refuse,
        },
        (Some(old), None) => match kind {
            Kind::Generated => if starts_with(old, w.header) {
                Action::Delete
            } else {
                Action::Refuse
            },
            _ => Action::Refuse,
        },
        (Some(old), Some(new)) => {
            let (was, is) = (to_unix(old), to_unix(new));
            if equal(was.as_slice(), is.as_slice()) {
                return Action::Keep;
            }
            let safe = match kind {
                Kind::Generated => starts_with(old, w.header),
                Kind::Source => equal(strip(w, was.as_slice()).as_slice(), strip(w, is.as_slice()).as_slice()),
                Kind::Adopted => true,
            };
            if safe {
                Action::Write(if has_dos_line(old) { dos_of(is) } else { copy(new) })
            } else {
                Action::Refuse
            }
        },
    }
}

pub struct Word {
    pub text: Vec<u8>,
    /// The line of the source it came from.
    pub line: usize,
    /// No space may follow.
    pub joint: bool,
    /// Belongs on its line.
    pub placed: bool,
}

/// `out` is the first `n` words in order, with blanks before a word exactly when the word before it
/// is not joint.
pub open spec fn printed(words: Seq<Word>, n: int, out: Seq<u8>) -> bool
    decreases n,
{
    if n <= 0 {
        out.len() == 0
    } else {
        exists|before: Seq<u8>, gap: Seq<u8>|
            printed(words, n - 1, before) && #[trigger] adds_word(words, n, before, gap, out)
    }
}

/// `out` is `before`, blanks, and the `n`th word.
pub open spec fn adds_word(words: Seq<Word>, n: int, before: Seq<u8>, gap: Seq<u8>, out: Seq<u8>) -> bool {
    &&& all_blank(gap)
    &&& gap.len() == 0 <==> n >= 2 && words[n - 2].joint
    &&& out == before + gap + words[n - 1].text@
}

pub open spec fn all_blank(gap: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < gap.len() ==> is_blank(#[trigger] gap[i])
}

/// The words as text, to go after a text that ends in line `line`; a placed word goes on its line
/// unless the text is already past it. Joined words move together.
pub fn lay_out(words: &Vec<Word>, line: usize) -> (out: Vec<u8>)
    ensures
        printed(words@, words@.len() as int, out@),
{
    let mut out: Vec<u8> = Vec::new();
    let mut line = line;
    let mut i = 0;
    while i < words.len()
        invariant
            i <= words.len(),
            printed(words@, i as int, out@),
        decreases words.len() - i,
    {
        let ghost before = out@;
        let ghost mut gap = Seq::<u8>::empty();
        if i == 0 || !words[i - 1].joint {
            let mut last = i;
            while words[last].joint && last + 1 < words.len()
                invariant
                    i <= last < words.len(),
                decreases words.len() - last,
            {
                last += 1;
            }
            if words[last].placed && line < words[last].line {
                while line < words[last].line
                    invariant
                        last < words.len(),
                        out@ == before + gap,
                        all_blank(gap),
                        gap.len() > 0 || line < words[last as int].line,
                    decreases words[last as int].line - line,
                {
                    out.push(10);
                    line += 1;
                    proof {
                        gap = gap.push(10u8);
                        assert(out@ =~= before + gap);
                    }
                }
            } else {
                out.push(32);
                proof {
                    gap = gap.push(32u8);
                    assert(out@ =~= before + gap);
                }
            }
        }
        let text = words[i].text.as_slice();
        let mut j = 0;
        while j < text.len()
            invariant
                j <= text.len(),
                i < words.len(),
                text@ == words@[i as int].text@,
                printed(words@, i as int, before),
                all_blank(gap),
                gap.len() == 0 <==> i >= 1 && words@[i - 1].joint,
                out@ == before + gap + text@.take(j as int),
            decreases text.len() - j,
        {
            out.push(text[j]);
            if text[j] == 10 && line < usize::MAX {
                line += 1;
            }
            j += 1;
            assert(out@ =~= before + gap + text@.take(j as int));
        }
        assert(text@.take(j as int) =~= text@);
        i += 1;
        proof {
            assert(adds_word(words@, i as int, before, gap, out@));
        }
    }
    out
}

} // verus!
#[cfg(not(any(macro2code, verus_keep_ghost)))]
include!("proven.m2c");
