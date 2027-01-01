//! Pure-Rust bounded LaTeX math AST parser & Palette-aware egui box-layout painter.

use crate::*;

pub(crate) const LATEX_MAX_AST_NODES: usize = 512;
pub(crate) const LATEX_MAX_DEPTH: usize = 32;
pub(crate) const LATEX_MAX_TOKENS: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum MatrixKind {
    Plain,
    Parens,
    Brackets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum AccentKind {
    Hat,
    Bar,
    Vec,
    Tilde,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum LatexTextStyle {
    Text,
    Bold,
    Italic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum LatexNode {
    Text(String),
    Symbol(String),
    Frac {
        num: Vec<LatexNode>,
        den: Vec<LatexNode>,
    },
    Sqrt {
        index: Option<Vec<LatexNode>>,
        body: Vec<LatexNode>,
    },
    Script {
        base: Vec<LatexNode>,
        sub: Option<Vec<LatexNode>>,
        sup: Option<Vec<LatexNode>>,
    },
    Delimited {
        left: String,
        right: String,
        body: Vec<LatexNode>,
    },
    Matrix {
        kind: MatrixKind,
        rows: Vec<Vec<Vec<LatexNode>>>,
    },
    Accent {
        kind: AccentKind,
        body: Vec<LatexNode>,
    },
    Styled {
        style: LatexTextStyle,
        body: Vec<LatexNode>,
    },
    BigOp {
        symbol: String,
        sub: Option<Vec<LatexNode>>,
        sup: Option<Vec<LatexNode>>,
    },
    Group(Vec<LatexNode>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct LatexDocument {
    pub(crate) nodes: Vec<LatexNode>,
    pub(crate) display_mode: bool,
    pub(crate) error: Option<String>,
    pub(crate) raw: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Command(String),
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Caret,
    Underscore,
    Amp,
    DoubleBackslash,
    Char(char),
}

fn tokenize_latex(source: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let bytes = source.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if tokens.len() >= LATEX_MAX_TOKENS {
            return Err(format!(
                "Math expression exceeds {LATEX_MAX_TOKENS} tokens."
            ));
        }
        let rest = &source[i..];
        let Some(ch) = rest.chars().next() else {
            break;
        };
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        match ch {
            '{' => {
                tokens.push(Token::LBrace);
                i += 1;
            }
            '}' => {
                tokens.push(Token::RBrace);
                i += 1;
            }
            '[' => {
                tokens.push(Token::LBracket);
                i += 1;
            }
            ']' => {
                tokens.push(Token::RBracket);
                i += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            '_' => {
                tokens.push(Token::Underscore);
                i += 1;
            }
            '&' => {
                tokens.push(Token::Amp);
                i += 1;
            }
            '\\' => {
                let after = &rest[1..];
                if let Some(next_ch) = after.chars().next() {
                    if next_ch == '\\' {
                        tokens.push(Token::DoubleBackslash);
                        i += 2;
                    } else if next_ch.is_ascii_alphabetic() {
                        let end = after
                            .find(|c: char| !c.is_ascii_alphabetic())
                            .unwrap_or(after.len());
                        tokens.push(Token::Command(after[..end].to_owned()));
                        i += 1 + end;
                    } else {
                        tokens.push(Token::Command(next_ch.to_string()));
                        i += 1 + next_ch.len_utf8();
                    }
                } else {
                    tokens.push(Token::Command(String::new()));
                    i += 1;
                }
            }
            _ => {
                tokens.push(Token::Char(ch));
                i += ch.len_utf8();
            }
        }
    }
    Ok(tokens)
}

fn map_tex_symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        // Lowercase Greek
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ϵ",
        "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "varkappa" => "ϰ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "omicron" => "ο",
        "pi" => "π",
        "varpi" => "ϖ",
        "rho" => "ρ",
        "varrho" => "ϱ",
        "sigma" => "σ",
        "varsigma" => "ς",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "ϕ",
        "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        // Uppercase Greek
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        // Relations & operators
        "le" | "leq" => "≤",
        "ge" | "geq" => "≥",
        "neq" | "ne" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "propto" => "∝",
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "div" => "÷",
        "cdot" => "·",
        "ast" => "∗",
        "star" => "⋆",
        "circ" => "∘",
        "bullet" => "•",
        "infty" => "∞",
        "to" | "rightarrow" => "→",
        "leftarrow" => "←",
        "leftrightarrow" => "↔",
        "Rightarrow" | "implies" => "⇒",
        "Leftarrow" => "⇐",
        "Leftrightarrow" | "iff" => "⇔",
        "mapsto" => "↦",
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "supset" => "⊃",
        "supseteq" => "⊇",
        "cup" => "∪",
        "cap" => "∩",
        "setminus" => "∖",
        "emptyset" | "varnothing" => "∅",
        "forall" => "∀",
        "exists" => "∃",
        "nexists" => "∄",
        "neg" | "lnot" => "¬",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "partial" => "∂",
        "nabla" => "∇",
        "hbar" => "ℏ",
        "ell" => "ℓ",
        "Re" => "ℜ",
        "Im" => "ℑ",
        "aleph" => "ℵ",
        "angle" => "∠",
        "perp" => "⊥",
        "parallel" => "∥",
        "dots" | "ldots" => "…",
        "cdots" => "⋯",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "{" => "{",
        "}" => "}",
        "|" => "‖",
        "%" => "%",
        "$" => "$",
        "_" => "_",
        "&" => "&",
        "#" => "#",
        "," | ";" | ":" => " ",
        "quad" => "  ",
        "qquad" => "    ",
        "!" => "",
        // Standard named math functions
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "cot" => "cot",
        "sec" => "sec",
        "csc" => "csc",
        "arcsin" => "arcsin",
        "arccos" => "arccos",
        "arctan" => "arctan",
        "sinh" => "sinh",
        "cosh" => "cosh",
        "tanh" => "tanh",
        "log" => "log",
        "ln" => "ln",
        "exp" => "exp",
        "det" => "det",
        "dim" => "dim",
        "ker" => "ker",
        "arg" => "arg",
        "deg" => "deg",
        "gcd" => "gcd",
        "Pr" => "Pr",
        "mod" | "bmod" => "mod",
        _ => return None,
    })
}

fn big_op_symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "sum" => "∑",
        "prod" => "∏",
        "coprod" => "∐",
        "int" => "∫",
        "iint" => "∬",
        "iiint" => "∭",
        "oint" => "∮",
        "bigcup" => "⋃",
        "bigcap" => "⋂",
        "bigoplus" => "⨁",
        "bigotimes" => "⨂",
        "lim" => "lim",
        "limsup" => "lim sup",
        "liminf" => "lim inf",
        "sup" => "sup",
        "inf" => "inf",
        "max" => "max",
        "min" => "min",
        _ => return None,
    })
}

