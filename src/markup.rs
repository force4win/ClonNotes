//! Formato en línea estilo Markdown: `**negrita**` y `*cursiva*` (combinables).

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub bold: bool,
    pub italic: bool,
    /// Los asteriscos de apertura/cierre.
    pub marker: bool,
}

/// Divide una línea en tramos con su formato. Los tramos cubren todo el texto.
pub fn parse_inline(s: &str) -> Vec<Span> {
    let mut out = Vec::new();
    parse(s, 0, false, false, &mut out);
    out
}

/// Texto sin marcas de formato.
pub fn plain(s: &str) -> String {
    parse_inline(s)
        .into_iter()
        .filter(|sp| !sp.marker)
        .map(|sp| &s[sp.range])
        .collect()
}

fn marker(range: Range<usize>) -> Span {
    Span {
        range,
        bold: false,
        italic: false,
        marker: true,
    }
}

fn parse(s: &str, off: usize, bold: bool, italic: bool, out: &mut Vec<Span>) {
    let b = s.as_bytes();
    let text = |out: &mut Vec<Span>, from: usize, to: usize| {
        if to > from {
            out.push(Span {
                range: off + from..off + to,
                bold,
                italic,
                marker: false,
            });
        }
    };

    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        if b[i] != b'*' {
            i += 1;
            continue;
        }
        let double = b.get(i + 1) == Some(&b'*');
        let (len, close) = if double && !bold {
            (2, find_bold_close(b, i + 2))
        } else if !double && !italic {
            (1, find_italic_close(b, i + 1))
        } else {
            (0, None)
        };
        match close {
            Some(end) => {
                text(out, start, i);
                out.push(marker(off + i..off + i + len));
                let (nb, ni) = if len == 2 { (true, italic) } else { (bold, true) };
                parse(&s[i + len..end], off + i + len, nb, ni, out);
                out.push(marker(off + end..off + end + len));
                i = end + len;
                start = i;
            }
            None => i += if double { 2 } else { 1 },
        }
    }
    text(out, start, b.len());
}

fn opens(b: &[u8], from: usize) -> bool {
    b.get(from).is_some_and(|c| !c.is_ascii_whitespace())
}

/// Busca el `**` de cierre; en una racha de asteriscos toma el último par
/// (así `***x***` es negrita que contiene cursiva).
fn find_bold_close(b: &[u8], from: usize) -> Option<usize> {
    if !opens(b, from) {
        return None;
    }
    let mut j = from + 1;
    while j + 1 < b.len() {
        if b[j] == b'*' && b[j + 1] == b'*' && !b[j - 1].is_ascii_whitespace() {
            let mut k = j;
            while k + 2 < b.len() && b[k + 2] == b'*' {
                k += 1;
            }
            return Some(k);
        }
        j += 1;
    }
    None
}

/// Busca el `*` de cierre saltando los `**` de una negrita interior.
fn find_italic_close(b: &[u8], from: usize) -> Option<usize> {
    if !opens(b, from) || b[from] == b'*' {
        return None;
    }
    let mut j = from + 1;
    while j < b.len() {
        if b[j] == b'*' {
            if b.get(j + 1) == Some(&b'*') {
                j += 2;
                continue;
            }
            if !b[j - 1].is_ascii_whitespace() {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(s: &str) -> Vec<(&str, bool, bool, bool)> {
        parse_inline(s)
            .into_iter()
            .map(|sp| (&s[sp.range.clone()], sp.bold, sp.italic, sp.marker))
            .collect()
    }

    #[test]
    fn bold_and_italic() {
        assert_eq!(
            styled("a **b** *c* d"),
            vec![
                ("a ", false, false, false),
                ("**", false, false, true),
                ("b", true, false, false),
                ("**", false, false, true),
                (" ", false, false, false),
                ("*", false, false, true),
                ("c", false, true, false),
                ("*", false, false, true),
                (" d", false, false, false),
            ]
        );
    }

    #[test]
    fn nested() {
        assert_eq!(plain("***ambos***"), "ambos");
        let s = styled("***ambos***");
        assert!(s.contains(&("ambos", true, true, false)));
        let s = styled("*a **b** c*");
        assert!(s.contains(&("b", true, true, false)));
        assert!(s.contains(&("a ", false, true, false)));
    }

    #[test]
    fn literals_stay() {
        assert_eq!(plain("2 * 3 * 4"), "2 * 3 * 4");
        assert_eq!(plain("**abierto"), "**abierto");
        assert_eq!(plain("* viñeta"), "* viñeta");
        assert_eq!(plain("**ñandú**\n"), "ñandú\n");
    }

    #[test]
    fn spans_cover_everything() {
        for s in ["", "*", "**", "***", "a**b", "*a**", "**a*b**c*", "x *y **z** w* ñ"] {
            let total: usize = parse_inline(s).iter().map(|sp| sp.range.len()).sum();
            assert_eq!(total, s.len(), "{s:?}");
        }
    }
}
