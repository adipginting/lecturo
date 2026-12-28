//! A small Markdown parser and TeX simplifier for chat replies.
//!
//! GPUI's text system renders styled runs, so the panel turns Markdown into a
//! sequence of blocks (headings, paragraphs, bullet lists, ordered lists,
//! quotes, fenced code, display maths) whose inline segments carry bold,
//! italic, inline-code, link and maths styling. It is intentionally a compact
//! subset, not CommonMark: unterminated markers stay literal.
//!
//! Maths is detected (`$…$`, `$$…$$`, `\(…\)`, `\[…\]`) and "typeset" by
//! simplifying common TeX commands to Unicode in a monospace face. There is no
//! real TeX engine in the desktop binary, so this is a readable approximation,
//! not KaTeX-quality layout. Setting the formula toggle off shows the source
//! instead.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
    },
    Code(String),
    Link {
        text: String,
        url: String,
    },
    Math(String),
}

impl Inline {
    #[cfg(test)]
    pub fn plain_text(&self) -> String {
        match self {
            Inline::Text { text, .. } => text.clone(),
            Inline::Code(text) | Inline::Math(text) => text.clone(),
            Inline::Link { text, .. } => text.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading { level: u8, content: Vec<Inline> },
    Paragraph(Vec<Inline>),
    Bullets(Vec<Vec<Inline>>),
    Ordered(Vec<(u32, Vec<Inline>)>),
    Quote(Vec<Inline>),
    Code { lang: Option<String>, text: String },
    Math(String),
    Rule,
}

/// Parses the supported Markdown subset into display blocks.
pub fn parse_markdown(input: &str) -> Vec<Block> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut blocks = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut bullets: Vec<Vec<Inline>> = Vec::new();
    let mut ordered: Vec<(u32, Vec<Inline>)> = Vec::new();
    let mut quote: Vec<String> = Vec::new();

    let flush_paragraph = |blocks: &mut Vec<Block>, paragraph: &mut Vec<String>| {
        if !paragraph.is_empty() {
            let joined = paragraph.join("\n");
            blocks.push(Block::Paragraph(parse_inline(&joined)));
            paragraph.clear();
        }
    };
    let flush_bullets = |blocks: &mut Vec<Block>, bullets: &mut Vec<Vec<Inline>>| {
        if !bullets.is_empty() {
            blocks.push(Block::Bullets(std::mem::take(bullets)));
        }
    };
    let flush_ordered = |blocks: &mut Vec<Block>, ordered: &mut Vec<(u32, Vec<Inline>)>| {
        if !ordered.is_empty() {
            blocks.push(Block::Ordered(std::mem::take(ordered)));
        }
    };
    let flush_quote = |blocks: &mut Vec<Block>, quote: &mut Vec<String>| {
        if !quote.is_empty() {
            let joined = quote.join("\n");
            blocks.push(Block::Quote(parse_inline(&joined)));
            quote.clear();
        }
    };

    let mut index = 0;
    while index < lines.len() {
        let raw = lines[index];
        let trimmed = raw.trim_start();

        // Fenced code block.
        if trimmed.starts_with("```") {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            flush_quote(&mut blocks, &mut quote);
            let lang = trimmed.trim_start_matches('`').trim().to_owned();
            let mut code = Vec::new();
            index += 1;
            while index < lines.len() && !lines[index].trim_start().starts_with("```") {
                code.push(lines[index]);
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            blocks.push(Block::Code {
                lang: (!lang.is_empty()).then_some(lang),
                text: code.join("\n"),
            });
            continue;
        }

        // Display maths: $$...$$ on one line or a fenced $$ block.
        if let Some(after) = trimmed.strip_prefix("$$") {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            flush_quote(&mut blocks, &mut quote);
            let rest = after.trim();
            if let Some(inner) = rest.strip_suffix("$$") {
                blocks.push(Block::Math(inner.trim().to_owned()));
                index += 1;
            } else {
                let mut math = Vec::new();
                if !rest.is_empty() {
                    math.push(rest.to_owned());
                }
                index += 1;
                while index < lines.len() {
                    let line = lines[index];
                    if line.trim() == "$$" {
                        index += 1;
                        break;
                    }
                    let piece = line.trim_end();
                    if let Some(stripped) = piece.strip_suffix("$$") {
                        if !stripped.is_empty() {
                            math.push(stripped.to_owned());
                        }
                        index += 1;
                        break;
                    }
                    math.push(piece.to_owned());
                    index += 1;
                }
                blocks.push(Block::Math(math.join("\n").trim().to_owned()));
            }
            continue;
        }

        // \[ ... \] display maths.
        if let Some(after) = trimmed.strip_prefix("\\[") {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            flush_quote(&mut blocks, &mut quote);
            let rest = after.trim();
            if let Some(inner) = rest.strip_suffix("\\]") {
                blocks.push(Block::Math(inner.trim().to_owned()));
                index += 1;
            } else {
                let mut math = vec![rest.to_owned()];
                index += 1;
                while index < lines.len() {
                    let line = lines[index];
                    if let Some(stripped) = line.trim_end().strip_suffix("\\]") {
                        if !stripped.trim().is_empty() {
                            math.push(stripped.to_owned());
                        }
                        index += 1;
                        break;
                    }
                    math.push(line.to_owned());
                    index += 1;
                }
                blocks.push(Block::Math(math.join("\n").trim().to_owned()));
            }
            continue;
        }

        if trimmed.is_empty() {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            flush_quote(&mut blocks, &mut quote);
            index += 1;
            continue;
        }

        // ATX heading.
        if let Some((level, rest)) = heading(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            flush_quote(&mut blocks, &mut quote);
            blocks.push(Block::Heading {
                level,
                content: parse_inline(rest.trim()),
            });
            index += 1;
            continue;
        }

        // Horizontal rule.
        if is_rule(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            flush_quote(&mut blocks, &mut quote);
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }

        // Blockquote.
        if let Some(rest) = trimmed.strip_prefix("> ") {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            quote.push(rest.to_owned());
            index += 1;
            continue;
        }
        if trimmed == ">" {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            flush_ordered(&mut blocks, &mut ordered);
            quote.push(String::new());
            index += 1;
            continue;
        }
        flush_quote(&mut blocks, &mut quote);

        // Bullet list.
        if let Some(rest) = bullet(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_ordered(&mut blocks, &mut ordered);
            bullets.push(parse_inline(rest.trim()));
            index += 1;
            continue;
        }

        // Ordered list.
        if let Some((number, rest)) = ordered_item(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph);
            flush_bullets(&mut blocks, &mut bullets);
            ordered.push((number, parse_inline(rest.trim())));
            index += 1;
            continue;
        }

        flush_bullets(&mut blocks, &mut bullets);
        flush_ordered(&mut blocks, &mut ordered);
        paragraph.push(raw.trim_end().to_owned());
        index += 1;
    }

    flush_paragraph(&mut blocks, &mut paragraph);
    flush_bullets(&mut blocks, &mut bullets);
    flush_ordered(&mut blocks, &mut ordered);
    flush_quote(&mut blocks, &mut quote);
    blocks
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line
        .chars()
        .take_while(|character| *character == '#')
        .count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    if rest.is_empty() {
        return Some((hashes as u8, ""));
    }
    if !rest.starts_with(' ') {
        return None;
    }
    Some((hashes as u8, rest.trim_start()))
}

fn is_rule(line: &str) -> bool {
    let compact: String = line
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    compact.len() >= 3
        && (compact.chars().all(|character| character == '-')
            || compact.chars().all(|character| character == '*')
            || compact.chars().all(|character| character == '_'))
}

fn bullet(line: &str) -> Option<&str> {
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some(rest);
        }
    }
    None
}

