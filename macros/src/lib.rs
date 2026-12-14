//! `view!` for Zberg. M1 subset: intrinsic elements, literal text, `{expr}`
//! interpolation, and no-argument components. Attributes are rejected so that
//! unsupported syntax never silently does nothing.

use proc_macro::TokenStream;
use proc_macro2::{Delimiter, Span, TokenStream as TokenStream2, TokenTree};

#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = TokenStream2::from(input).into_iter().collect();
    let mut parser = Parser { tokens, pos: 0 };
    match parser.parse_root() {
        Ok(ts) => ts.into(),
        Err((span, message)) => syn::Error::new(span, message).to_compile_error().into(),
    }
}

struct Parser {
    tokens: Vec<TokenTree>,
    pos: usize,
}

type ParseError = (Span, String);

impl Parser {
    fn peek(&self) -> Option<&TokenTree> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&TokenTree> {
        self.tokens.get(self.pos + offset)
    }

    fn bump(&mut self) -> Option<TokenTree> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn error(&self, span: Span, message: impl Into<String>) -> ParseError {
        (span, message.into())
    }

    fn expect_punct(&mut self, expected: char) -> Result<(), ParseError> {
        match self.bump() {
            Some(TokenTree::Punct(p)) if p.as_char() == expected => Ok(()),
            Some(other) => Err(self.error(other.span(), format!("expected `{expected}`"))),
            None => Err(self.error(Span::call_site(), format!("expected `{expected}`"))),
        }
    }

    fn parse_root(&mut self) -> Result<TokenStream2, ParseError> {
        let node = self.parse_element()?;
        if let Some(extra) = self.peek() {
            return Err(self.error(extra.span(), "view! accepts exactly one root element"));
        }
        Ok(node)
    }

    fn parse_element(&mut self) -> Result<TokenStream2, ParseError> {
        let open = self
            .peek()
            .map(TokenTree::span)
            .unwrap_or_else(Span::call_site);
        self.expect_punct('<')?;

        let name = match self.bump() {
            Some(TokenTree::Ident(ident)) => ident,
            Some(other) => return Err(self.error(other.span(), "expected an element name")),
            None => return Err(self.error(open, "expected an element name")),
        };
        let name_str = name.to_string();
        let start_span = name.span();

        if self
            .tokens
            .get(self.pos)
            .is_some_and(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == '>'))
        {
            self.bump();
            let children = self.parse_children(&name_str)?;
            return self.build(&name_str, start_span, children, false);
        }

        if self
            .tokens
            .get(self.pos)
            .is_some_and(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == '/'))
        {
            self.bump();
            self.expect_punct('>')?;
            return self.build(&name_str, start_span, Vec::new(), true);
        }

        if let Some(token) = self.peek() {
            return Err(self.error(
                token.span(),
                format!("attributes are not supported in M1 (on `<{name_str}>`)"),
            ));
        }
        Err(self.error(start_span, "unexpected end of input"))
    }

    fn parse_children(&mut self, name: &str) -> Result<Vec<TokenStream2>, ParseError> {
        let mut children = Vec::new();
        loop {
            if self.is_closing_tag() {
                self.bump(); // <
                self.bump(); // /
                let closing = match self.bump() {
                    Some(TokenTree::Ident(ident)) => ident,
                    Some(other) => {
                        return Err(self.error(other.span(), "expected a closing element name"));
                    }
                    None => return Err(self.error(Span::call_site(), "expected a closing tag")),
                };
                if closing != name {
                    return Err(self.error(
                        closing.span(),
                        format!("closing tag `</{}>` does not match `<{name}>`", closing),
                    ));
                }
                self.expect_punct('>')?;
                return Ok(children);
            }

            match self.peek() {
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    children.push(self.parse_element()?);
                }
                Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
                    let group = group.clone();
                    self.bump();
                    let inner = group.stream();
                    children.push(quote_text(inner));
                }
                Some(TokenTree::Literal(literal)) => {
                    let literal = literal.clone();
                    self.bump();
                    let raw = literal.to_string();
                    if !raw.starts_with('"') {
                        return Err(self.error(
                            literal.span(),
                            "text literal must be a string, or use {expr}",
                        ));
                    }
                    children.push(quote_text(TokenStream2::from(TokenTree::Literal(literal))));
                }
                Some(other) => {
                    return Err(self.error(
                        other.span(),
                        "expected an element, a string literal, or {expression}",
                    ));
                }
                None => {
                    return Err(self.error(
                        Span::call_site(),
                        format!("element `<{name}>` is not closed"),
                    ));
                }
            }
        }
    }

    fn is_closing_tag(&self) -> bool {
        matches!(self.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '<')
            && matches!(self.peek_at(1), Some(TokenTree::Punct(p)) if p.as_char() == '/')
    }

    fn build(
        &self,
        name: &str,
        span: Span,
        children: Vec<TokenStream2>,
        self_closing: bool,
    ) -> Result<TokenStream2, ParseError> {
        match name {
            "row" | "column" | "stack" => {
                if self_closing && !children.is_empty() {
                    return Err(self.error(span, "internal parser error"));
                }
                let constructor = match name {
                    "row" => quote::quote!(::zberg_core::view::row()),
                    "column" => quote::quote!(::zberg_core::view::column()),
                    _ => quote::quote!(::zberg_core::view::stack()),
                };
                let mut expr = constructor;
                for child in children {
                    expr = quote::quote!(#expr.child(#child));
                }
                Ok(quote::quote!(#expr.build()))
            }
            "text" => {
                if children.len() != 1 {
                    return Err(
                        self.error(span, "`<text>` takes exactly one string or {expression}")
                    );
                }
                let child = &children[0];
                Ok(quote::quote!(::zberg_core::view::text(#child)))
            }
            "spacer" => {
                if !self_closing {
                    return Err(self.error(span, "`<spacer>` must be self-closing"));
                }
                Ok(quote::quote!(::zberg_core::view::spacer()))
            }
            _ if name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) => {
                if !children.is_empty() {
                    return Err(
                        self.error(span, "components with children are not supported in M1")
                    );
                }
                let ident = proc_macro2::Ident::new(name, span);
                Ok(quote::quote!(#ident()))
            }
            _ => Err(self.error(
                span,
                format!("unknown element `<{name}>`; M1 supports row, column, stack, text, spacer"),
            )),
        }
    }
}

fn quote_text(tokens: TokenStream2) -> TokenStream2 {
    quote::quote!(#tokens)
}
