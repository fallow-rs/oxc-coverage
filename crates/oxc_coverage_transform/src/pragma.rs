//! Coverage pragma comment handling.
//!
//! Scans AST comments for `istanbul ignore`, `v8 ignore`, and `c8 ignore`
//! directives, building a lookup table that the coverage transform uses to skip
//! instrumentation for specific nodes.

use std::collections::{BTreeMap, BTreeSet};

use oxc_ast::{
    AstKind,
    ast::{
        ArrowFunctionExpression, Class, Comment, Declaration, Decorator,
        ExportDefaultDeclarationKind, Expression, ParenthesizedExpression, Program, Statement,
        VariableDeclaration,
    },
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};

use super::metadata::UnhandledPragma;
use super::source_text;

/// Narrow a byte index to the `u32` offset width `oxc_span::Span` uses.
/// Saturating rather than wrapping, so a pathological source cannot produce
/// an offset that points at unrelated text.
fn to_offset(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// What a coverage ignore hint skips. [`PragmaMap::get`] and
/// [`PragmaMap::get_for_node`] return it.
///
/// The tool name in a hint is `istanbul`, `v8` or `c8`. The strict Istanbul
/// profile reads `istanbul` only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreType {
    /// Skip the next node, such as a statement, a function or a class:
    /// `/* istanbul ignore next */`. Each node between an `ignore start` and
    /// an `ignore stop` hint also has this type.
    Next,
    /// Skip the consequent of an `if` statement: `/* istanbul ignore if */`.
    If,
    /// Skip the alternate of an `if` statement: `/* istanbul ignore else */`.
    Else,
}

/// Lookup table of coverage ignore directives, keyed by the start offset
/// of the token the comment is attached to.
pub struct PragmaMap {
    /// Maps token start offset -> ignore type.
    ignores: BTreeMap<u32, IgnoreType>,
    /// Ranges ignored by `ignore start` / `ignore stop` block pragmas.
    ignored_ranges: Vec<(u32, u32)>,
    /// `ignore next` keys whose outermost node is a type that istanbul does
    /// not visit, such as the call in `/* istanbul ignore next */ f().g()`.
    /// See [`PragmaMap::get_for_node`].
    wrapper_owned: BTreeSet<u32>,
    /// The start of each arrow with type parameters that has its own
    /// `ignore next`. A statement that starts at the same offset does not have
    /// the pragma. See [`PragmaOwners::generic_arrow`].
    arrow_owned: BTreeSet<u32>,
    /// Whether the file has an ignore-file hint. The host checks this flag:
    /// it does not call `instrument_counters` or `insert_coverage_setup` for
    /// such a file.
    pub ignore_file: bool,
    /// See [`PragmaMap::ignore_ranges`].
    ignore_first_statement: bool,
}

impl PragmaMap {
    /// Build a pragma map from the program's comments and source text.
    /// `istanbul_compat` limits the map to the pragmas that istanbul reads.
    pub fn from_program(
        program: &Program,
        source: &str,
        istanbul_compat: bool,
    ) -> (Self, Vec<UnhandledPragma>) {
        let mut state = PragmaCollect { hops: !istanbul_compat, ..PragmaCollect::default() };
        let mut comments: Vec<_> = program.comments.iter().collect();
        comments.sort_by_key(|comment| comment.span.start);

        for comment in comments {
            let text = Self::comment_text(comment, source);
            if let Some(result) = Self::parse_pragma(&text, istanbul_compat) {
                state.apply(result, comment, source);
            }
        }

        if let Some(start) = state.active_ignore_start {
            state.ignored_ranges.push((start, to_offset(source.len())));
        }
        let mut wrapper_owned = BTreeSet::new();
        let mut arrow_owned = BTreeSet::new();
        if state.ignores.values().any(|&kind| kind == IgnoreType::Next) {
            let mut owners = PragmaOwners {
                istanbul_compat,
                ignores: &mut state.ignores,
                ignored_ranges: &mut state.ignored_ranges,
                parents: Vec::new(),
                seen: BTreeSet::new(),
                wrapper_owned: &mut wrapper_owned,
                arrow_owned: &mut arrow_owned,
            };
            owners.visit_program(program);
        }

        (
            Self {
                ignores: state.ignores,
                ignored_ranges: state.ignored_ranges,
                wrapper_owned,
                arrow_owned,
                ignore_file: state.ignore_file,
                ignore_first_statement: false,
            },
            state.unhandled,
        )
    }