fn ordered_item(line: &str) -> Option<(u32, &str)> {
    let digits = line
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .count();
    if digits == 0 {
        return None;
    }
    let rest = line[digits..].strip_prefix(". ")?;
    let number = line[..digits].parse::<u32>().ok()?;
    Some((number, rest))
}

/// Parses inline Markdown into styled spans.
pub fn parse_inline(input: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    parse_inline_into(input, false, false, &mut out);
    out
}

fn push_text(out: &mut Vec<Inline>, text: &mut String, bold: bool, italic: bool) {
    if text.is_empty() {
        return;
    }
    let value = std::mem::take(text);
    // Merge adjacent text with the same styling so renderers get fewer runs.
    if let Some(Inline::Text {
        text: previous,
        bold: previous_bold,
        italic: previous_italic,
    }) = out.last_mut()
    {
        if *previous_bold == bold && *previous_italic == italic {
            previous.push_str(&value);
            return;
        }
    }
    out.push(Inline::Text {
        text: value,
        bold,
        italic,
    });
}

fn parse_inline_into(input: &str, bold: bool, italic: bool, out: &mut Vec<Inline>) {
    let mut i = 0usize;
    let mut text = String::new();
    while i < input.len() {
        let Some(ch) = input[i..].chars().next() else {
            break;
        };

        // Backslash escapes and \(...\) / \[...\] maths.
        if ch == '\\' {
            if input[i..].starts_with("\\(") {
                if let Some(close) = input[i + 2..].find("\\)") {
                    let inner = &input[i + 2..i + 2 + close];
                    if !inner.trim().is_empty() {
                        push_text(out, &mut text, bold, italic);
                        out.push(Inline::Math(inner.trim().to_owned()));
                        i += 2 + close + 2;
                        continue;
                    }
                }
            }
            if input[i..].starts_with("\\[") {
                if let Some(close) = input[i + 2..].find("\\]") {
                    let inner = &input[i + 2..i + 2 + close];
                    if !inner.trim().is_empty() {
                        push_text(out, &mut text, bold, italic);
                        out.push(Inline::Math(inner.trim().to_owned()));
                        i += 2 + close + 2;
                        continue;
                    }
                }
            }
            let mut chars = input[i + 1..].chars();
            if let Some(next) = chars.next() {
                text.push(next);
                i += 1 + next.len_utf8();
                continue;
            }
        }

        // Inline code.
        if ch == '`' {
            if let Some(close) = input[i + 1..].find('`') {
                let inner = &input[i + 1..i + 1 + close];
                if !inner.is_empty() {
                    push_text(out, &mut text, bold, italic);
                    out.push(Inline::Code(inner.to_owned()));
                    i += 1 + close + 1;
                    continue;
                }
            }
        }

        // Inline maths; never treat $$ as inline.
        if ch == '$' && !input[i..].starts_with("$$") {
            if let Some(close) = find_math_close(&input[i + 1..]) {
                let inner = &input[i + 1..i + 1 + close];
                // Markdown's inline-math convention: the opener must not be
                // followed by whitespace and the closer must not be preceded by
                // it, so prices like "$5 and $6" stay prose.
                let starts_with_space = inner
                    .chars()
                    .next()
                    .is_some_and(|character| character.is_whitespace());
                let ends_with_space = inner
                    .chars()
                    .next_back()
                    .is_some_and(|character| character.is_whitespace());
                if !inner.trim().is_empty()
                    && !inner.contains('\n')
                    && !starts_with_space
                    && !ends_with_space
                {
                    push_text(out, &mut text, bold, italic);
                    out.push(Inline::Math(inner.trim().to_owned()));
                    i += 1 + close + 1;
                    continue;
                }
            }
        }

        // Bold: **...** or __...__.
        if input[i..].starts_with("**") || input[i..].starts_with("__") {
            let delimiter = &input[i..i + 2];
            if let Some(close) = input[i + 2..].find(delimiter) {
                let inner = &input[i + 2..i + 2 + close];
                if !inner.trim().is_empty() {
                    push_text(out, &mut text, bold, italic);
                    parse_inline_into(inner, true, italic, out);
                    i += 2 + close + 2;
                    continue;
                }
            }
        }

        // Italic: *...* or _..._ (underscore never starts inside a word).
        if ch == '*' || ch == '_' {
            let previous_is_word = input[..i]
                .chars()
                .next_back()
                .is_some_and(|character| character.is_alphanumeric());
            let allowed = ch == '*' || !previous_is_word;
            if allowed {
                if let Some(close) = input[i + 1..].find(ch) {
                    let inner = &input[i + 1..i + 1 + close];
                    let next_is_word = input[i + 1 + close + 1..]
                        .chars()
                        .next()
                        .is_some_and(|character| character.is_alphanumeric());
                    if !inner.is_empty()
                        && !inner.starts_with(' ')
                        && !inner.ends_with(' ')
                        && !(ch == '_' && next_is_word)
                    {
                        push_text(out, &mut text, bold, italic);
                        parse_inline_into(inner, bold, true, out);
                        i += 1 + close + 1;
                        continue;
                    }
                }
            }
        }

        // Link: [text](url).
        if ch == '[' {
            if let Some(close) = input[i + 1..].find("](") {
                let label_end = i + 1 + close;
                let label = &input[i + 1..label_end];
                let url_start = label_end + 2;
                if let Some(url_close) = input[url_start..].find(')') {
                    let url = input[url_start..url_start + url_close].trim();
                    if !label.is_empty() && !url.is_empty() {
                        push_text(out, &mut text, bold, italic);
                        out.push(Inline::Link {
                            text: label.to_owned(),
                            url: url.to_owned(),
                        });
                        i = url_start + url_close + 1;
                        continue;
                    }
                }
            }
        }

        text.push(ch);
        i += ch.len_utf8();
    }
    push_text(out, &mut text, bold, italic);
}

