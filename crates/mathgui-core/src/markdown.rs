//! The Markdown subset of text regions, read into lines to lay out: headings (`#`, `##`,
//! `###`), **bold**, *italic*, `inline code`, bulleted and numbered lists, links
//! (`[text](url)`) and inline math between dollar signs (`$A = π*r^2$`). `\` before a
//! punctuation mark makes it plain: `\$` is a dollar sign.
//!
//! A text region is as wide as its longest line, so each line of the text is a line shown
//! (unlike Markdown, which joins the lines of a paragraph); an empty line is space between
//! paragraphs. Emphasis ends with its line.

/// One line of a text region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// `# Title`: a heading of `level` 1 to 3.
    Heading { level: u8, line: Vec<Inline> },
    /// `- item`, `* item` or `1. item`.
    Item { marker: Marker, line: Vec<Inline> },
    /// A line of a paragraph.
    Line(Vec<Inline>),
    /// An empty line: space between paragraphs.
    Blank,
}

/// What a list item begins with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    /// The number as written, with its `.` or `)`: `3.`.
    Number(String),
}

/// A part of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
    },
    /// `` `code` ``.
    Code(String),
    /// `$formula$`, in text mode's syntax.
    Math(String),
    /// `[text](url)`.
    Link { text: String, url: String },
}

/// Reads a text region's Markdown, a block per line.
pub fn parse(text: &str) -> Vec<Block> {
    text.lines().map(block).collect()
}

fn block(line: &str) -> Block {
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return Block::Blank;
    }
    let hashes = trimmed.chars().take_while(|&c| c == '#').count();
    if (1..=3).contains(&hashes)
        && let Some(rest) = trimmed[hashes..].strip_prefix(' ')
    {
        return Block::Heading {
            level: hashes as u8,
            line: inlines(rest.trim()),
        };
    }
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            return Block::Item {
                marker: Marker::Bullet,
                line: inlines(rest.trim_start()),
            };
        }
    }
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if (1..=9).contains(&digits) {
        let after = &trimmed[digits..];
        for end in ['.', ')'] {
            if let Some(rest) = after.strip_prefix(end).and_then(|r| r.strip_prefix(' ')) {
                return Block::Item {
                    marker: Marker::Number(trimmed[..=digits].to_owned()),
                    line: inlines(rest.trim_start()),
                };
            }
        }
    }
    Block::Line(inlines(line))
}

/// A piece of a line before emphasis is resolved.
#[derive(Debug)]
enum Piece {
    Text(String),
    /// A run of `n` `*` or `_`, and whether it can begin and end emphasis.
    Delim {
        c: char,
        n: usize,
        opens: bool,
        closes: bool,
    },
    Code(String),
    Math(String),
    Link {
        text: String,
        url: String,
    },
}

/// Reads the inline parts of a line.
pub fn inlines(line: &str) -> Vec<Inline> {
    let pieces = pieces(line);
    // Pairs each run that can begin emphasis with the next of the same kind that can end it.
    let mut pair: Vec<Option<bool>> = vec![None; pieces.len()];
    for i in 0..pieces.len() {
        let Piece::Delim { c, n, opens, .. } = pieces[i] else {
            continue;
        };
        if !opens || pair[i].is_some() {
            continue;
        }
        let close = (i + 1..pieces.len()).find(|&j| {
            pair[j].is_none()
                && matches!(pieces[j], Piece::Delim { c: d, n: m, closes: true, .. } if d == c && m == n)
        });
        if let Some(j) = close {
            pair[i] = Some(true);
            pair[j] = Some(false);
        }
    }
    let (mut bold, mut italic) = (0_usize, 0_usize);
    let mut out: Vec<Inline> = Vec::new();
    let push_text = |out: &mut Vec<Inline>, text: &str, bold: bool, italic: bool| {
        if let Some(Inline::Text {
            text: last,
            bold: b,
            italic: i,
        }) = out.last_mut()
            && *b == bold
            && *i == italic
        {
            last.push_str(text);
            return;
        }
        out.push(Inline::Text {
            text: text.to_owned(),
            bold,
            italic,
        });
    };
    for (piece, pair) in pieces.into_iter().zip(pair) {
        match piece {
            Piece::Text(text) => push_text(&mut out, &text, bold > 0, italic > 0),
            Piece::Delim { c, n, .. } => match pair {
                Some(open) => {
                    let step = |depth: &mut usize| {
                        if open {
                            *depth += 1;
                        } else {
                            *depth = depth.saturating_sub(1);
                        }
                    };
                    if n >= 2 {
                        step(&mut bold);
                    }
                    if n != 2 {
                        step(&mut italic);
                    }
                }
                None => {
                    let text: String = std::iter::repeat_n(c, n).collect();
                    push_text(&mut out, &text, bold > 0, italic > 0);
                }
            },
            Piece::Code(code) => out.push(Inline::Code(code)),
            Piece::Math(math) => out.push(Inline::Math(math)),
            Piece::Link { text, url } => out.push(Inline::Link { text, url }),
        }
    }
    out
}