    /// Whether `comment` is an `ignore start` or an `ignore stop` hint. `source`
    /// is the text that the program of the comment was parsed from.
    ///
    /// A host that finds these ranges in another text removes the comments from
    /// the program before it calls [`PragmaMap::from_program`].
    #[must_use]
    pub fn is_range_hint(comment: &Comment, source: &str) -> bool {
        matches!(
            Self::parse_pragma(&Self::comment_text(comment, source), false),
            Some(PragmaResult::Start | PragmaResult::Stop)
        )
    }

    /// Ignore every node that starts in one of `ranges`, as `ignore start` and
    /// `ignore stop` do.
    ///
    /// Offset 0 is also the position of each node that the transform creates.
    /// A range that starts there ignores the first statement of the program by
    /// its own flag, so that it does not ignore the created nodes.
    pub fn ignore_ranges(&mut self, ranges: Vec<(u32, u32)>) {
        self.ignore_first_statement |= ranges.iter().any(|&(start, _)| start == 0);
        self.ignored_ranges.extend(ranges.into_iter().map(|(start, end)| (start.max(1), end)));
    }

    /// Whether `ignore next` or an ignored range applies to a statement of the
    /// source that starts at `start`.
    pub fn ignores_statement(&self, start: u32) -> bool {
        self.get_by_offset(start) == Some(IgnoreType::Next)
            || (start == 0 && self.ignore_first_statement)
    }

    /// Get the ignore type for a given token start offset.
    pub fn get(&self, token_start: u32) -> Option<IgnoreType> {
        if self.arrow_owned.contains(&token_start) {
            return Some(IgnoreType::Next);
        }
        self.get_by_offset(token_start)
    }

    /// As [`PragmaMap::get`], but without the pragma that only an arrow at
    /// `token_start` has. For a statement, which can start at such an arrow.
    ///
    /// An ignored range has priority over a hint in it: `ignore if` ignores
    /// less than the range.
    pub(super) fn get_by_offset(&self, token_start: u32) -> Option<IgnoreType> {
        if self.in_ignored_range(token_start) {
            return Some(IgnoreType::Next);
        }
        self.ignores.get(&token_start).copied()
    }

    /// Whether an `ignore next` hint is attached to the token at `token_start`.
    /// An ignored range is not such a hint.
    pub(super) fn has_next_hint(&self, token_start: u32) -> bool {
        self.ignores.get(&token_start) == Some(&IgnoreType::Next)
    }

    /// Get the ignore type for a function, arrow, conditional or logical
    /// expression that starts at `node_start`.
    ///
    /// Babel attaches a comment to the outermost node after it. When that node
    /// is a type istanbul does not visit, such as a call, a member or a
    /// sequence expression, the pragma has no effect on a node that only
    /// shares its start: `function () {}` in `function () {}.call(this)`.
    pub fn get_for_node(&self, node_start: u32) -> Option<IgnoreType> {
        if self.wrapper_owned.contains(&node_start) && !self.arrow_owned.contains(&node_start) {
            return self.in_ignored_range(node_start).then_some(IgnoreType::Next);
        }
        self.get(node_start)
    }