struct LatexParser<'a> {
    tokens: &'a [Token],
    pos: usize,
    node_count: usize,
    depth: usize,
    error: Option<String>,
}

impl<'a> LatexParser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            node_count: 0,
            depth: 0,
            error: None,
        }
    }

    fn enter_depth(&mut self) -> bool {
        if self.depth >= LATEX_MAX_DEPTH {
            self.fail(format!(
                "Math expression exceeds maximum nesting depth ({LATEX_MAX_DEPTH})."
            ));
            return false;
        }
        self.depth += 1;
        true
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn count_node(&mut self) -> bool {
        if self.node_count >= LATEX_MAX_AST_NODES {
            if self.error.is_none() {
                self.error = Some(format!(
                    "Math expression exceeds {LATEX_MAX_AST_NODES} AST nodes."
                ));
            }
            return false;
        }
        self.node_count += 1;
        true
    }

    fn fail(&mut self, msg: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some(msg.into());
        }
    }

    fn parse_sequence(&mut self, stop: StopCondition) -> Vec<LatexNode> {
        if !self.enter_depth() {
            return Vec::new();
        }
        let mut out = Vec::new();
        while self.error.is_none() {
            let Some(tok) = self.peek() else {
                break;
            };
            match (&stop, tok) {
                (StopCondition::RBrace, Token::RBrace) => break,
                (StopCondition::RBracket, Token::RBracket) => break,
                (StopCondition::RightCmd, Token::Command(c)) if c == "right" => break,
                (StopCondition::EnvEnd, Token::Command(c)) if c == "end" => break,
                (StopCondition::EnvEnd, Token::Amp | Token::DoubleBackslash) => break,
                (StopCondition::Eof, Token::RBrace) => {
                    self.fail("Unmatched '}' in math expression.");
                    self.bump();
                    continue;
                }
                _ => {}
            }
            if !self.count_node() {
                break;
            }
            if let Some(node) = self.parse_atom_with_scripts() {
                merge_or_push_node(&mut out, node);
            }
        }
        self.leave_depth();
        out
    }

    fn parse_required_arg(&mut self) -> Vec<LatexNode> {
        if !self.enter_depth() {
            return Vec::new();
        }
        let out = match self.peek() {
            Some(Token::LBrace) => {
                self.bump();
                let inner = self.parse_sequence(StopCondition::RBrace);
                if matches!(self.peek(), Some(Token::RBrace)) {
                    self.bump();
                } else {
                    self.fail("Unclosed '{' in math expression.");
                }
                inner
            }
            Some(_) => {
                if let Some(node) = self.parse_primary_atom() {
                    vec![node]
                } else {
                    Vec::new()
                }
            }
            None => {
                self.fail("Expected math argument.");
                Vec::new()
            }
        };
        self.leave_depth();
        out
    }

    fn parse_plain_group_string(&mut self) -> String {
        if !matches!(self.peek(), Some(Token::LBrace)) {
            return String::new();
        }
        self.bump();
        let mut s = String::new();
        while let Some(tok) = self.peek() {
            match tok {
                Token::RBrace => {
                    self.bump();
                    return s;
                }
                Token::Char(c) => {
                    s.push(*c);
                    self.bump();
                }
                Token::Command(cmd) => {
                    if let Some(mapped) = map_tex_symbol(cmd) {
                        s.push_str(mapped);
                    } else {
                        s.push('\\');
                        s.push_str(cmd);
                    }
                    self.bump();
                }
                _ => {
                    self.bump();
                }
            }
        }
        self.fail("Unclosed '{' in text/environment name.");
        s
    }

    fn parse_delimiter_token(&mut self) -> String {
        match self.bump() {
            Some(Token::Char('.')) => String::new(),
            Some(Token::Char(c)) => c.to_string(),
            Some(Token::LBracket) => "[".to_owned(),
            Some(Token::RBracket) => "]".to_owned(),
            Some(Token::Command(c)) => map_tex_symbol(c).unwrap_or(c).to_owned(),
            _ => {
                self.fail("Missing delimiter after \\left or \\right.");
                String::new()
            }
        }
    }

    fn parse_atom_with_scripts(&mut self) -> Option<LatexNode> {
        let base_node = self.parse_primary_atom()?;
        let mut sub: Option<Vec<LatexNode>> = None;
        let mut sup: Option<Vec<LatexNode>> = None;

        for _ in 0..2 {
            match self.peek() {
                Some(Token::Underscore) if sub.is_none() => {
                    self.bump();
                    sub = Some(self.parse_required_arg());
                }
                Some(Token::Caret) if sup.is_none() => {
                    self.bump();
                    sup = Some(self.parse_required_arg());
                }
                _ => break,
            }
        }

        if sub.is_none() && sup.is_none() {
            return Some(base_node);
        }
        match base_node {
            LatexNode::BigOp { symbol, .. } => Some(LatexNode::BigOp { symbol, sub, sup }),
            other => Some(LatexNode::Script {
                base: vec![other],
                sub,
                sup,
            }),
        }
    }

    fn parse_primary_atom(&mut self) -> Option<LatexNode> {
        if self.error.is_some() || !self.count_node() || !self.enter_depth() {
            return None;
        }
        let Some(tok) = self.bump().cloned() else {
            self.leave_depth();
            return None;
        };
        let node = match tok {
            Token::LBrace => {
                let inner = self.parse_sequence(StopCondition::RBrace);
                if matches!(self.peek(), Some(Token::RBrace)) {
                    self.bump();
                } else {
                    self.fail("Unclosed '{' in math expression.");
                }
                Some(LatexNode::Group(inner))
            }
            Token::RBrace => {
                self.fail("Unexpected '}' in math expression.");
                None
            }
            Token::LBracket => Some(LatexNode::Text("[".to_owned())),
            Token::RBracket => Some(LatexNode::Text("]".to_owned())),
            Token::Amp => Some(LatexNode::Text(" ".to_owned())),
            Token::DoubleBackslash => Some(LatexNode::Text("\n".to_owned())),
            Token::Caret | Token::Underscore => {
                self.fail("Missing base before subscript/superscript.");
                let arg = self.parse_required_arg();
                Some(LatexNode::Group(arg))
            }
            Token::Char(ch) => Some(LatexNode::Text(ch.to_string())),
            Token::Command(cmd) => self.parse_command(&cmd),
        };
        self.leave_depth();
        node
    }

    fn parse_command(&mut self, cmd: &str) -> Option<LatexNode> {
        match cmd {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let num = self.parse_required_arg();
                let den = self.parse_required_arg();
                Some(LatexNode::Frac { num, den })
            }
            "sqrt" => {
                let index = if matches!(self.peek(), Some(Token::LBracket)) {
                    self.bump();
                    let idx_nodes = self.parse_sequence(StopCondition::RBracket);
                    if matches!(self.peek(), Some(Token::RBracket)) {
                        self.bump();
                    } else {
                        self.fail("Unclosed '[' in \\sqrt.");
                    }
                    Some(idx_nodes)
                } else {
                    None
                };
                let body = self.parse_required_arg();
                Some(LatexNode::Sqrt { index, body })
            }
            "left" => {
                let left = self.parse_delimiter_token();
                let body = self.parse_sequence(StopCondition::RightCmd);
                if matches!(self.peek(), Some(Token::Command(c)) if c == "right") {
                    self.bump();
                    let right = self.parse_delimiter_token();
                    Some(LatexNode::Delimited { left, right, body })
                } else {
                    self.fail("Missing \\right matching \\left.");
                    Some(LatexNode::Delimited {
                        left,
                        right: String::new(),
                        body,
                    })
                }
            }
            "right" => {
                self.fail("Unexpected \\right without \\left.");
                let _ = self.parse_delimiter_token();
                None
            }
            "begin" => {
                let env = self.parse_plain_group_string();
                let (kind, extra_delim) = match env.as_str() {
                    "matrix" | "smallmatrix" | "aligned" | "align" | "gather" => {
                        (MatrixKind::Plain, None)
                    }
                    "pmatrix" => (MatrixKind::Parens, None),
                    "bmatrix" => (MatrixKind::Brackets, None),
                    "vmatrix" => (MatrixKind::Plain, Some(("|", "|"))),
                    "Vmatrix" => (MatrixKind::Plain, Some(("‖", "‖"))),
                    "cases" => (MatrixKind::Plain, Some(("{", ""))),
                    other => {
                        self.fail(format!("Unsupported TeX environment: \\begin{{{other}}}"));
                        (MatrixKind::Plain, None)
                    }
                };
                let mut rows: Vec<Vec<Vec<LatexNode>>> = Vec::new();
                let mut current_row: Vec<Vec<LatexNode>> = Vec::new();
                loop {
                    if !self.count_node() {
                        break;
                    }
                    let cell = self.parse_sequence(StopCondition::EnvEnd);
                    current_row.push(cell);
                    match self.peek() {
                        Some(Token::Amp) => {
                            self.bump();
                        }
                        Some(Token::DoubleBackslash) => {
                            self.bump();
                            rows.push(std::mem::take(&mut current_row));
                        }
                        Some(Token::Command(c)) if c == "end" => {
                            self.bump();
                            let end_env = self.parse_plain_group_string();
                            if end_env != env {
                                self.fail(format!(
                                    "Mismatched environment: \\begin{{{env}}} closed by \\end{{{end_env}}}."
                                ));
                            }
                            if !current_row.is_empty() {
                                rows.push(current_row);
                            }
                            break;
                        }
                        None => {
                            self.fail(format!("Unclosed environment \\begin{{{env}}}."));
                            if !current_row.is_empty() {
                                rows.push(current_row);
                            }
                            break;
                        }
                        _ => break,
                    }
                }
                let mat = LatexNode::Matrix { kind, rows };
                if let Some((left, right)) = extra_delim {
                    Some(LatexNode::Delimited {
                        left: left.to_owned(),
                        right: right.to_owned(),
                        body: vec![mat],
                    })
                } else {
                    Some(mat)
                }
            }
            "end" => {
                self.fail("Unexpected \\end without \\begin.");
                let _ = self.parse_plain_group_string();
                None
            }
            "hat" | "widehat" => Some(LatexNode::Accent {
                kind: AccentKind::Hat,
                body: self.parse_required_arg(),
            }),
            "bar" | "overline" => Some(LatexNode::Accent {
                kind: AccentKind::Bar,
                body: self.parse_required_arg(),
            }),
            "vec" | "overrightarrow" => Some(LatexNode::Accent {
                kind: AccentKind::Vec,
                body: self.parse_required_arg(),
            }),
            "tilde" | "widetilde" => Some(LatexNode::Accent {
                kind: AccentKind::Tilde,
                body: self.parse_required_arg(),
            }),
            "text" | "textrm" | "mathrm" | "operatorname" => Some(LatexNode::Styled {
                style: LatexTextStyle::Text,
                body: self.parse_required_arg(),
            }),
            "mathbf" | "boldsymbol" | "bm" => Some(LatexNode::Styled {
                style: LatexTextStyle::Bold,
                body: self.parse_required_arg(),
            }),
            "mathit" | "mathcal" | "mathbb" => Some(LatexNode::Styled {
                style: LatexTextStyle::Italic,
                body: self.parse_required_arg(),
            }),
            _ => {
                if let Some(sym) = big_op_symbol(cmd) {
                    return Some(LatexNode::BigOp {
                        symbol: sym.to_owned(),
                        sub: None,
                        sup: None,
                    });
                }
                if let Some(sym) = map_tex_symbol(cmd) {
                    return Some(LatexNode::Symbol(sym.to_owned()));
                }
                Some(LatexNode::Text(format!("\\{cmd}")))
            }
        }
    }
}

