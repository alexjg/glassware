use std::str::FromStr;
use thiserror::Error;

use crate::annotation::{EdgeTypeName, NodeType};
use super::{CompOp, FilterExpr, PathExpr, Quantifier};

#[derive(Error, Debug)]
pub(crate) enum ParseError {
    #[error("Unexpected end of input at position {0}")]
    UnexpectedEof(usize),

    #[error("Unexpected token at position {pos}: expected {expected}, found '{found}'")]
    UnexpectedToken {
        pos: usize,
        expected: String,
        found: String,
    },

    #[error("Invalid identifier at position {pos}: {message}")]
    InvalidIdentifier { pos: usize, message: String },

    #[error("Invalid number at position {pos}")]
    InvalidNumber { pos: usize },

    #[error("Invalid node type '{value}' at position {pos}")]
    InvalidNodeType { pos: usize, value: String },

    #[error("Invalid edge type '{value}' at position {pos}")]
    InvalidEdgeType { pos: usize, value: String },
}

pub struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    pub fn new(input: &'a str) -> Self {
        Parser { input, pos: 0 }
    }

    /// Skip whitespace characters
    fn skip_whitespace(&mut self) {
        while self.pos < self.input.len() && self.input[self.pos..].starts_with(char::is_whitespace) {
            let ch = self.input[self.pos..].chars().next().unwrap();
            self.pos += ch.len_utf8();
        }
    }

    /// Peek at the next character without consuming it
    fn peek(&mut self) -> Option<char> {
        self.skip_whitespace();
        self.input[self.pos..].chars().next()
    }

    /// Peek ahead at a string without consuming it
    fn peek_str(&mut self, len: usize) -> Option<&str> {
        self.skip_whitespace();
        if self.pos + len <= self.input.len() {
            Some(&self.input[self.pos..self.pos + len])
        } else {
            None
        }
    }

    /// Consume a specific character, returning an error if it doesn't match
    fn consume_char(&mut self, expected: char) -> Result<(), ParseError> {
        self.skip_whitespace();
        match self.peek() {
            Some(ch) if ch == expected => {
                self.pos += ch.len_utf8();
                Ok(())
            }
            Some(ch) => Err(ParseError::UnexpectedToken {
                pos: self.pos,
                expected: expected.to_string(),
                found: ch.to_string(),
            }),
            None => Err(ParseError::UnexpectedEof(self.pos)),
        }
    }

    /// Consume a specific string, returning an error if it doesn't match
    fn consume_str(&mut self, expected: &str) -> Result<(), ParseError> {
        self.skip_whitespace();
        if self.input[self.pos..].starts_with(expected) {
            self.pos += expected.len();
            Ok(())
        } else {
            let found = &self.input[self.pos..self.pos + expected.len().min(self.input.len() - self.pos)];
            Err(ParseError::UnexpectedToken {
                pos: self.pos,
                expected: expected.to_string(),
                found: found.to_string(),
            })
        }
    }

    /// Parse an identifier (alphanumeric + underscore, starting with letter/underscore)
    fn parse_identifier(&mut self) -> Result<String, ParseError> {
        self.skip_whitespace();
        let start = self.pos;

        // First character must be alphabetic or underscore
        match self.peek() {
            Some(ch) if ch.is_alphabetic() || ch == '_' => {
                self.pos += ch.len_utf8();
            }
            Some(ch) => {
                return Err(ParseError::InvalidIdentifier {
                    pos: self.pos,
                    message: format!("must start with letter or underscore, found '{}'", ch),
                })
            }
            None => return Err(ParseError::UnexpectedEof(self.pos)),
        }

        // Remaining characters can be alphanumeric or underscore
        while let Some(ch) = self.input[self.pos..].chars().next() {
            if ch.is_alphanumeric() || ch == '_' {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }

        Ok(self.input[start..self.pos].to_string())
    }

    /// Parse a number (unsigned integer)
    fn parse_number(&mut self) -> Result<usize, ParseError> {
        self.skip_whitespace();
        let start = self.pos;

        while let Some(ch) = self.input[self.pos..].chars().next() {
            if ch.is_ascii_digit() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }

        if start == self.pos {
            return Err(ParseError::InvalidNumber { pos: self.pos });
        }

        self.input[start..self.pos]
            .parse()
            .map_err(|_| ParseError::InvalidNumber { pos: start })
    }

    /// Parse a comparison operator
    fn parse_comp_op(&mut self) -> Result<CompOp, ParseError> {
        self.skip_whitespace();

        // Try two-character operators first
        if let Some(s) = self.peek_str(2) {
            let op = match s {
                "==" => Some(CompOp::Eq),
                "!=" => Some(CompOp::Ne),
                "<=" => Some(CompOp::Le),
                ">=" => Some(CompOp::Ge),
                _ => None,
            };
            if let Some(op) = op {
                self.pos += 2;
                return Ok(op);
            }
        }

        // Try single-character operators
        match self.peek() {
            Some('<') => {
                self.pos += 1;
                Ok(CompOp::Lt)
            }
            Some('>') => {
                self.pos += 1;
                Ok(CompOp::Gt)
            }
            Some(ch) => Err(ParseError::UnexpectedToken {
                pos: self.pos,
                expected: "comparison operator (==, !=, <, <=, >, >=)".to_string(),
                found: ch.to_string(),
            }),
            None => Err(ParseError::UnexpectedEof(self.pos)),
        }
    }

    /// Parse: type:IDENT
    fn parse_type_pred(&mut self) -> Result<FilterExpr, ParseError> {
        self.consume_str("type:")?;
        let type_name = self.parse_identifier()?;
        let node_type = NodeType::from_str(&type_name).map_err(|_| ParseError::InvalidNodeType {
            pos: self.pos,
            value: type_name,
        })?;
        Ok(FilterExpr::Type(node_type))
    }

    /// Parse: exists(PATH)
    fn parse_exists(&mut self) -> Result<FilterExpr, ParseError> {
        self.consume_str("exists")?;
        self.consume_char('(')?;
        let path = self.parse_path()?;
        self.consume_char(')')?;
        Ok(FilterExpr::Exists(path))
    }

    /// Parse: count(PATH) OP NUMBER
    fn parse_count(&mut self) -> Result<FilterExpr, ParseError> {
        self.consume_str("count")?;
        self.consume_char('(')?;
        let path = self.parse_path()?;
        self.consume_char(')')?;
        let op = self.parse_comp_op()?;
        let value = self.parse_number()?;
        Ok(FilterExpr::Count(path, op, value))
    }

    /// Parse: (FILTER)
    fn parse_parenthesized(&mut self) -> Result<FilterExpr, ParseError> {
        self.consume_char('(')?;
        let expr = self.parse_or_expr()?;
        self.consume_char(')')?;
        Ok(expr)
    }

    /// Parse path expression: (incoming|outgoing).EDGE_TYPE [(...)] [.PATH]
    fn parse_path(&mut self) -> Result<PathExpr, ParseError> {
        self.skip_whitespace();
        let start_pos = self.pos;

        // Parse direction: incoming or outgoing
        let direction = self.parse_identifier()?;
        let is_incoming = match direction.as_str() {
            "incoming" => true,
            "outgoing" => false,
            _ => {
                return Err(ParseError::UnexpectedToken {
                    pos: start_pos,
                    expected: "incoming or outgoing".to_string(),
                    found: direction,
                })
            }
        };

        // Consume the dot
        self.consume_char('.')?;

        // Parse edge type name
        let edge_name = self.parse_identifier()?;
        let edge_type = EdgeTypeName::from_str(&edge_name).map_err(|_| ParseError::InvalidEdgeType {
            pos: self.pos,
            value: edge_name,
        })?;

        // Optional constraint: (FILTER)
        let constraint = if self.peek() == Some('(') {
            self.consume_char('(')?;
            let filter = self.parse_or_expr()?;
            self.consume_char(')')?;
            Some(Box::new(filter))
        } else {
            None
        };

        // Optional path continuation: .PATH or .any(FILTER) or .all(FILTER)
        let rest = if self.peek() == Some('.') {
            self.consume_char('.')?;

            // Check for quantifiers (any/all)
            let lookahead = self.parse_identifier()?;
            match lookahead.as_str() {
                "any" | "all" => {
                    // This is a quantifier, not a path continuation
                    // Put the identifier AND the dot back by rewinding
                    self.pos -= lookahead.len() + 1;
                    None
                }
                _ => {
                    // This is a path continuation, put the identifier back
                    self.pos -= lookahead.len();
                    Some(Box::new(self.parse_path()?))
                }
            }
        } else {
            None
        };

        if is_incoming {
            Ok(PathExpr::Incoming {
                edge_type,
                constraint,
                rest,
            })
        } else {
            Ok(PathExpr::Outgoing {
                edge_type,
                constraint,
                rest,
            })
        }
    }

    /// Parse primary expression (type_pred, exists, count, parenthesized, or path quantifier)
    fn parse_primary(&mut self) -> Result<FilterExpr, ParseError> {
        self.skip_whitespace();

        // Check for keywords
        if let Some(s) = self.peek_str(5) {
            if s == "type:" {
                return self.parse_type_pred();
            }
        }
        if let Some(s) = self.peek_str(6) {
            if s == "exists" {
                return self.parse_exists();
            }
        }
        if let Some(s) = self.peek_str(5) {
            if s == "count" {
                return self.parse_count();
            }
        }

        // Check for parenthesized expression
        if self.peek() == Some('(') {
            return self.parse_parenthesized();
        }

        // Otherwise, it might be a path quantifier
        // Try to parse PATH.any(FILTER) or PATH.all(FILTER)
        let path = self.parse_path()?;

        // Check for quantifier
        if self.peek() == Some('.') {
            self.consume_char('.')?;
            let quant_name = self.parse_identifier()?;
            let quantifier = match quant_name.as_str() {
                "any" => Quantifier::Any,
                "all" => Quantifier::All,
                _ => {
                    return Err(ParseError::UnexpectedToken {
                        pos: self.pos,
                        expected: "any or all".to_string(),
                        found: quant_name,
                    })
                }
            };
            self.consume_char('(')?;
            let filter = self.parse_or_expr()?;
            self.consume_char(')')?;
            Ok(FilterExpr::Quantifier(path, quantifier, Box::new(filter)))
        } else {
            // Path without quantifier - this is likely a malformed expression
            Err(ParseError::UnexpectedToken {
                pos: self.pos,
                expected: "quantifier (.any or .all) or complete filter expression".to_string(),
                found: "path without quantifier".to_string(),
            })
        }
    }

    /// Parse NOT expression
    fn parse_not_expr(&mut self) -> Result<FilterExpr, ParseError> {
        self.skip_whitespace();

        if let Some(s) = self.peek_str(3) {
            if s == "NOT" {
                self.consume_str("NOT")?;
                let expr = self.parse_not_expr()?;
                return Ok(FilterExpr::Not(Box::new(expr)));
            }
        }

        self.parse_primary()
    }

    /// Parse AND expression (left-to-right)
    fn parse_and_expr(&mut self) -> Result<FilterExpr, ParseError> {
        let mut left = self.parse_not_expr()?;

        loop {
            self.skip_whitespace();
            if let Some(s) = self.peek_str(3) {
                if s == "AND" {
                    self.consume_str("AND")?;
                    let right = self.parse_not_expr()?;
                    left = FilterExpr::And(Box::new(left), Box::new(right));
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        Ok(left)
    }

    /// Parse OR expression (left-to-right)
    fn parse_or_expr(&mut self) -> Result<FilterExpr, ParseError> {
        let mut left = self.parse_and_expr()?;

        loop {
            self.skip_whitespace();
            if let Some(s) = self.peek_str(2) {
                if s == "OR" {
                    self.consume_str("OR")?;
                    let right = self.parse_and_expr()?;
                    left = FilterExpr::Or(Box::new(left), Box::new(right));
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        Ok(left)
    }

    /// Parse a complete filter expression (entry point)
    pub fn parse_filter(&mut self) -> Result<FilterExpr, ParseError> {
        let expr = self.parse_or_expr()?;

        // Ensure we've consumed all input
        self.skip_whitespace();
        if self.pos < self.input.len() {
            return Err(ParseError::UnexpectedToken {
                pos: self.pos,
                expected: "end of input".to_string(),
                found: self.input[self.pos..].chars().next().unwrap().to_string(),
            });
        }

        Ok(expr)
    }
}

/// Parse a filter expression from a string
pub(crate) fn parse_filter(input: &str) -> Result<FilterExpr, ParseError> {
    let mut parser = Parser::new(input);
    parser.parse_filter()
}

/// Parse a path expression from a string (e.g., "outgoing.implements")
pub(crate) fn parse_path(input: &str) -> Result<PathExpr, ParseError> {
    let mut parser = Parser::new(input);
    let path = parser.parse_path()?;

    // Ensure we've consumed all input
    parser.skip_whitespace();
    if parser.pos < parser.input.len() {
        return Err(ParseError::UnexpectedToken {
            pos: parser.pos,
            expected: "end of input".to_string(),
            found: parser.input[parser.pos..].chars().next().unwrap().to_string(),
        });
    }

    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper to check if a filter expression matches a pattern
    enum ExpectedExpr {
        Type,
        Exists,
        Count { op: CompOp, value: usize },
        And,
        Or,
        Not,
        Quantifier { quant: Quantifier },
    }

    impl ExpectedExpr {
        fn matches(&self, expr: &FilterExpr) -> bool {
            match (self, expr) {
                (ExpectedExpr::Type, FilterExpr::Type(_)) => true,
                (ExpectedExpr::Exists, FilterExpr::Exists(_)) => true,
                (ExpectedExpr::Count { op, value }, FilterExpr::Count(_, expr_op, expr_value)) => {
                    op == expr_op && value == expr_value
                }
                (ExpectedExpr::And, FilterExpr::And(_, _)) => true,
                (ExpectedExpr::Or, FilterExpr::Or(_, _)) => true,
                (ExpectedExpr::Not, FilterExpr::Not(_)) => true,
                (ExpectedExpr::Quantifier { quant }, FilterExpr::Quantifier(_, expr_quant, _)) => {
                    quant == expr_quant
                }
                _ => false,
            }
        }
    }

    #[test]
    fn test_parse_valid_filters() {
        let test_cases = [
            ("type:requirement", ExpectedExpr::Type),
            ("exists(incoming.implements)", ExpectedExpr::Exists),
            (
                "count(outgoing.tests) > 2",
                ExpectedExpr::Count {
                    op: CompOp::Gt,
                    value: 2,
                },
            ),
            (
                "type:requirement AND exists(incoming.implements)",
                ExpectedExpr::And,
            ),
            (
                "type:requirement OR type:implementation",
                ExpectedExpr::Or,
            ),
            ("NOT exists(incoming.implements)", ExpectedExpr::Not),
            (
                "(type:requirement OR type:implementation) AND exists(incoming.tests)",
                ExpectedExpr::And,
            ),
            (
                "incoming.implements(type:implementation).any(type:requirement)",
                ExpectedExpr::Quantifier {
                    quant: Quantifier::Any,
                },
            ),
            (
                "outgoing.implements.any(type:requirement)",
                ExpectedExpr::Quantifier {
                    quant: Quantifier::Any,
                },
            ),
            (
                "outgoing.implements.all(type:requirement)",
                ExpectedExpr::Quantifier {
                    quant: Quantifier::All,
                },
            ),
        ];

        for (input, expected) in test_cases {
            let result = parse_filter(input);
            assert!(
                result.is_ok(),
                "Failed to parse '{}': {:?}",
                input,
                result.unwrap_err()
            );
            let expr = result.unwrap();
            assert!(
                expected.matches(&expr),
                "Expression '{}' did not match expected pattern",
                input
            );
        }
    }

    #[test]
    fn test_parse_invalid_filters() {
        let test_cases = [
            "type:",                    // Unexpected EOF
            "invalid syntax here",      // Invalid syntax
            "type:requirement AND",     // Incomplete expression
            "exists(incoming)",         // Missing edge type
            "count(outgoing.tests)",    // Missing comparison
            "outgoing.implements",      // Path without quantifier in primary position
        ];

        for input in test_cases {
            let result = parse_filter(input);
            assert!(result.is_err(), "Expected '{}' to fail parsing", input);
        }
    }
}