    /// Whether `offset` is between an `ignore start` and an `ignore stop` hint.
    /// Istanbul has no such range, so a node that Istanbul does not visit reads
    /// this and not [`PragmaMap::get`].
    pub(super) fn in_ignored_range(&self, offset: u32) -> bool {
        self.ignored_ranges.iter().any(|&(start, end)| offset >= start && offset < end)
    }

    /// Remove the `ignore next` pragma of `value`, if there is one.
    /// Istanbul wraps some values in a counter with Babel's `replaceWith`,
    /// which moves the leading comments of the value to the wrapper. The value
    /// itself then has no pragma. `ignore start` ranges stay in effect.
    ///
    /// Babel drops parentheses, so the pragma can be keyed at any parenthesis
    /// around `value` or at `value` itself. When a TypeScript wrapper was
    /// stripped around `value`, only pragmas at or before that wrapper belong
    /// to the replaced node; pragmas inside the wrapper stay on `value`.
    pub(super) fn consume_value(&mut self, value: &Expression, type_wrapper: Option<Span>) {
        if let Some(wrapper) = type_wrapper {
            let mut expr = value;
            while let Expression::ParenthesizedExpression(paren) = expr {
                if paren.span.start <= wrapper.start {
                    remove_next(&mut self.ignores, paren.span.start);
                }
                expr = &paren.expression;
            }
            remove_next(&mut self.ignores, wrapper.start);
            self.arrow_owned.remove(&wrapper.start);
            return;
        }
        remove_value_pragma(&mut self.ignores, value);
        self.arrow_owned.remove(&value.without_parentheses().span().start);
    }

    /// Extract comment text from source.
    fn comment_text(comment: &Comment, source: &str) -> String {
        let content_span = comment.content_span();
        source[content_span.start as usize..content_span.end as usize].to_string()
    }

    fn next_token_start(source: &str, offset: u32) -> Option<u32> {
        let mut cursor = offset as usize;
        while cursor < source.len() {
            let ch = source[cursor..].chars().next()?;
            if source_text::is_js_whitespace(ch) {
                cursor += ch.len_utf8();
                continue;
            }

            let rest = &source[cursor..];
            if rest.starts_with("//") {
                if let Some((line_end, width)) = source_text::find_line_terminator(rest) {
                    cursor += line_end + width;
                } else {
                    return None;
                }
                continue;
            }
            if rest.starts_with("/*") {
                if let Some(end) = rest.find("*/") {
                    cursor += end + 2;
                    continue;
                }
                return None;
            }

            return Some(to_offset(cursor));
        }
        None
    }

    /// The start of the token a pragma comment targets. With `hops`, a
    /// pragma alone in an empty block moves to the next block or JSX element,
    /// and a pragma before `else if` moves to the chained `if`. Istanbul does
    /// neither, so the strict profile passes `hops: false`.
    fn pragma_target_start(source: &str, comment: &Comment, hops: bool) -> Option<u32> {
        let token_start = Self::next_token_start(source, comment.span.end)?;
        if !hops {
            return Some(token_start);
        }
        if source[token_start as usize..].starts_with('}')
            && Self::previous_non_whitespace(source, comment.span.start) == Some('{')
            && let Some(after_close) = Self::next_token_start(source, token_start + 1)
            && source[after_close as usize..].starts_with(['{', '<'])
        {
            return Some(after_close);
        }
        // `/* istanbul ignore <kind> */` placed between `else` and a chained
        // `else if` anchors to the inner `if`, not to the `else` keyword
        // itself. `IfStatement::span.start` is the `if` keyword; without
        // this hop the pragma never reaches the visitor. `word_at` matches
        // ASCII letters only, so `Some("else")` guarantees that the four
        // bytes starting at `token_start` are `b'e'`, `b'l'`, `b's'`, `b'e'`
        // and `token_start + 4` is a valid UTF-8 boundary.
        if Self::word_at(source, token_start) == Some("else")
            && let Some(after_else) = Self::next_token_start(source, token_start + 4)
            && Self::word_at(source, after_else) == Some("if")
        {
            return Some(after_else);
        }
        Some(token_start)
    }