enum StopCondition {
    Eof,
    RBrace,
    RBracket,
    RightCmd,
    EnvEnd,
}

fn merge_or_push_node(out: &mut Vec<LatexNode>, node: LatexNode) {
    if let (Some(LatexNode::Text(prev)), LatexNode::Text(next)) = (out.last_mut(), &node) {
        if !prev.contains('\n') && !next.contains('\n') {
            prev.push_str(next);
            return;
        }
    }
    out.push(node);
}

#[allow(dead_code)]
pub(crate) fn parse_latex(source: &str, display_mode: bool) -> LatexDocument {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return LatexDocument {
            nodes: Vec::new(),
            display_mode,
            error: Some("Empty math expression.".to_owned()),
            raw: source.to_owned(),
        };
    }
    let tokens = match tokenize_latex(trimmed) {
        Ok(tokens) => tokens,
        Err(err) => {
            return LatexDocument {
                nodes: Vec::new(),
                display_mode,
                error: Some(err),
                raw: source.to_owned(),
            };
        }
    };
    let mut parser = LatexParser::new(&tokens);
    let nodes = parser.parse_sequence(StopCondition::Eof);
    LatexDocument {
        nodes,
        display_mode,
        error: parser.error,
        raw: source.to_owned(),
    }
}

// --- Recursive Box-Layout Engine & Vector Painting ---

