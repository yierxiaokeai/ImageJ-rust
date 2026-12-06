//! ImageJ macro language: tokenization and scalar expression parsing.
//!
//! This module is intentionally independent of the desktop interface so that
//! language behavior can be checked against the original interpreter.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "第 {} 行：{}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Number(f64),
    String(String),
    Identifier(String),
    Symbol(String),
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
}

/// Tokenize a macro without interpreting it. Line numbers are one-based.
pub fn tokenize(source: &str) -> Result<Vec<Token>, Error> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let (mut i, mut line) = (0, 1);
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            if c == '\n' {
                line += 1;
            }
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let start_line = line;
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            if i + 1 >= chars.len() {
                return Err(Error {
                    line: start_line,
                    message: "块注释未结束".into(),
                });
            }
            i += 2;
            continue;
        }
        let start_line = line;
        let kind = if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            TokenKind::Identifier(chars[start..i].iter().collect())
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            // ImageJ recognizes lowercase 0x followed by a signed-long-sized
            // hexadecimal constant, but treats an invalid suffix as a word.
            if i == start + 1 && chars[start] == '0' && chars.get(i) == Some(&'x') {
                let hex_start = i + 1;
                let mut end = hex_start;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_')
                {
                    end += 1;
                }
                let digits: String = chars[hex_start..end].iter().collect();
                if let Ok(value) = i64::from_str_radix(&digits, 16) {
                    i = end;
                    tokens.push(Token {
                        kind: TokenKind::Number(value as f64),
                        line,
                    });
                    continue;
                }
            }
            if chars.get(i) == Some(&'.') {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let nonzero = chars[start..i]
                .iter()
                .any(|c| c.is_ascii_digit() && *c != '0');
            if nonzero && matches!(chars.get(i), Some('e' | 'E')) {
                i += 1;
                if matches!(chars.get(i), Some('+' | '-')) {
                    i += 1;
                }
                let exponent = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if exponent == i {
                    return Err(Error {
                        line,
                        message: "数字的指数部分缺少数字".into(),
                    });
                }
            }
            let text: String = chars[start..i].iter().collect();
            let number = text.parse().map_err(|_| Error {
                line,
                message: format!("无效数字：{text}"),
            })?;
            TokenKind::Number(number)
        } else if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            let mut text = String::new();
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\n' {
                    return Err(Error {
                        line: start_line,
                        message: "字符串未结束".into(),
                    });
                }
                if chars[i] == '\\' {
                    i += 1;
                    let escaped = *chars.get(i).ok_or_else(|| Error {
                        line: start_line,
                        message: "字符串未结束".into(),
                    })?;
                    text.push(match escaped {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        other => other,
                    });
                } else {
                    text.push(chars[i]);
                }
                i += 1;
            }
            if i == chars.len() {
                return Err(Error {
                    line: start_line,
                    message: "字符串未结束".into(),
                });
            }
            i += 1;
            TokenKind::String(text)
        } else {
            const SYMBOLS: &[&str] = &[
                "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "<<", ">>",
            ];
            let pair: String = chars[i..chars.len().min(i + 2)].iter().collect();
            if SYMBOLS.contains(&pair.as_str()) {
                i += 2;
                TokenKind::Symbol(pair)
            } else if "{}[]();,.+-*/%=<>!&|^?:~".contains(c) {
                i += 1;
                TokenKind::Symbol(c.to_string())
            } else {
                return Err(Error {
                    line,
                    message: format!("无法识别的字符：{c}"),
                });
            }
        };
        tokens.push(Token {
            kind,
            line: start_line,
        });
    }
    tokens.push(Token {
        kind: TokenKind::End,
        line,
    });
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_keep_lines_and_ignore_comments() {
        let tokens = tokenize("var a = 0.5e+2; // comment\n/* test\n */ a += 2;").unwrap();
        assert_eq!(tokens[3].kind, TokenKind::Number(50.0));
        assert_eq!(tokens[5].line, 3);
        assert_eq!(tokens[6].kind, TokenKind::Symbol("+=".into()));
    }

    #[test]
    fn strings_and_errors_have_source_lines() {
        let tokens = tokenize("x=\"中文\\nvalue\";").unwrap();
        assert_eq!(tokens[2].kind, TokenKind::String("中文\nvalue".into()));
        assert_eq!(tokenize("\n/* incomplete").unwrap_err().line, 2);
        assert_eq!(tokenize("\n1e+").unwrap_err().line, 2);
    }

    #[test]
    fn imagej_number_forms() {
        let tokens = tokenize(".5 0xff 1e+2 0e3").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Symbol(".".into()));
        assert_eq!(tokens[1].kind, TokenKind::Number(5.0));
        assert_eq!(tokens[2].kind, TokenKind::Number(255.0));
        assert_eq!(tokens[3].kind, TokenKind::Number(100.0));
        assert_eq!(tokens[4].kind, TokenKind::Number(0.0));
        assert_eq!(tokens[5].kind, TokenKind::Identifier("e3".into()));
    }
}