    fn word_at(source: &str, offset: u32) -> Option<&str> {
        let rest = source.get(offset as usize..)?;
        let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        if end == 0 { None } else { Some(&rest[..end]) }
    }

    fn previous_non_whitespace(source: &str, offset: u32) -> Option<char> {
        source[..offset as usize].chars().rev().find(|&ch| !source_text::is_js_whitespace(ch))
    }

    /// Parse a pragma comment text into an ignore type.
    ///
    /// Matches `<tool> ignore <kind>` where `<tool>` is one of `istanbul`, `v8`, `c8`,
    /// and `<kind>` is one of `next`, `if`, `else`, `file`, `start`, or `stop`. Any run of
    /// JavaScript whitespace between tokens is accepted, as in Istanbul.
    /// As in Istanbul, `<kind>` ends at the first character that is not an
    /// ASCII letter, digit or `_`, so `next: reason` and `next-reason` are `next`.
    ///
    /// A single leading `!` (the legal-comment marker preserved by esbuild,
    /// terser, swc, and most other minifiers) is skipped before parsing so
    /// `/*! istanbul ignore next */` and `//! istanbul ignore next` are
    /// honored identically to their plain forms.
    ///
    /// With `istanbul_compat`, only the `istanbul ignore next|if|else|file`
    /// pragmas that `istanbul-lib-instrument` reads have an effect. The other
    /// forms (`v8`, `c8`, `start`, `stop` and the legal-comment marker) are
    /// reported as unhandled.
    fn parse_pragma(text: &str, istanbul_compat: bool) -> Option<PragmaResult> {
        let trimmed = text.trim_matches(source_text::is_js_whitespace);
        let legal_marker = trimmed.starts_with('!');
        let after_legal_marker = trimmed.strip_prefix('!').unwrap_or(trimmed);
        let mut tokens = after_legal_marker
            .split(source_text::is_js_whitespace)
            .filter(|token| !token.is_empty());
        let tool = tokens.next()?;
        if !matches!(tool, "istanbul" | "v8" | "c8") {
            return None;
        }
        if tokens.next()? != "ignore" {
            return None;
        }
        let kind_token = tokens.next().unwrap_or("");
        let kind_end = kind_token
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
            .unwrap_or(kind_token.len());
        let result = match &kind_token[..kind_end] {
            "next" => PragmaResult::Ignore(IgnoreType::Next),
            "if" => PragmaResult::Ignore(IgnoreType::If),
            "else" => PragmaResult::Ignore(IgnoreType::Else),
            "file" => PragmaResult::File,
            "start" => PragmaResult::Start,
            "stop" => PragmaResult::Stop,
            _ => return Some(PragmaResult::Unknown(trimmed.to_string())),
        };
        let istanbul_reads = !legal_marker
            && tool == "istanbul"
            && !matches!(result, PragmaResult::Start | PragmaResult::Stop);
        if istanbul_compat && !istanbul_reads {
            return Some(PragmaResult::Unknown(trimmed.to_string()));
        }
        Some(result)
    }
}

/// Remove the `ignore next` pragma keyed at `start`, if there is one.
fn remove_next(ignores: &mut BTreeMap<u32, IgnoreType>, start: u32) {
    if ignores.get(&start) == Some(&IgnoreType::Next) {
        ignores.remove(&start);
    }
}

/// Remove the `ignore next` pragma of `value` and of the parentheses around it.
fn remove_value_pragma(ignores: &mut BTreeMap<u32, IgnoreType>, value: &Expression) {
    let mut expr = value;
    while let Expression::ParenthesizedExpression(paren) = expr {
        remove_next(ignores, paren.span.start);
        expr = &paren.expression;
    }
    remove_next(ignores, expr.span().start);
    if let Some(params_start) = generic_arrow_params_start(expr) {
        remove_next(ignores, params_start);
    }
}