enum BoxKind {
    Galley {
        galley: Arc<egui::Galley>,
        color: Color32,
    },
    Row(Vec<PlacedChild>),
    Frac {
        num: Box<LatexBox>,
        den: Box<LatexBox>,
        bar_y: f32,
        rule_color: Color32,
    },
    Sqrt {
        index: Option<Box<LatexBox>>,
        body: Box<LatexBox>,
        radical_w: f32,
        index_x: f32,
        body_x: f32,
        color: Color32,
    },
    Script {
        base: Box<LatexBox>,
        sub: Option<Box<LatexBox>>,
        sup: Option<Box<LatexBox>>,
        sub_offset: egui::Vec2,
        sup_offset: egui::Vec2,
    },
    BigOp {
        op: Arc<egui::Galley>,
        op_color: Color32,
        sub: Option<Box<LatexBox>>,
        sup: Option<Box<LatexBox>>,
        op_x: f32,
        sub_pos: egui::Vec2,
        sup_pos: egui::Vec2,
    },
    Delimited {
        left: String,
        right: String,
        body: Box<LatexBox>,
        left_w: f32,
        right_w: f32,
        color: Color32,
    },
    Matrix {
        kind: MatrixKind,
        cells: Vec<Vec<(LatexBox, f32, f32)>>,
        delim_w: f32,
        axis_shift: f32,
        color: Color32,
    },
    Accent {
        kind: AccentKind,
        body: Box<LatexBox>,
        accent_h: f32,
        color: Color32,
    },
}

struct PlacedChild {
    offset_x: f32,
    boxed: LatexBox,
}

struct LatexBox {
    width: f32,
    ascent: f32,
    descent: f32,
    kind: BoxKind,
}

impl LatexBox {
    fn height(&self) -> f32 {
        self.ascent + self.descent
    }
}

fn layout_text_box(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    style: Option<LatexTextStyle>,
    color: Color32,
) -> LatexBox {
    let mut job = LayoutJob::default();
    let mut rich = RichText::new(text).size(size).color(color);
    match style {
        Some(LatexTextStyle::Bold) => rich = rich.strong(),
        Some(LatexTextStyle::Italic) => rich = rich.italics(),
        Some(LatexTextStyle::Text) | None => {}
    }
    rich.append_to(
        &mut job,
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::LEFT,
    );
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let sz = galley.size();
    let ascent = sz.y * 0.78;
    let descent = (sz.y - ascent).max(2.0);
    LatexBox {
        width: sz.x,
        ascent,
        descent,
        kind: BoxKind::Galley { galley, color },
    }
}

fn measure_sequence(
    ui: &egui::Ui,
    nodes: &[LatexNode],
    size: f32,
    style: Option<LatexTextStyle>,
    display_mode: bool,
    palette: &Palette,
    depth: usize,
) -> LatexBox {
    if nodes.is_empty() || depth >= LATEX_MAX_DEPTH {
        return LatexBox {
            width: 4.0,
            ascent: size * 0.7,
            descent: size * 0.2,
            kind: BoxKind::Row(Vec::new()),
        };
    }
    let mut x = 0.0f32;
    let mut max_ascent = size * 0.65;
    let mut max_descent = size * 0.22;
    let mut children = Vec::with_capacity(nodes.len());
    for (idx, node) in nodes.iter().enumerate() {
        if idx > 0 {
            x += size * 0.08;
        }
        let child = measure_node(ui, node, size, style, display_mode, palette, depth + 1);
        max_ascent = max_ascent.max(child.ascent);
        max_descent = max_descent.max(child.descent);
        let cw = child.width;
        children.push(PlacedChild {
            offset_x: x,
            boxed: child,
        });
        x += cw;
    }
    LatexBox {
        width: x.max(1.0),
        ascent: max_ascent,
        descent: max_descent,
        kind: BoxKind::Row(children),
    }
}