fn find_math_close(rest: &str) -> Option<usize> {
    let mut escaped = false;
    for (offset, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '$' {
            return Some(offset);
        }
        if ch == '\n' {
            return None;
        }
    }
    None
}

/// Whether any math span or block was detected.
pub fn contains_math(input: &str) -> bool {
    parse_markdown(input).iter().any(block_has_math)
}

fn block_has_math(block: &Block) -> bool {
    match block {
        Block::Math(_) => true,
        Block::Heading { content, .. } | Block::Paragraph(content) | Block::Quote(content) => {
            content.iter().any(|span| matches!(span, Inline::Math(_)))
        }
        Block::Bullets(items) => items
            .iter()
            .any(|item| item.iter().any(|span| matches!(span, Inline::Math(_)))),
        Block::Ordered(items) => items
            .iter()
            .any(|(_, item)| item.iter().any(|span| matches!(span, Inline::Math(_)))),
        Block::Code { .. } | Block::Rule => false,
    }
}

/// A readable Unicode approximation of common TeX. `\frac{a}{b}` becomes
/// `(a)/(b)`, `x^2` becomes `x²`, and `\alpha` becomes `α`. Unknown commands
/// keep their name without the backslash; braces are dropped.
pub fn simplify_tex(source: &str) -> String {
    let mut text = source.trim().to_owned();
    for (open, close) in [("$$", "$$"), ("$", "$"), ("\\(", "\\)"), ("\\[", "\\]")] {
        if text.len() >= open.len() + close.len() && text.starts_with(open) && text.ends_with(close)
        {
            text = text[open.len()..text.len() - close.len()].trim().to_owned();
            break;
        }
    }
    let text = expand_fractions(&text);
    let text = expand_sqrts(&text);

    let mut chars = text.chars().peekable();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                let mut name = String::new();
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_alphabetic() {
                        name.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if name.is_empty() {
                    match chars.next() {
                        Some(',' | ';' | ':' | '!' | ' ') | None => {}
                        Some('\\') => out.push('\n'),
                        Some(other) => out.push(other),
                    }
                } else if let Some(symbol) = symbol_for(&name) {
                    out.push_str(symbol);
                } else {
                    out.push_str(&name);
                }
            }
            '{' | '}' => {}
            '^' => {
                let group = take_group(&mut chars);
                match to_superscript(&group) {
                    Some(super_text) => out.push_str(&super_text),
                    None => {
                        out.push('^');
                        out.push('(');
                        out.push_str(&group);
                        out.push(')');
                    }
                }
            }
            '_' => {
                let group = take_group(&mut chars);
                match to_subscript(&group) {
                    Some(sub_text) => out.push_str(&sub_text),
                    None => {
                        out.push('_');
                        out.push('(');
                        out.push_str(&group);
                        out.push(')');
                    }
                }
            }
            other => out.push(other),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn symbol_for(name: &str) -> Option<&'static str> {
    Some(match name {
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" | "vartheta" => "θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" | "varpi" => "π",
        "rho" | "varrho" => "ρ",
        "sigma" | "varsigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" | "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        "cdot" => "·",
        "times" => "×",
        "div" => "÷",
        "pm" => "±",
        "mp" => "∓",
        "le" | "leq" => "≤",
        "ge" | "geq" => "≥",
        "neq" | "ne" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "infty" => "∞",
        "to" | "rightarrow" => "→",
        "leftarrow" | "gets" => "←",
        "Rightarrow" => "⇒",
        "Leftarrow" => "⇐",
        "leftrightarrow" => "↔",
        "in" => "∈",
        "notin" => "∉",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "supset" => "⊃",
        "cup" => "∪",
        "cap" => "∩",
        "sum" => "∑",
        "prod" => "∏",
        "int" => "∫",
        "partial" => "∂",
        "nabla" => "∇",
        "sqrt" => "√",
        "ldots" | "dots" | "cdots" => "…",
        "circ" => "∘",
        "degree" => "°",
        "angle" => "∠",
        "perp" => "⊥",
        "parallel" => "∥",
        "forall" => "∀",
        "exists" => "∃",
        "emptyset" => "∅",
        "mathbb" => "",
        "text" | "mathrm" | "mathbf" | "mathit" => "",
        _ => return None,
    })
}