/// The start of the parameters of an arrow with type parameters, such as
/// `<T>(x: T) => x`. Babel starts the arrow there. An `async` arrow starts at
/// its keyword, so it gives `None`.
fn generic_arrow_params_start(expr: &Expression) -> Option<u32> {
    match expr {
        Expression::ArrowFunctionExpression(arrow)
            if !arrow.r#async && arrow.type_parameters.is_some() =>
        {
            Some(arrow.params.span.start)
        }
        _ => None,
    }
}

/// Finds the node that Babel attaches each `ignore next` pragma to.
///
/// Babel has no node for parentheses. It attaches a comment before `(` to the
/// outermost node that starts after the comment, and that is the expression in
/// the parentheses. Oxc keys the pragma at `(` instead, so the pass copies the
/// key to the expression. The exception is a parent that starts at the same
/// `(`, such as the call in `(f)()` or the logical expression in `(a) || b`:
/// Babel attaches the comment to that parent.
///
/// The pass also records each key whose outermost node is a type that istanbul
/// does not visit, and moves or removes the pragma of a node that Babel or
/// istanbul treats in a special way. See [`PragmaOwners::relocate`].
struct PragmaOwners<'m> {
    istanbul_compat: bool,
    ignores: &'m mut BTreeMap<u32, IgnoreType>,
    ignored_ranges: &'m mut Vec<(u32, u32)>,
    /// The start offset of each node on the current path, and whether that
    /// node is a parenthesized expression.
    parents: Vec<(u32, bool)>,
    /// The `ignore next` keys whose outermost node the pass has found.
    seen: BTreeSet<u32>,
    wrapper_owned: &'m mut BTreeSet<u32>,
    arrow_owned: &'m mut BTreeSet<u32>,
}