fn measure_node(
    ui: &egui::Ui,
    node: &LatexNode,
    size: f32,
    style: Option<LatexTextStyle>,
    display_mode: bool,
    palette: &Palette,
    depth: usize,
) -> LatexBox {
    if depth >= LATEX_MAX_DEPTH {
        return layout_text_box(ui, "…", size, style, palette.warning);
    }
    match node {
        LatexNode::Text(s) => layout_text_box(ui, s, size, style, palette.text),
        LatexNode::Symbol(s) => layout_text_box(ui, s, size, style, palette.text_strong),
        LatexNode::Group(inner) => {
            measure_sequence(ui, inner, size, style, display_mode, palette, depth + 1)
        }
        LatexNode::Styled {
            style: next_style,
            body,
        } => measure_sequence(
            ui,
            body,
            size,
            Some(*next_style),
            display_mode,
            palette,
            depth + 1,
        ),
        LatexNode::Frac { num, den } => {
            let sub_size = (size * 0.82).max(10.0);
            let num_box = measure_sequence(ui, num, sub_size, style, false, palette, depth + 1);
            let den_box = measure_sequence(ui, den, sub_size, style, false, palette, depth + 1);
            let width = num_box.width.max(den_box.width) + 8.0;
            let bar_shift = size * 0.28;
            let gap = 3.0;
            let ascent = (num_box.height() + gap + bar_shift).max(size * 0.75);
            let descent = (den_box.height() + gap - bar_shift).max(size * 0.3);
            LatexBox {
                width,
                ascent,
                descent,
                kind: BoxKind::Frac {
                    num: Box::new(num_box),
                    den: Box::new(den_box),
                    bar_y: -bar_shift,
                    rule_color: palette.text,
                },
            }
        }
        LatexNode::Sqrt { index, body } => {
            let body_box = measure_sequence(ui, body, size, style, false, palette, depth + 1);
            let idx_box = index.as_ref().map(|idx_nodes| {
                measure_sequence(
                    ui,
                    idx_nodes,
                    (size * 0.58).max(8.5),
                    style,
                    false,
                    palette,
                    depth + 1,
                )
            });
            let idx_w = idx_box.as_ref().map_or(0.0, |b| b.width + 1.0);
            let radical_w = (size * 0.55).max(8.0);
            let body_x = idx_w + radical_w;
            let width = body_x + body_box.width + 4.0;
            let ascent = body_box.ascent + 5.0;
            let descent = body_box.descent + 1.0;
            LatexBox {
                width,
                ascent,
                descent,
                kind: BoxKind::Sqrt {
                    index: idx_box.map(Box::new),
                    body: Box::new(body_box),
                    radical_w,
                    index_x: 0.0,
                    body_x,
                    color: palette.text_strong,
                },
            }
        }
        LatexNode::Script { base, sub, sup } => {
            let base_box = measure_sequence(ui, base, size, style, false, palette, depth + 1);
            let sub_size = (size * 0.72).max(9.0);
            let sub_box = sub
                .as_ref()
                .map(|n| measure_sequence(ui, n, sub_size, style, false, palette, depth + 1));
            let sup_box = sup
                .as_ref()
                .map(|n| measure_sequence(ui, n, sub_size, style, false, palette, depth + 1));
            let sub_w = sub_box.as_ref().map_or(0.0, |b| b.width);
            let sup_w = sup_box.as_ref().map_or(0.0, |b| b.width);
            let script_x = base_box.width + 1.0;
            let sup_baseline = -(base_box.ascent * 0.52);
            let sub_baseline = base_box.descent + sub_size * 0.32;
            let ascent = base_box
                .ascent
                .max(sup_box.as_ref().map_or(0.0, |b| (-sup_baseline) + b.ascent));
            let descent = base_box
                .descent
                .max(sub_box.as_ref().map_or(0.0, |b| sub_baseline + b.descent));
            LatexBox {
                width: script_x + sub_w.max(sup_w),
                ascent,
                descent,
                kind: BoxKind::Script {
                    base: Box::new(base_box),
                    sub: sub_box.map(Box::new),
                    sup: sup_box.map(Box::new),
                    sub_offset: egui::vec2(script_x, sub_baseline),
                    sup_offset: egui::vec2(script_x, sup_baseline),
                },
            }
        }
        LatexNode::BigOp { symbol, sub, sup } => {
            let op_size = if display_mode {
                size * 1.45
            } else {
                size * 1.15
            };
            let mut job = LayoutJob::default();
            RichText::new(symbol)
                .size(op_size)
                .color(palette.text_strong)
                .append_to(
                    &mut job,
                    ui.style(),
                    egui::FontSelection::Default,
                    egui::Align::Center,
                );
            let op_galley = ui.fonts_mut(|f| f.layout_job(job));
            let op_sz = op_galley.size();
            let op_ascent = op_sz.y * 0.72;
            let op_descent = op_sz.y - op_ascent;

            let lim_size = (size * 0.72).max(9.0);
            let sub_box = sub
                .as_ref()
                .map(|n| measure_sequence(ui, n, lim_size, style, false, palette, depth + 1));
            let sup_box = sup
                .as_ref()
                .map(|n| measure_sequence(ui, n, lim_size, style, false, palette, depth + 1));

            let stacked =
                display_mode && !matches!(symbol.chars().next(), Some('∫' | '∬' | '∭' | '∮'));
            if stacked {
                let total_w = op_sz
                    .x
                    .max(sub_box.as_ref().map_or(0.0, |b| b.width))
                    .max(sup_box.as_ref().map_or(0.0, |b| b.width))
                    + 4.0;
                let op_x = (total_w - op_sz.x) * 0.5;
                let sup_y = sup_box
                    .as_ref()
                    .map_or(0.0, |b| -(op_ascent + 2.0 + b.descent));
                let sub_y = sub_box
                    .as_ref()
                    .map_or(0.0, |b| op_descent + 2.0 + b.ascent);
                let ascent = op_ascent + sup_box.as_ref().map_or(0.0, |b| 2.0 + b.height());
                let descent = op_descent + sub_box.as_ref().map_or(0.0, |b| 2.0 + b.height());
                let sup_pos = egui::vec2(
                    sup_box.as_ref().map_or(0.0, |b| (total_w - b.width) * 0.5),
                    sup_y,
                );
                let sub_pos = egui::vec2(
                    sub_box.as_ref().map_or(0.0, |b| (total_w - b.width) * 0.5),
                    sub_y,
                );
                LatexBox {
                    width: total_w,
                    ascent,
                    descent,
                    kind: BoxKind::BigOp {
                        op: op_galley,
                        op_color: palette.text_strong,
                        sub: sub_box.map(Box::new),
                        sup: sup_box.map(Box::new),
                        op_x,
                        sub_pos,
                        sup_pos,
                    },
                }
            } else {
                let script_x = op_sz.x + 2.0;
                let sup_y = -(op_ascent * 0.55);
                let sub_y = op_descent + lim_size * 0.25;
                let sub_w = sub_box.as_ref().map_or(0.0, |b| b.width);
                let sup_w = sup_box.as_ref().map_or(0.0, |b| b.width);
                let ascent = op_ascent.max(sup_box.as_ref().map_or(0.0, |b| (-sup_y) + b.ascent));
                let descent = op_descent.max(sub_box.as_ref().map_or(0.0, |b| sub_y + b.descent));
                LatexBox {
                    width: script_x + sub_w.max(sup_w),
                    ascent,
                    descent,
                    kind: BoxKind::BigOp {
                        op: op_galley,
                        op_color: palette.text_strong,
                        sub: sub_box.map(Box::new),
                        sup: sup_box.map(Box::new),
                        op_x: 0.0,
                        sub_pos: egui::vec2(script_x, sub_y),
                        sup_pos: egui::vec2(script_x, sup_y),
                    },
                }
            }
        }
        LatexNode::Delimited { left, right, body } => {
            let body_box =
                measure_sequence(ui, body, size, style, display_mode, palette, depth + 1);
            let left_w = if left.is_empty() {
                0.0
            } else {
                (size * 0.48).max(6.0)
            };
            let right_w = if right.is_empty() {
                0.0
            } else {
                (size * 0.48).max(6.0)
            };
            LatexBox {
                width: left_w + body_box.width + right_w + 4.0,
                ascent: body_box.ascent + 2.0,
                descent: body_box.descent + 2.0,
                kind: BoxKind::Delimited {
                    left: left.clone(),
                    right: right.clone(),
                    body: Box::new(body_box),
                    left_w,
                    right_w,
                    color: palette.text_strong,
                },
            }
        }
        LatexNode::Matrix { kind, rows } => {
            let cell_size = (size * 0.88).max(10.0);
            let mut measured_rows: Vec<Vec<LatexBox>> = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| {
                            measure_sequence(ui, cell, cell_size, style, false, palette, depth + 1)
                        })
                        .collect()
                })
                .collect();
            let num_cols = measured_rows.iter().map(Vec::len).max().unwrap_or(0);
            let mut col_widths = vec![0.0f32; num_cols];
            let mut row_heights = Vec::with_capacity(measured_rows.len());
            for row in &measured_rows {
                let mut h = cell_size;
                for (c, cell) in row.iter().enumerate() {
                    col_widths[c] = col_widths[c].max(cell.width);
                    h = h.max(cell.height());
                }
                row_heights.push(h);
            }
            let col_gap = 12.0;
            let row_gap = 6.0;
            let delim_w = match kind {
                MatrixKind::Plain => 2.0,
                MatrixKind::Parens | MatrixKind::Brackets => 8.0,
            };
            let inner_w: f32 =
                col_widths.iter().sum::<f32>() + col_gap * (num_cols.saturating_sub(1) as f32);
            let total_h: f32 = row_heights.iter().sum::<f32>()
                + row_gap * (row_heights.len().saturating_sub(1) as f32);

            let mut cells = Vec::with_capacity(measured_rows.len());
            let mut y = -total_h * 0.5;
            for (r, row) in measured_rows.drain(..).enumerate() {
                let rh = row_heights[r];
                let mut x = delim_w + 4.0;
                let mut row_cells = Vec::with_capacity(row.len());
                for (c, cell) in row.into_iter().enumerate() {
                    let cw = col_widths[c];
                    let cx = x + (cw - cell.width) * 0.5;
                    let cy = y + rh * 0.5 + (cell.ascent - cell.descent) * 0.5;
                    row_cells.push((cell, cx, cy));
                    x += cw + col_gap;
                }
                cells.push(row_cells);
                y += rh + row_gap;
            }
            let half_h = (total_h * 0.5).max(size * 0.7);
            let axis_shift = size * 0.25;
            LatexBox {
                width: inner_w + delim_w * 2.0 + 8.0,
                ascent: half_h + axis_shift,
                descent: half_h - axis_shift + 4.0,
                kind: BoxKind::Matrix {
                    kind: *kind,
                    cells,
                    delim_w,
                    axis_shift,
                    color: palette.text_strong,
                },
            }
        }
        LatexNode::Accent { kind, body } => {
            let body_box = measure_sequence(ui, body, size, style, false, palette, depth + 1);
            let accent_h = 5.0;
            LatexBox {
                width: body_box.width,
                ascent: body_box.ascent + accent_h,
                descent: body_box.descent,
                kind: BoxKind::Accent {
                    kind: *kind,
                    body: Box::new(body_box),
                    accent_h,
                    color: palette.text_strong,
                },
            }
        }
    }
}

