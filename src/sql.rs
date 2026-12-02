//! The supported SQL subset and its translation to the engine's query objects.

use crate::{
    data::{Catalog, Value},
    error::EngineError,
    query::{ColumnRef, Filter, Join, Query, Source},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementMode {
    Select,
    Explain,
    Analyze,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Statement {
    pub mode: StatementMode,
    pub query: Query,
}

#[derive(Debug, PartialEq, Eq)]
enum Token<'a> {
    Word(&'a str),
    Number(&'a str),
    Text(String),
    Symbol(u8),
    End,
}

struct Parser<'a> {
    sql: &'a str,
    cursor: usize,
    offset: usize,
    token: Token<'a>,
}

pub fn parse(catalog: &Catalog, sql: &str) -> Result<Statement, EngineError> {
    let mut parser = Parser {
        sql,
        cursor: 0,
        offset: 0,
        token: Token::End,
    };
    parser.advance()?;
    let mode = if parser.keyword("EXPLAIN")? {
        if parser.keyword("ANALYZE")? {
            StatementMode::Analyze
        } else {
            StatementMode::Explain
        }
    } else {
        StatementMode::Select
    };
    parser.require_keyword("SELECT")?;
    let mut projection = vec![parser.column()?];
    while parser.symbol(b',')? {
        projection.push(parser.column()?);
    }
    parser.require_keyword("FROM")?;
    let from = parser.source()?;
    let mut sources = vec![from.clone()];
    let mut joins = Vec::new();
    while parser.keyword("INNER")? || parser.at_keyword("JOIN") {
        parser.require_keyword("JOIN")?;
        let source = parser.source()?;
        if sources.iter().any(|prior| prior.alias == source.alias) {
            return Err(EngineError::DuplicateAlias(source.alias));
        }
        sources.push(source.clone());
        parser.require_keyword("ON")?;
        let left = resolve(catalog, &sources, parser.column()?)?;
        parser.require_symbol(b'=')?;
        let right = resolve(catalog, &sources, parser.column()?)?;
        joins.push(Join {
            source,
            left,
            right,
        });
    }
    let mut filters = Vec::new();
    if parser.keyword("WHERE")? {
        loop {
            let (column, literal) = if matches!(parser.token, Token::Number(_) | Token::Text(_)) {
                let literal = parser.literal()?;
                parser.require_symbol(b'=')?;
                (parser.column()?, literal)
            } else {
                let column = parser.column()?;
                parser.require_symbol(b'=')?;
                (column, parser.literal()?)
            };
            filters.push(Filter {
                column: resolve(catalog, &sources, column)?,
                literal,
            });
            if !parser.keyword("AND")? {
                break;
            }
        }
    }
    parser.symbol(b';')?;
    if parser.token != Token::End {
        return Err(parser.error("unexpected clause or extra statement"));
    }
    let projection = projection
        .into_iter()
        .map(|column| resolve(catalog, &sources, column))
        .collect::<Result<_, _>>()?;
    Ok(Statement {
        mode,
        query: Query {
            from,
            joins,
            filters,
            projection,
        },
    })
}

struct Name<'a> {
    alias: Option<&'a str>,
    column: &'a str,
    offset: usize,
}

fn resolve(
    catalog: &Catalog,
    sources: &[Source],
    name: Name<'_>,
) -> Result<ColumnRef, EngineError> {
    if let Some(alias) = name.alias {
        // The shared binder validates qualified references and their types.
        return Ok(ColumnRef::new(alias, name.column));
    }

    let mut found = None;
    for source in sources {
        let table = catalog.table(&source.table)?;
        if table
            .schema()
            .columns()
            .iter()
            .any(|column| column.name == name.column)
        {
            if found.is_some() {
                return Err(EngineError::Sql {
                    offset: name.offset,
                    reason: format!("ambiguous column {}", name.column),
                });
            }
            found = Some(ColumnRef::new(&source.alias, name.column));
        }
    }
    found.ok_or_else(|| EngineError::Sql {
        offset: name.offset,
        reason: format!("unknown column {}", name.column),
    })
}

impl<'a> Parser<'a> {
    fn error(&self, reason: impl Into<String>) -> EngineError {
        EngineError::Sql {
            offset: self.offset,
            reason: reason.into(),
        }
    }

    fn advance(&mut self) -> Result<(), EngineError> {
        let bytes = self.sql.as_bytes();
        loop {
            while bytes.get(self.cursor).is_some_and(u8::is_ascii_whitespace) {
                self.cursor += 1;
            }
            let remaining = &bytes[self.cursor..];
            if remaining.starts_with(b"--") {
                self.cursor += remaining
                    .iter()
                    .position(|&byte| matches!(byte, b'\r' | b'\n'))
                    .unwrap_or(remaining.len());
            } else {
                break;
            }
        }
        self.offset = self.cursor;
        let Some(&first) = bytes.get(self.cursor) else {
            self.token = Token::End;
            return Ok(());
        };
        self.cursor += 1;
        self.token = match first {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                while bytes.get(self.cursor).is_some_and(|&byte| word_byte(byte)) {
                    self.cursor += 1;
                }
                Token::Word(&self.sql[self.offset..self.cursor])
            }
            b'0'..=b'9' | b'-' | b'+' => {
                while bytes.get(self.cursor).is_some_and(u8::is_ascii_digit) {
                    self.cursor += 1;
                }
                Token::Number(&self.sql[self.offset..self.cursor])
            }
            b'\'' => {
                let mut text = String::new();
                loop {
                    let tail = &self.sql[self.cursor..];
                    let Some(end) = tail.find('\'') else {
                        return Err(self.error("unterminated string literal"));
                    };
                    text.push_str(&tail[..end]);
                    self.cursor += end + 1;
                    if bytes.get(self.cursor) != Some(&b'\'') {
                        break;
                    }
                    text.push('\'');
                    self.cursor += 1;
                }
                Token::Text(text)
            }
            b'.' | b',' | b'=' | b';' => Token::Symbol(first),
            _ => return Err(self.error("unsupported character or operator")),
        };
        Ok(())
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        matches!(self.token, Token::Word(word) if word.eq_ignore_ascii_case(keyword))
    }

    fn keyword(&mut self, keyword: &str) -> Result<bool, EngineError> {
        if self.at_keyword(keyword) {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn require_keyword(&mut self, keyword: &str) -> Result<(), EngineError> {
        if self.keyword(keyword)? {
            Ok(())
        } else {
            Err(self.error(format!("expected {keyword}")))
        }
    }

    fn symbol(&mut self, symbol: u8) -> Result<bool, EngineError> {
        if self.token == Token::Symbol(symbol) {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn require_symbol(&mut self, symbol: u8) -> Result<(), EngineError> {
        if self.symbol(symbol)? {
            Ok(())
        } else {
            Err(self.error(format!("expected {}", char::from(symbol))))
        }
    }

    fn identifier(&mut self) -> Result<&'a str, EngineError> {
        if let Token::Word(word) = self.token
            && !reserved(word)
        {
            self.advance()?;
            Ok(word)
        } else {
            Err(self.error("expected an unquoted identifier"))
        }
    }

    fn source(&mut self) -> Result<Source, EngineError> {
        let table = self.identifier()?;
        let explicit_alias = self.keyword("AS")?;
        let alias = if explicit_alias || matches!(self.token, Token::Word(word) if !reserved(word))
        {
            self.identifier()?
        } else {
            table
        };
        Ok(Source::new(table, alias))
    }

    fn column(&mut self) -> Result<Name<'a>, EngineError> {
        let offset = self.offset;
        let first = self.identifier()?;
        let (alias, column) = if self.symbol(b'.')? {
            (Some(first), self.identifier()?)
        } else {
            (None, first)
        };
        Ok(Name {
            alias,
            column,
            offset,
        })
    }

    fn literal(&mut self) -> Result<Value, EngineError> {
        let value = match std::mem::replace(&mut self.token, Token::End) {
            Token::Text(text) => Value::Text(text),
            Token::Number(number) => Value::Int64(
                number
                    .parse()
                    .map_err(|_| self.error("expected a signed 64-bit integer"))?,
            ),
            _ => {
                return Err(
                    self.error("expected an integer or string literal; NULL is unsupported")
                );
            }
        };
        self.advance()?;
        Ok(value)
    }
}

fn word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub(crate) fn is_identifier(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
        && name.bytes().all(word_byte)
        && !reserved(name)
}

fn reserved(word: &str) -> bool {
    [
        "SELECT",
        "FROM",
        "AS",
        "INNER",
        "JOIN",
        "ON",
        "WHERE",
        "AND",
        "EXPLAIN",
        "ANALYZE",
        "LEFT",
        "RIGHT",
        "FULL",
        "OUTER",
        "CROSS",
        "NATURAL",
        "USING",
        "OR",
        "NULL",
        "NOT",
        "DISTINCT",
        "ORDER",
        "GROUP",
        "BY",
        "LIMIT",
        "OFFSET",
        "UNION",
        "HAVING",
        "FETCH",
        "INTERSECT",
        "EXCEPT",
        "WINDOW",
        "FOR",
        "TABLESAMPLE",
    ]
    .iter()
    .any(|keyword| word.eq_ignore_ascii_case(keyword))
}