/// Node types that istanbul does not visit and that can start at the same
/// offset as a child function, conditional or logical expression.
const fn is_unvisited_wrapper(kind: &AstKind) -> bool {
    matches!(
        kind,
        AstKind::CallExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::ComputedMemberExpression(_)
            | AstKind::PrivateFieldExpression(_)
            | AstKind::ChainExpression(_)
            | AstKind::TaggedTemplateExpression(_)
            | AstKind::SequenceExpression(_)
            | AstKind::BinaryExpression(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSSatisfiesExpression(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::TSInstantiationExpression(_)
    )
}

impl PragmaOwners<'_> {
    fn alias_chain(&mut self, outer: &ParenthesizedExpression) {
        let inner = outer.expression.without_parentheses();
        let inner_start = inner.span().start;
        let parent_start = self.parents.last().map(|&(start, _)| start);
        let mut paren_starts = Vec::new();
        if parent_start != Some(outer.span.start) {
            paren_starts.push(outer.span.start);
        }
        let mut expr = &outer.expression;
        while let Expression::ParenthesizedExpression(inner) = expr {
            paren_starts.push(inner.span.start);
            expr = &inner.expression;
        }
        // Istanbul reads only the last pragma that Babel attaches to a node, so
        // the pragma nearest to the expression replaces each pragma before it.
        let arrow_params = generic_arrow_params_start(inner);
        let last = paren_starts
            .iter()
            .chain(&arrow_params)
            .rev()
            .find_map(|start| self.ignores.get(start));
        if last == Some(&IgnoreType::Next) {
            if arrow_params.is_some() {
                self.arrow_owned.insert(inner_start);
            } else {
                self.ignores.entry(inner_start).or_insert(IgnoreType::Next);
            }
        }
    }

    fn has_next(&self, start: u32) -> bool {
        self.ignores.get(&start) == Some(&IgnoreType::Next)
    }

    /// Move the pragma of an exported class whose decorators come before the
    /// `export` keyword.
    ///
    /// Babel starts the export and the class at the first decorator, so the
    /// pragma before that decorator owns both. Oxc starts them at their
    /// keywords. The decorator pass of a host replaces the export with a
    /// declaration that has the span of the class, so the pragma goes to both
    /// starts. In Babel, a pragma between the decorators and `export` is
    /// inside the export and has no effect. The default profile still reads it.
    fn export_decorated_class(&mut self, export_start: u32, class: &Class) {
        let Some(first) = class.decorators.first() else { return };
        if first.span.start >= export_start {
            return;
        }
        if self.istanbul_compat {
            remove_next(self.ignores, export_start);
        }
        if self.has_next(first.span.start) {
            self.ignores.insert(export_start, IgnoreType::Next);
        }
        if self.has_next(export_start) {
            self.ignores.insert(class.span.start, IgnoreType::Next);
        }
    }

    /// Ignore an ignored class or member at `span` by position, with each
    /// decorator on it and in it. The decorator pass of a host moves the
    /// decorators out of the class.
    fn ignore_decorated(&mut self, span: Span, decorators: &[Decorator]) {
        let start = decorators.first().map_or(span.start, |first| first.span.start.min(span.start));
        self.ignored_ranges.push((start, span.end));
    }

    /// Move the pragma of an arrow with type parameters, such as
    /// `<T>(x: T) => x`.
    ///
    /// Babel attaches a pragma before `<` to the type parameters, which
    /// istanbul does not visit, and a pragma before `(` to the arrow. The
    /// default profile also ignores the arrow for a pragma before `<`. An
    /// `async` arrow starts at its keyword and needs no move.
    fn generic_arrow(&mut self, arrow: &ArrowFunctionExpression) {
        if arrow.r#async || arrow.type_parameters.is_none() {
            return;
        }
        if self.has_next(arrow.params.span.start) {
            self.arrow_owned.insert(arrow.span.start);
        }
        if !self.istanbul_compat {
            return;
        }
        if self.parents.last().is_some_and(|&(start, _)| start == arrow.span.start) {
            // The pragma belongs to the parent, such as an expression
            // statement, and stays there.
            self.wrapper_owned.insert(arrow.span.start);
        } else {
            remove_next(self.ignores, arrow.span.start);
        }
    }

    /// Remove the pragma of each named function or class that a declaration in
    /// `statements` assigns.
    ///
    /// Istanbul puts the counter of such an initializer before the declaration
    /// only when the parent is a program, a block or an export. In any other
    /// statement list it wraps the initializer with `replaceWith`, which moves
    /// the pragma to the wrapper. This crate always keeps the initializer in
    /// place, so that the function keeps its name.
    fn remove_initializer_pragmas(&mut self, statements: &[Statement]) {
        for statement in statements {
            if let Statement::VariableDeclaration(declaration) = statement {
                self.remove_declaration_pragmas(declaration);
            }
        }
    }

    fn remove_declaration_pragmas(&mut self, declaration: &VariableDeclaration) {
        for init in declaration.declarations.iter().filter_map(|decl| decl.init.as_ref()) {
            remove_value_pragma(self.ignores, init);
        }
    }

    /// Apply the attachment rules of Babel and istanbul that differ from the
    /// start offset of the node in Oxc.
    fn relocate(&mut self, kind: &AstKind) {
        match kind {
            AstKind::ExportDeclaration(export) => {
                if let Declaration::ClassDeclaration(class) = &export.declaration {
                    self.export_decorated_class(export.span.start, class);
                }
            }
            AstKind::ExportDefaultDeclaration(export) => {
                if let ExportDefaultDeclarationKind::ClassDeclaration(class) = &export.declaration {
                    self.export_decorated_class(export.span.start, class);
                }
            }
            AstKind::Class(class) if class.is_declaration() => {
                if self.has_next(class.span.start) {
                    self.ignore_decorated(class.span, &class.decorators);
                }
                // Istanbul wraps the superclass of a class declaration with
                // `replaceWith`, unless it is an identifier.
                if self.istanbul_compat
                    && let Some(heritage) = &class.heritage
                    && !matches!(
                        heritage.expression.without_parentheses(),
                        Expression::Identifier(_)
                    )
                {
                    remove_value_pragma(self.ignores, &heritage.expression);
                }
            }
            AstKind::MethodDefinition(method)
                if !method.key.is_private_identifier() && self.has_next(method.span.start) =>
            {
                self.ignore_decorated(method.span, &method.decorators);
            }
            AstKind::PropertyDefinition(property) if self.has_next(property.span.start) => {
                self.ignore_decorated(property.span, &property.decorators);
            }
            AstKind::ArrowFunctionExpression(arrow) => self.generic_arrow(arrow),
            _ if !self.istanbul_compat => {}
            AstKind::SwitchCase(case) => self.remove_initializer_pragmas(&case.consequent),
            AstKind::StaticBlock(block) => self.remove_initializer_pragmas(&block.body),
            AstKind::TSModuleBlock(block) => self.remove_initializer_pragmas(&block.body),
            AstKind::LabeledStatement(labeled) => {
                self.remove_initializer_pragmas(std::slice::from_ref(&labeled.body));
            }
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for PragmaOwners<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let start = kind.span().start;
        let is_paren = matches!(kind, AstKind::ParenthesizedExpression(_));
        self.relocate(&kind);
        // The walk enters an outer node before the nodes in it, so the first
        // node entered at a key is the outermost one.
        if !is_paren
            && self.ignores.get(&start) == Some(&IgnoreType::Next)
            && self.seen.insert(start)
            && is_unvisited_wrapper(&kind)
        {
            self.wrapper_owned.insert(start);
        }
        self.parents.push((start, is_paren));
    }

    fn leave_node(&mut self, _kind: AstKind<'a>) {
        self.parents.pop();
    }

    fn visit_parenthesized_expression(&mut self, it: &ParenthesizedExpression<'a>) {
        // Only the outermost parenthesis of a chain such as `((a))` starts
        // the alias. It reads the inner parentheses itself.
        if !self.parents.last().is_some_and(|&(_, is_paren)| is_paren) {
            self.alias_chain(it);
        }
        walk::walk_parenthesized_expression(self, it);
    }
}

enum PragmaResult {
    Ignore(IgnoreType),
    File,
    Start,
    Stop,
    Unknown(String),
}

#[derive(Default)]
struct PragmaCollect {
    ignores: BTreeMap<u32, IgnoreType>,
    ignored_ranges: Vec<(u32, u32)>,
    active_ignore_start: Option<u32>,
    /// Whether pragma targets may hop, see [`PragmaMap::pragma_target_start`].
    hops: bool,
    ignore_file: bool,
    unhandled: Vec<UnhandledPragma>,
}

impl PragmaCollect {
    fn apply(&mut self, result: PragmaResult, comment: &Comment, source: &str) {
        match result {
            PragmaResult::Ignore(it) => {
                let token_start = PragmaMap::pragma_target_start(source, comment, self.hops)
                    .unwrap_or(comment.attached_to);
                self.ignores.insert(token_start, it);
            }
            PragmaResult::File => self.ignore_file = true,
            PragmaResult::Start => {
                self.active_ignore_start.get_or_insert(comment.span.end);
            }
            PragmaResult::Stop => {
                if let Some(start) = self.active_ignore_start.take()
                    && start <= comment.span.start
                {
                    self.ignored_ranges.push((start, comment.span.start));
                }
            }
            PragmaResult::Unknown(comment_text) => {
                self.unhandled.push(UnhandledPragma { comment: comment_text, span: comment.span });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{IgnoreType, PragmaMap, PragmaResult};
    use oxc_ast::ast::Comment;
    use oxc_span::Span;

    fn offset_of(source: &str, needle: &str) -> u32 {
        u32::try_from(source.find(needle).expect("needle occurs in source")).unwrap()
    }

    fn pragma_comment(source: &str) -> Comment {
        let start = offset_of(source, "/* istanbul");
        let end = offset_of(source, "*/") + 2;
        Comment { span: Span::new(start, end), ..Default::default() }
    }

    #[test]
    fn parses_plain_block_pragma() {
        assert!(matches!(
            PragmaMap::parse_pragma(" istanbul ignore next ", false),
            Some(PragmaResult::Ignore(IgnoreType::Next))
        ));
    }

    #[test]
    fn parses_legal_block_pragma() {
        assert!(matches!(
            PragmaMap::parse_pragma("! istanbul ignore next ", false),
            Some(PragmaResult::Ignore(IgnoreType::Next))
        ));
        assert!(matches!(
            PragmaMap::parse_pragma("!istanbul ignore next", false),
            Some(PragmaResult::Ignore(IgnoreType::Next))
        ));
    }

    #[test]
    fn parses_legal_line_pragma() {
        assert!(matches!(
            PragmaMap::parse_pragma("! v8 ignore next", false),
            Some(PragmaResult::Ignore(IgnoreType::Next))
        ));
        assert!(matches!(
            PragmaMap::parse_pragma("! istanbul ignore else", false),
            Some(PragmaResult::Ignore(IgnoreType::Else))
        ));
    }

    #[test]
    fn rejects_bang_only() {
        assert!(PragmaMap::parse_pragma("!", false).is_none());
        assert!(PragmaMap::parse_pragma("!!!", false).is_none());
    }

    #[test]
    fn rejects_non_pragma_legal_comment() {
        assert!(PragmaMap::parse_pragma("! Copyright (c) 2026", false).is_none());
    }

    #[test]
    fn next_token_start_skips_line_comments_for_every_line_terminator() {
        for (name, terminator) in
            [("LF", "\n"), ("CRLF", "\r\n"), ("CR", "\r"), ("LS", "\u{2028}"), ("PS", "\u{2029}")]
        {
            let source = format!("// bridge{terminator}next();");
            let expected = offset_of(&source, "next");
            assert_eq!(PragmaMap::next_token_start(&source, 0), Some(expected), "{name}");
        }
    }

    #[test]
    fn word_at_extracts_keyword() {
        assert_eq!(PragmaMap::word_at("else if (x)", 0), Some("else"));
        assert_eq!(PragmaMap::word_at("if (x)", 0), Some("if"));
        assert_eq!(PragmaMap::word_at("123abc", 0), None);
        assert_eq!(PragmaMap::word_at("", 0), None);
    }

    #[test]
    fn pragma_target_start_hops_past_else_to_chained_if() {
        let source = "if (a) {} /* istanbul ignore else */ else if (b) {}";
        let target = PragmaMap::pragma_target_start(source, &pragma_comment(source), true).unwrap();
        assert_eq!(target, offset_of(source, "if (b)"), "pragma must anchor on the chained `if`");
    }

    #[test]
    fn pragma_target_start_hops_past_else_through_inline_comment() {
        let source = "if (a) {} /* istanbul ignore else */ else /*c*/ if (b) {}";
        let target = PragmaMap::pragma_target_start(source, &pragma_comment(source), true).unwrap();
        assert_eq!(
            target,
            offset_of(source, "if (b)"),
            "pragma must hop past `else` and the inline comment to `if`"
        );
    }

    #[test]
    fn pragma_target_start_keeps_else_when_followed_by_block() {
        let source = "if (a) {} /* istanbul ignore else */ else { x }";
        let target = PragmaMap::pragma_target_start(source, &pragma_comment(source), true).unwrap();
        assert_eq!(
            target,
            offset_of(source, "else {"),
            "pragma stays on `else` when no chained `if` follows"
        );
    }
}