fn take_group(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    while matches!(chars.peek(), Some(' ')) {
        chars.next();
    }
    if chars.peek() == Some(&'{') {
        chars.next();
        let mut depth = 1usize;
        let mut group = String::new();
        for character in chars.by_ref() {
            match character {
                '{' => {
                    depth += 1;
                    group.push(character);
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    group.push(character);
                }
                other => group.push(other),
            }
        }
        group
    } else {
        chars
            .next()
            .map(|character| character.to_string())
            .unwrap_or_default()
    }
}

fn to_superscript(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out = String::new();
    for character in trimmed.chars() {
        out.push(match character {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            'x' => 'ˣ',
            'y' => 'ʸ',
            'a' => 'ᵃ',
            'b' => 'ᵇ',
            'c' => 'ᶜ',
            'd' => 'ᵈ',
            'e' => 'ᵉ',
            'k' => 'ᵏ',
            'm' => 'ᵐ',
            't' => 'ᵗ',
            'o' => 'ᵒ',
            'p' => 'ᵖ',
            's' => 'ˢ',
            '°' | '∘' => '°',
            _ => return None,
        });
    }
    Some(out)
}

fn to_subscript(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out = String::new();
    for character in trimmed.chars() {
        out.push(match character {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'h' => 'ₕ',
            'i' => 'ᵢ',
            'j' => 'ⱼ',
            'k' => 'ₖ',
            'l' => 'ₗ',
            'm' => 'ₘ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'p' => 'ₚ',
            'r' => 'ᵣ',
            's' => 'ₛ',
            't' => 'ₜ',
            'u' => 'ᵤ',
            'v' => 'ᵥ',
            'x' => 'ₓ',
            _ => return None,
        });
    }
    Some(out)
}

