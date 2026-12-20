//! Минимальный парсер текстового формата Valve KeyValues (VDF / KeyValues1).
//! Поддерживает кавычки, экранирование, комментарии `//` и `/* */`, BOM.

#[derive(Debug, Clone, PartialEq)]
pub enum VdfValue {
    Str(String),
    Obj(Vec<(String, VdfValue)>),
}

impl VdfValue {
    pub fn get(&self, key: &str) -> Option<&VdfValue> {
        match self {
            VdfValue::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            VdfValue::Str(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            VdfValue::Str(s) => Some(s),
            VdfValue::Obj(_) => None,
        }
    }

    pub fn as_obj(&self) -> Option<&[(String, VdfValue)]> {
        match self {
            VdfValue::Obj(entries) => Some(entries),
            VdfValue::Str(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, VdfValue)] {
        match self {
            VdfValue::Obj(entries) => entries,
            VdfValue::Str(_) => &[],
        }
    }

    pub fn is_obj(&self) -> bool {
        matches!(self, VdfValue::Obj(_))
    }
}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    _src: &'a str,
}

#[derive(Debug, PartialEq)]
enum Tok {
    Open,
    Close,
    Str(String),
    Eof,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        Parser {
            chars: text.chars().collect(),
            pos: 0,
            _src: text,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        loop {
            while let Some(c) = self.peek() {
                if c.is_whitespace() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            // комментарии
            if self.peek() == Some('/') && self.chars.get(self.pos + 1) == Some(&'/') {
                while let Some(c) = self.peek() {
                    self.pos += 1;
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.peek() == Some('/') && self.chars.get(self.pos + 1) == Some(&'*') {
                self.pos += 2;
                while self.pos < self.chars.len() {
                    if self.chars[self.pos] == '*' && self.chars.get(self.pos + 1) == Some(&'/') {
                        self.pos += 2;
                        break;
                    }
                    self.pos += 1;
                }
                continue;
            }
            break;
        }
    }

    fn next_token(&mut self) -> Result<Tok, String> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return Ok(Tok::Eof);
        };
        match c {
            '{' => {
                self.pos += 1;
                Ok(Tok::Open)
            }
            '}' => {
                self.pos += 1;
                Ok(Tok::Close)
            }
            '"' => {
                self.pos += 1;
                let mut s = String::new();
                while let Some(ch) = self.peek() {
                    self.pos += 1;
                    match ch {
                        '"' => return Ok(Tok::Str(s)),
                        '\\' => {
                            if let Some(esc) = self.peek() {
                                self.pos += 1;
                                match esc {
                                    'n' => s.push('\n'),
                                    't' => s.push('\t'),
                                    'r' => s.push('\r'),
                                    '"' => s.push('"'),
                                    '\\' => s.push('\\'),
                                    other => {
                                        s.push('\\');
                                        s.push(other);
                                    }
                                }
                            } else {
                                s.push('\\');
                            }
                        }
                        other => s.push(other),
                    }
                }
                Err("VDF: незакрытая строка".to_string())
            }
            _ => {
                let mut s = String::new();
                while let Some(ch) = self.peek() {
                    if ch.is_whitespace() || matches!(ch, '{' | '}' | '"') {
                        break;
                    }
                    if ch == '/' && self.chars.get(self.pos + 1) == Some(&'/') {
                        break;
                    }
                    s.push(ch);
                    self.pos += 1;
                }
                if s.is_empty() {
                    // неожиданный символ — пропускаем, чтобы не зациклиться
                    self.pos += 1;
                    return self.next_token();
                }
                Ok(Tok::Str(s))
            }
        }
    }

    fn parse_obj(&mut self, top_level: bool) -> Result<VdfValue, String> {
        let mut entries: Vec<(String, VdfValue)> = Vec::new();
        loop {
            let tok = self.next_token()?;
            match tok {
                Tok::Eof => {
                    if top_level {
                        return Ok(VdfValue::Obj(entries));
                    }
                    return Err("VDF: неожиданный конец файла (ожидалась '}')".to_string());
                }
                Tok::Close => {
                    if top_level {
                        return Err("VDF: лишняя '}'".to_string());
                    }
                    return Ok(VdfValue::Obj(entries));
                }
                Tok::Open => return Err("VDF: неожиданная '{'".to_string()),
                Tok::Str(key) => {
                    // значение: либо объект, либо строка
                    let val_tok = self.next_token()?;
                    let value = match val_tok {
                        Tok::Open => self.parse_obj(false)?,
                        Tok::Str(v) => VdfValue::Str(v),
                        Tok::Close => return Err(format!("VDF: ключ '{key}' без значения")),
                        Tok::Eof => return Err(format!("VDF: ключ '{key}' без значения (конец файла)")),
                    };
                    // как dict в Python: повтор ключа перезаписывает значение
                    if let Some(existing) = entries.iter_mut().find(|(k, _)| *k == key) {
                        existing.1 = value;
                    } else {
                        entries.push((key, value));
                    }
                }
            }
        }
    }
}

pub fn parse(text: &str) -> Result<VdfValue, String> {
    let mut p = Parser::new(text);
    p.parse_obj(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let v = parse("\"a\"\n{\n \"b\" \"c\"\n \"d\" { \"e\" \"f\" }\n}\n").unwrap();
        assert_eq!(v.get("a").unwrap().get("b").unwrap().as_str(), Some("c"));
        assert_eq!(v.get("a").unwrap().get("d").unwrap().get("e").unwrap().as_str(), Some("f"));
    }

    #[test]
    fn unquoted_and_comments() {
        let v = parse("// hi\nkey value\nkey2 { k v }").unwrap();
        assert_eq!(v.get("key").unwrap().as_str(), Some("value"));
        assert_eq!(v.get("key2").unwrap().get("k").unwrap().as_str(), Some("v"));
    }
}