fn paint_delimiter_glyph(
    painter: &egui::Painter,
    delim: &str,
    rect: egui::Rect,
    is_left: bool,
    color: Color32,
) {
    if delim.is_empty() {
        return;
    }
    let x = rect.min.x;
    let w = rect.width();
    let top = rect.top();
    let bottom = rect.bottom();
    let stroke = egui::Stroke::new(1.3, color);
    let mid_y = (top + bottom) * 0.5;
    let h = (bottom - top).max(6.0);
    match delim {
        "(" => {
            let pts = [
                egui::pos2(x + w * 0.85, top + 1.0),
                egui::pos2(x + w * 0.25, top + h * 0.25),
                egui::pos2(x + w * 0.15, mid_y),
                egui::pos2(x + w * 0.25, bottom - h * 0.25),
                egui::pos2(x + w * 0.85, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        ")" => {
            let pts = [
                egui::pos2(x + w * 0.15, top + 1.0),
                egui::pos2(x + w * 0.75, top + h * 0.25),
                egui::pos2(x + w * 0.85, mid_y),
                egui::pos2(x + w * 0.75, bottom - h * 0.25),
                egui::pos2(x + w * 0.15, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        "[" => {
            let pts = [
                egui::pos2(x + w * 0.8, top + 1.0),
                egui::pos2(x + w * 0.3, top + 1.0),
                egui::pos2(x + w * 0.3, bottom - 1.0),
                egui::pos2(x + w * 0.8, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        "]" => {
            let pts = [
                egui::pos2(x + w * 0.2, top + 1.0),
                egui::pos2(x + w * 0.7, top + 1.0),
                egui::pos2(x + w * 0.7, bottom - 1.0),
                egui::pos2(x + w * 0.2, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        "{" => {
            let mid_x = x + w * 0.65;
            let pts = [
                egui::pos2(x + w * 0.9, top + 1.0),
                egui::pos2(mid_x, top + h * 0.12),
                egui::pos2(mid_x, mid_y - 2.0),
                egui::pos2(x + w * 0.2, mid_y),
                egui::pos2(mid_x, mid_y + 2.0),
                egui::pos2(mid_x, bottom - h * 0.12),
                egui::pos2(x + w * 0.9, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        "}" => {
            let mid_x = x + w * 0.35;
            let pts = [
                egui::pos2(x + w * 0.1, top + 1.0),
                egui::pos2(mid_x, top + h * 0.12),
                egui::pos2(mid_x, mid_y - 2.0),
                egui::pos2(x + w * 0.8, mid_y),
                egui::pos2(mid_x, mid_y + 2.0),
                egui::pos2(mid_x, bottom - h * 0.12),
                egui::pos2(x + w * 0.1, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        "|" => {
            let lx = x + w * 0.5;
            painter.line_segment(
                [egui::pos2(lx, top + 1.0), egui::pos2(lx, bottom - 1.0)],
                stroke,
            );
        }
        "‖" => {
            let lx = x + w * 0.35;
            let rx = x + w * 0.65;
            painter.line_segment(
                [egui::pos2(lx, top + 1.0), egui::pos2(lx, bottom - 1.0)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(rx, top + 1.0), egui::pos2(rx, bottom - 1.0)],
                stroke,
            );
        }
        "⟨" => {
            let pts = [
                egui::pos2(x + w * 0.85, top + 1.0),
                egui::pos2(x + w * 0.2, mid_y),
                egui::pos2(x + w * 0.85, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        "⟩" => {
            let pts = [
                egui::pos2(x + w * 0.15, top + 1.0),
                egui::pos2(x + w * 0.8, mid_y),
                egui::pos2(x + w * 0.15, bottom - 1.0),
            ];
            painter.add(egui::Shape::line(pts.to_vec(), stroke));
        }
        _ => {
            let lx = if is_left { x + w * 0.7 } else { x + w * 0.3 };
            painter.line_segment(
                [egui::pos2(lx, top + 1.0), egui::pos2(lx, bottom - 1.0)],
                stroke,
            );
        }
    }
}

fn paint_latex_box(
    painter: &egui::Painter,
    boxed: &LatexBox,
    origin_x: f32,
    baseline_y: f32,
    depth: usize,
) {
    if depth >= LATEX_MAX_DEPTH {
        return;
    }
    match &boxed.kind {
        BoxKind::Galley { galley, color } => {
            painter.galley(
                egui::pos2(origin_x, baseline_y - boxed.ascent),
                Arc::clone(galley),
                *color,
            );
        }
        BoxKind::Row(children) => {
            for child in children {
                paint_latex_box(
                    painter,
                    &child.boxed,
                    origin_x + child.offset_x,
                    baseline_y,
                    depth + 1,
                );
            }
        }
        BoxKind::Frac {
            num,
            den,
            bar_y,
            rule_color,
        } => {
            let bar_abs_y = baseline_y + *bar_y;
            let num_x = origin_x + (boxed.width - num.width) * 0.5;
            let num_base_y = bar_abs_y - 3.0 - num.descent;
            paint_latex_box(painter, num, num_x, num_base_y, depth + 1);

            painter.hline(
                origin_x + 2.0..=origin_x + boxed.width - 2.0,
                bar_abs_y,
                egui::Stroke::new(1.2, *rule_color),
            );

            let den_x = origin_x + (boxed.width - den.width) * 0.5;
            let den_base_y = bar_abs_y + 3.0 + den.ascent;
            paint_latex_box(painter, den, den_x, den_base_y, depth + 1);
        }
        BoxKind::Sqrt {
            index,
            body,
            radical_w,
            index_x,
            body_x,
            color,
        } => {
            let top_y = baseline_y - body.ascent - 3.0;
            let bot_y = baseline_y + body.descent;
            let start_x = origin_x + body_x - radical_w;
            if let Some(idx_box) = index {
                paint_latex_box(
                    painter,
                    idx_box,
                    origin_x + *index_x,
                    top_y + idx_box.ascent,
                    depth + 1,
                );
            }
            let stroke = egui::Stroke::new(1.3, *color);
            let hook_y = (top_y + bot_y) * 0.58;
            let pts = vec![
                egui::pos2(start_x + 1.0, hook_y),
                egui::pos2(start_x + radical_w * 0.42, bot_y),
                egui::pos2(origin_x + body_x - 1.5, top_y),
                egui::pos2(origin_x + body_x + body.width + 2.0, top_y),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            paint_latex_box(painter, body, origin_x + *body_x, baseline_y, depth + 1);
        }
        BoxKind::Script {
            base,
            sub,
            sup,
            sub_offset,
            sup_offset,
        } => {
            paint_latex_box(painter, base, origin_x, baseline_y, depth + 1);
            if let Some(s) = sup {
                paint_latex_box(
                    painter,
                    s,
                    origin_x + sup_offset.x,
                    baseline_y + sup_offset.y,
                    depth + 1,
                );
            }
            if let Some(s) = sub {
                paint_latex_box(
                    painter,
                    s,
                    origin_x + sub_offset.x,
                    baseline_y + sub_offset.y,
                    depth + 1,
                );
            }
        }
        BoxKind::BigOp {
            op,
            op_color,
            sub,
            sup,
            op_x,
            sub_pos,
            sup_pos,
            ..
        } => {
            let op_ascent = op.size().y * 0.72;
            painter.galley(
                egui::pos2(origin_x + *op_x, baseline_y - op_ascent),
                Arc::clone(op),
                *op_color,
            );
            if let Some(s) = sup {
                paint_latex_box(
                    painter,
                    s,
                    origin_x + sup_pos.x,
                    baseline_y + sup_pos.y,
                    depth + 1,
                );
            }
            if let Some(s) = sub {
                paint_latex_box(
                    painter,
                    s,
                    origin_x + sub_pos.x,
                    baseline_y + sub_pos.y,
                    depth + 1,
                );
            }
        }
        BoxKind::Delimited {
            left,
            right,
            body,
            left_w,
            right_w,
            color,
        } => {
            let top = baseline_y - boxed.ascent + 1.0;
            let bottom = baseline_y + boxed.descent - 1.0;
            paint_delimiter_glyph(
                painter,
                left,
                egui::Rect::from_min_max(
                    egui::pos2(origin_x, top),
                    egui::pos2(origin_x + *left_w, bottom),
                ),
                true,
                *color,
            );
            paint_latex_box(
                painter,
                body,
                origin_x + *left_w + 2.0,
                baseline_y,
                depth + 1,
            );
            let rx = origin_x + *left_w + 2.0 + body.width + 2.0;
            paint_delimiter_glyph(
                painter,
                right,
                egui::Rect::from_min_max(egui::pos2(rx, top), egui::pos2(rx + *right_w, bottom)),
                false,
                *color,
            );
        }
        BoxKind::Matrix {
            kind,
            cells,
            delim_w,
            axis_shift,
            color,
        } => {
            let top = baseline_y - boxed.ascent + 2.0;
            let bottom = baseline_y + boxed.descent - 2.0;
            let (l_delim, r_delim) = match kind {
                MatrixKind::Plain => ("", ""),
                MatrixKind::Parens => ("(", ")"),
                MatrixKind::Brackets => ("[", "]"),
            };
            paint_delimiter_glyph(
                painter,
                l_delim,
                egui::Rect::from_min_max(
                    egui::pos2(origin_x, top),
                    egui::pos2(origin_x + *delim_w, bottom),
                ),
                true,
                *color,
            );
            let center_y = baseline_y - *axis_shift;
            for row in cells {
                for (cell, cx, cy) in row {
                    paint_latex_box(painter, cell, origin_x + *cx, center_y + *cy, depth + 1);
                }
            }
            let rx = origin_x + boxed.width - *delim_w;
            paint_delimiter_glyph(
                painter,
                r_delim,
                egui::Rect::from_min_max(egui::pos2(rx, top), egui::pos2(rx + *delim_w, bottom)),
                false,
                *color,
            );
        }
        BoxKind::Accent {
            kind,
            body,
            accent_h,
            color,
        } => {
            paint_latex_box(painter, body, origin_x, baseline_y, depth + 1);
            let y = baseline_y - body.ascent - accent_h * 0.45;
            let x0 = origin_x + 1.0;
            let x1 = origin_x + body.width.max(6.0) - 1.0;
            let xm = (x0 + x1) * 0.5;
            let stroke = egui::Stroke::new(1.2, *color);
            match kind {
                AccentKind::Bar => {
                    painter.hline(x0..=x1, y, stroke);
                }
                AccentKind::Hat => {
                    painter.add(egui::Shape::line(
                        vec![
                            egui::pos2(x0, y + 2.0),
                            egui::pos2(xm, y - 2.0),
                            egui::pos2(x1, y + 2.0),
                        ],
                        stroke,
                    ));
                }
                AccentKind::Vec => {
                    painter.hline(x0..=x1, y, stroke);
                    painter.add(egui::Shape::line(
                        vec![
                            egui::pos2(x1 - 3.0, y - 2.5),
                            egui::pos2(x1, y),
                            egui::pos2(x1 - 3.0, y + 2.5),
                        ],
                        stroke,
                    ));
                }
                AccentKind::Tilde => {
                    painter.add(egui::Shape::line(
                        vec![
                            egui::pos2(x0, y + 1.0),
                            egui::pos2((x0 + xm) * 0.5, y - 1.5),
                            egui::pos2((xm + x1) * 0.5, y + 1.5),
                            egui::pos2(x1, y - 1.0),
                        ],
                        stroke,
                    ));
                }
            }
        }
    }
}

#[allow(dead_code)]
pub(crate) fn paint_latex(ui: &mut egui::Ui, doc: &LatexDocument, palette: &Palette) {
    if doc.display_mode {
        egui::Frame::new()
            .fill(palette.inset)
            .stroke(egui::Stroke::new(1.0, palette.border_subtle))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                if let Some(err) = &doc.error {
                    ui.label(RichText::new(err).size(11.5).color(palette.warning));
                    ui.label(
                        RichText::new(&doc.raw)
                            .monospace()
                            .color(palette.text_muted),
                    );
                    return;
                }
                let boxed = measure_sequence(ui, &doc.nodes, 16.0, None, true, palette, 0);
                egui::ScrollArea::horizontal()
                    .id_salt(ui.scope_id().with("latex-display-scroll"))
                    .show(ui, |ui| {
                        let pad = 6.0;
                        let avail_w = ui.available_width();
                        let alloc_w = (boxed.width + pad * 2.0).max(avail_w.min(240.0));
                        let alloc_h = (boxed.height() + pad * 2.0).max(24.0);
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(alloc_w, alloc_h),
                            egui::Sense::hover(),
                        );
                        let start_x = rect.min.x + ((rect.width() - boxed.width) * 0.5).max(pad);
                        let baseline_y = rect.min.y + pad + boxed.ascent;
                        paint_latex_box(ui.painter(), &boxed, start_x, baseline_y, 0);
                    });
            });
    } else {
        paint_latex_inline(ui, doc, palette, 14.0);
    }
}

pub(crate) fn paint_latex_inline(
    ui: &mut egui::Ui,
    doc: &LatexDocument,
    palette: &Palette,
    size: f32,
) {
    if doc.error.is_some() {
        let resp = ui.label(
            RichText::new(&doc.raw)
                .monospace()
                .size(size)
                .color(palette.warning)
                .background_color(palette.code_bg),
        );
        if let Some(err) = &doc.error {
            let _ = resp.on_hover_text(err);
        }
        return;
    }
    let boxed = measure_sequence(ui, &doc.nodes, size, None, false, palette, 0);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(boxed.width + 4.0, boxed.height().max(size)),
        egui::Sense::hover(),
    );
    paint_latex_box(
        ui.painter(),
        &boxed,
        rect.min.x + 2.0,
        rect.min.y + boxed.ascent,
        0,
    );
}
