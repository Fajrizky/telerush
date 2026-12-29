#[derive(Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Plain(String),
    Code(String),
    Link(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum RichBlock {
    Paragraph(Vec<InlineSpan>),
    CodeBlock(String),
}

pub fn parse_inline_spans(line: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut buf = String::new();
    let mut rest = line;
    let flush_plain = |buf: &mut String, spans: &mut Vec<InlineSpan>| {
        if !buf.is_empty() {
            spans.push(InlineSpan::Plain(std::mem::take(buf)));
        }
    };
    while !rest.is_empty() {
        if let Some(after_tick) = rest.strip_prefix('`')
            && let Some(end) = after_tick.find('`')
            && end > 0
        {
            flush_plain(&mut buf, &mut spans);
            spans.push(InlineSpan::Code(after_tick[..end].to_owned()));
            rest = &after_tick[end + 1..];
            continue;
        }
        if (rest.starts_with("https://") || rest.starts_with("http://"))
            && (buf.is_empty() || buf.ends_with(char::is_whitespace) || buf.ends_with('('))
        {
            let raw_end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"'))
                .unwrap_or(rest.len());
            let mut url = &rest[..raw_end];
            while url.ends_with(['.', ',', ';', ':', '!', '?']) {
                url = &url[..url.len() - 1];
            }
            if url.len() > "https://".len() {
                flush_plain(&mut buf, &mut spans);
                spans.push(InlineSpan::Link(url.to_owned()));
                rest = &rest[url.len()..];
                continue;
            }
        }
        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            buf.push(ch);
            rest = chars.as_str();
        }
    }
    flush_plain(&mut buf, &mut spans);
    spans
}

pub fn parse_rich_blocks(input: &str) -> Vec<RichBlock> {
    let mut blocks = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(start) = rest.find("```") {
            let before = rest[..start].trim_end_matches('\n');
            if !before.trim().is_empty() {
                blocks.push(RichBlock::Paragraph(parse_inline_spans(before)));
            }
            let after_open = &rest[start + 3..];
            let code_start = after_open.find('\n').map_or(0, |i| i + 1);
            let body = &after_open[code_start..];
            if let Some(end) = body.find("```") {
                let code = body[..end].trim_end_matches('\n').to_owned();
                if !code.is_empty() {
                    blocks.push(RichBlock::CodeBlock(code));
                }
                rest = body[end + 3..].trim_start_matches('\n');
            } else {
                let code = body.trim_end_matches('\n').to_owned();
                if !code.is_empty() {
                    blocks.push(RichBlock::CodeBlock(code));
                }
                break;
            }
        } else {
            blocks.push(RichBlock::Paragraph(parse_inline_spans(rest)));
            break;
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_links_inline_code_and_fences() {
        let blocks = parse_rich_blocks(
            "See https://example.com/docs. Run `cargo test`.\n```rust\nlet x = 1;\n```\nDone",
        );
        assert_eq!(blocks.len(), 3);
        assert_eq!(
            blocks[0],
            RichBlock::Paragraph(vec![
                InlineSpan::Plain("See ".into()),
                InlineSpan::Link("https://example.com/docs".into()),
                InlineSpan::Plain(". Run ".into()),
                InlineSpan::Code("cargo test".into()),
                InlineSpan::Plain(".".into()),
            ])
        );
        assert_eq!(blocks[1], RichBlock::CodeBlock("let x = 1;".into()));
        assert_eq!(
            blocks[2],
            RichBlock::Paragraph(vec![InlineSpan::Plain("Done".into())])
        );
    }

    #[test]
    fn unclosed_fence_and_bare_urls_are_handled_safely() {
        let unclosed = parse_rich_blocks("Intro\n```sh\necho hi");
        assert_eq!(
            unclosed,
            vec![
                RichBlock::Paragraph(vec![InlineSpan::Plain("Intro".into())]),
                RichBlock::CodeBlock("echo hi".into()),
            ]
        );
        let spans = parse_inline_spans("Check (https://example.org/a?b=1), not http://");
        assert_eq!(
            spans,
            vec![
                InlineSpan::Plain("Check (".into()),
                InlineSpan::Link("https://example.org/a?b=1".into()),
                InlineSpan::Plain("), not http://".into()),
            ]
        );
    }
}