fn expand_fractions(input: &str) -> String {
    let mut text = input.to_owned();
    while let Some(start) = text.find("\\frac") {
        let after = start + "\\frac".len();
        let (Some(first_open), Some(first_close)) =
            (text[after..].find('{'), brace_end(&text, after))
        else {
            break;
        };
        if first_open != 0 || first_close < after {
            break;
        }
        let numerator = text[after + 1..first_close].to_owned();
        let after_first = first_close + 1;
        // Allow whitespace between the two groups.
        let second_start = after_first
            + text[after_first..]
                .chars()
                .take_while(|c| c.is_whitespace())
                .map(char::len_utf8)
                .sum::<usize>();
        let Some(second_close) = brace_end(&text, second_start) else {
            break;
        };
        if !text[second_start..].starts_with('{') {
            break;
        }
        let denominator = text[second_start + 1..second_close].to_owned();
        let replacement = format!(
            "({})/({})",
            expand_fractions(&numerator),
            expand_fractions(&denominator)
        );
        text.replace_range(start..=second_close, &replacement);
    }
    text
}

fn expand_sqrts(input: &str) -> String {
    let mut text = input.to_owned();
    while let Some(start) = text.find("\\sqrt") {
        let after = start + "\\sqrt".len();
        let Some(close) = brace_end(&text, after) else {
            break;
        };
        if !text[after..].starts_with('{') {
            // Plain \sqrt was already mapped by symbol_for.
            break;
        }
        let inner = expand_sqrts(&text[after + 1..close]);
        let replacement = format!("√({inner})");
        text.replace_range(start..=close, &replacement);
    }
    text
}