/// The pieces of a line: plain text, runs of emphasis marks, code, math and links.
fn pieces(line: &str) -> Vec<Piece> {
    let chars: Vec<char> = line.chars().collect();
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    let flush = |text: &mut String, pieces: &mut Vec<Piece>| {
        if !text.is_empty() {
            pieces.push(Piece::Text(std::mem::take(text)));
        }
    };
    // The index of the next `close` from `from`, not after a `\`.
    let find = |from: usize, close: char| {
        let mut j = from;
        while j < chars.len() {
            if chars[j] == '\\' {
                j += 2;
                continue;
            }
            if chars[j] == close {
                return Some(j);
            }
            j += 1;
        }
        None
    };
    let collect = |from: usize, to: usize| -> String { chars[from..to].iter().collect() };
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if chars.get(i + 1).is_some_and(char::is_ascii_punctuation) => {
                text.push(chars[i + 1]);
                i += 2;
            }
            '`' => match chars[i + 1..].iter().position(|&d| d == '`') {
                Some(len) => {
                    flush(&mut text, &mut pieces);
                    pieces.push(Piece::Code(collect(i + 1, i + 1 + len)));
                    i += len + 2;
                }
                None => {
                    text.push(c);
                    i += 1;
                }
            },
            '$' => match find(i + 1, '$').filter(|&j| j > i + 1) {
                Some(j) => {
                    flush(&mut text, &mut pieces);
                    pieces.push(Piece::Math(collect(i + 1, j)));
                    i = j + 1;
                }
                None => {
                    text.push(c);
                    i += 1;
                }
            },
            '[' => {
                let link = find(i + 1, ']')
                    .filter(|&j| chars.get(j + 1) == Some(&'('))
                    .and_then(|j| Some((j, find(j + 2, ')')?)));
                match link {
                    Some((j, k)) => {
                        flush(&mut text, &mut pieces);
                        pieces.push(Piece::Link {
                            text: unescape(&collect(i + 1, j)),
                            url: collect(j + 2, k).trim().to_owned(),
                        });
                        i = k + 1;
                    }
                    None => {
                        text.push(c);
                        i += 1;
                    }
                }
            }
            '*' | '_' => {
                let n = chars[i..].iter().take_while(|&&d| d == c).count();
                let before = i.checked_sub(1).map(|j| chars[j]);
                let after = chars.get(i + n).copied();
                let mut opens = after.is_some_and(|a| !a.is_whitespace());
                let mut closes = before.is_some_and(|b| !b.is_whitespace());
                if c == '_' {
                    // Inside a word, as in v_max, `_` is a character.
                    opens &= !before.is_some_and(char::is_alphanumeric);
                    closes &= !after.is_some_and(char::is_alphanumeric);
                }
                flush(&mut text, &mut pieces);
                pieces.push(Piece::Delim {
                    c,
                    n,
                    opens,
                    closes,
                });
                i += n;
            }
            _ => {
                text.push(c);
                i += 1;
            }
        }
    }
    flush(&mut text, &mut pieces);
    pieces
}

/// `text` with each `\` before a punctuation mark taken out.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek()
            && next.is_ascii_punctuation()
        {
            out.push(next);
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}