/// Given a position where a `{` group should start (possibly after spaces),
/// returns the byte index of its matching `}`.
fn brace_end(text: &str, start: usize) -> Option<usize> {
    let mut index = start;
    while index < text.len() {
        let ch = text[index..].chars().next()?;
        if ch.is_whitespace() {
            index += ch.len_utf8();
        } else {
            break;
        }
    }
    if !text[index..].starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    for (offset, ch) in text[index..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + offset);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_paragraphs_and_bullets_parse() {
        let blocks = parse_markdown(
            "# Title\n\nFirst line\nsecond line.\n\n- one\n- **two**\n\n1. first\n2. second\n\n> quoted\n\n---",
        );
        assert!(
            matches!(&blocks[0], Block::Heading { level: 1, content } if content[0].plain_text() == "Title")
        );
        assert!(
            matches!(&blocks[1], Block::Paragraph(content) if content[0].plain_text() == "First line\nsecond line.")
        );
        match &blocks[2] {
            Block::Bullets(items) => {
                assert_eq!(items.len(), 2);
                assert!(
                    matches!(&items[1][0], Inline::Text { text, bold: true, .. } if text == "two")
                );
            }
            other => panic!("expected bullets, got {other:?}"),
        }
        assert!(matches!(&blocks[3], Block::Ordered(items) if items.len() == 2 && items[0].0 == 1));
        assert!(matches!(&blocks[4], Block::Quote(content) if content[0].plain_text() == "quoted"));
        assert_eq!(blocks[5], Block::Rule);
    }

    #[test]
    fn inline_bold_italic_code_links_and_math_parse() {
        let spans = parse_inline("a **bold** *italic* `code` [link](https://x.test) $x^2$");
        assert!(spans
            .iter()
            .any(|span| matches!(span, Inline::Text { text, bold: true, .. } if text == "bold")));
        assert!(spans.iter().any(
            |span| matches!(span, Inline::Text { text, italic: true, .. } if text == "italic")
        ));
        assert!(spans
            .iter()
            .any(|span| matches!(span, Inline::Code(text) if text == "code")));
        assert!(spans.iter().any(|span| matches!(span, Inline::Link { text, url } if text == "link" && url == "https://x.test")));
        assert!(spans
            .iter()
            .any(|span| matches!(span, Inline::Math(text) if text == "x^2")));
    }

    #[test]
    fn fenced_code_and_display_math_parse() {
        let blocks =
            parse_markdown("before\n\n```rust\nlet x = 1;\n```\n\n$$\nE = mc^2\n$$\n\nafter");
        assert!(
            matches!(&blocks[1], Block::Code { lang: Some(lang), text } if lang == "rust" && text == "let x = 1;")
        );
        assert!(matches!(&blocks[2], Block::Math(text) if text == "E = mc^2"));
        assert!(matches!(&blocks[3], Block::Paragraph(_)));
    }

    #[test]
    fn unmatched_markers_stay_literal_and_underscores_in_words_survive() {
        let spans = parse_inline("2 * 3 and snake_case_name and **open");
        let joined: String = spans.iter().map(Inline::plain_text).collect();
        assert_eq!(joined, "2 * 3 and snake_case_name and **open");
    }

    #[test]
    fn maths_is_detected_even_inside_prose() {
        assert!(contains_math("the value is $x + 1$ here"));
        assert!(contains_math("$$\n\\frac{a}{b}\n$$"));
        assert!(!contains_math("plain prose with `code` only"));
        assert!(!contains_math("price $5 and $6"));
    }

    #[test]
    fn tex_simplifies_to_readable_unicode() {
        assert_eq!(simplify_tex("E = mc^2"), "E = mc²");
        assert_eq!(simplify_tex("\\frac{a}{b}"), "(a)/(b)");
        assert_eq!(simplify_tex("\\alpha + \\beta \\le \\infty"), "α + β ≤ ∞");
        assert_eq!(simplify_tex("x_1 + x_2"), "x₁ + x₂");
        assert_eq!(simplify_tex("\\sqrt{4}"), "√(4)");
        assert_eq!(simplify_tex("$a \\cdot b$"), "a · b");
        assert_eq!(simplify_tex("\\frac{x^2}{2}"), "(x²)/(2)");
    }
}
