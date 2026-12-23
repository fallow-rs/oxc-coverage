//! The coverage setup: the declarations of the generated root bindings, built
//! as AST and inserted at the start of the program body.
//!
//! ```js
//! function cov_1abc() {
//!   var path = "src/a.js";
//!   var hash = "9f2c";
//!   var gcv = "__coverage__";
//!   var coverage = typeof globalThis !== "undefined" ? globalThis : /* global, self, this */;
//!   var coverageData = JSON.parse(`{"path":"src/a.js", ...}`);
//!   coverageData.hash = hash;
//!   if (!coverage[gcv]) { coverage[gcv] = {}; }
//!   if (!coverage[gcv][path] || coverage[gcv][path].hash !== hash) {
//!     coverage[gcv][path] = coverageData;
//!   }
//!   var actualCoverage = coverage[gcv][path];
//!   cov_1abc = function () { return actualCoverage; };
//!   return actualCoverage;
//! }
//! cov_1abc();
//! ```
//!
//! The coverage object comes from a hoisted function declaration, not from a
//! `var` initializer, and every counter calls it. A hoisted function of the
//! module can run before the module body, for example through an ES module
//! import cycle. The first call installs the coverage object and then replaces
//! the function with a getter for that object.
//!
//! The coverage data is one template literal that `JSON.parse` reads. The
//! size of the AST is then independent of the number of counters, and the
//! printer copies the text and does not walk a node for each map entry. A
//! program that declares a root binding named `JSON` gets the data as an
//! object literal.
//!
//! The setup reads globals of the host: `globalThis`, `global`, `self`,
//! `Object` and `Array`. A program can shadow each name with a root binding
//! that is not usable when the setup runs. A lexical binding is then in its
//! temporal dead zone, and a function of a script replaces the property of the
//! global object. The setup leaves such a name out of the chain that finds the
//! global object. It gets a shadowed `Object` or `Array` from the
//! `constructor` property of a literal.

use std::borrow::Cow;

use oxc_allocator::{Allocator, GetAllocator, Vec as ArenaVec};
use oxc_ast::{ast::*, builder::AstBuilder};
use oxc_semantic::Scoping;
use oxc_span::SPAN;
use oxc_syntax::{
    node::NodeId,
    operator::{
        AssignmentOperator, BinaryOperator, LogicalOperator, UnaryOperator, UpdateOperator,
    },
    reference::{Reference, ReferenceFlags},
    scope::{ScopeFlags, ScopeId},
    symbol::{SymbolFlags, SymbolId},
};

use super::bindings::{Binding, SetupBindings};
use super::json_literal::json_expression;

/// The values the coverage setup embeds.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SetupInputs<'i> {
    /// The key of the file in the global coverage object.
    pub path: &'i str,
    /// The stale-data guard. A file that runs again with another hash
    /// replaces the coverage object of the earlier run.
    pub hash: &'i str,
    /// The name of the global coverage variable, for example `__coverage__`.
    pub coverage_variable: &'i str,
    /// The initial coverage object of the file.
    pub coverage_json: CoverageJson<'i>,
}

impl<'i> SetupInputs<'i> {
    /// The values for one file, in the order of the fields.
    #[must_use]
    pub const fn new(
        path: &'i str,
        hash: &'i str,
        coverage_variable: &'i str,
        coverage_json: CoverageJson<'i>,
    ) -> Self {
        Self { path, hash, coverage_variable, coverage_json }
    }
}

/// The initial coverage object of a file as JSON text, and what the host knows
/// about that text.
///
/// The setup stores the text in a template literal. A backslash, a backtick, a
/// `${`, or a carriage return needs an escape there. This text is the largest
/// part of the output for a large file, so a host that can exclude these
/// characters saves one pass over it.
#[derive(Debug, Clone, Copy)]
pub struct CoverageJson<'i> {
    text: &'i str,
    needs_no_escape: bool,
}

impl<'i> CoverageJson<'i> {
    /// JSON text with any content. The setup tests each byte and adds the
    /// escapes.
    #[must_use]
    pub const fn new(text: &'i str) -> Self {
        Self { text, needs_no_escape: false }
    }

    /// JSON text that has no backslash, no backtick, no `$`, and no carriage
    /// return. The setup does not test the text.
    ///
    /// A serializer knows this when it writes no string with one of these
    /// characters and no string escape.
    ///
    /// # Panics
    ///
    /// A debug build panics when the text has one of these characters. A
    /// release build stores a template literal with another value.
    #[must_use]
    pub fn without_template_escapes(text: &'i str) -> Self {
        debug_assert!(
            !text.as_bytes().chunks(ESCAPE_SCAN_CHUNK).any(may_need_escape),
            "the coverage JSON has a character that needs an escape in a template literal"
        );
        Self { text, needs_no_escape: true }
    }
}

/// Insert the coverage setup at the start of `program.body`, after the
/// hashbang and the directive prologue, which Oxc keeps in separate fields.
///
/// `scoping` and `bindings` come from
/// [`instrument_counters`](super::instrument_counters). The function registers
/// every scope, symbol and reference of the setup in `scoping`. Every setup
/// node has an empty span, so the mappings of the source need no adjustment.
///
/// Returns the number of statements inserted. A host that adds declarations
/// of its own inserts them at that index.
pub fn insert_coverage_setup<'a>(
    allocator: &'a Allocator,
    program: &mut Program<'a>,
    scoping: &mut Scoping,
    bindings: &SetupBindings<'a>,
    inputs: &SetupInputs<'_>,
) -> usize {
    let nodes = Nodes { ast: AstBuilder::from_program(allocator, program) };
    let mut body = ArenaVec::with_capacity_in(program.body.len().saturating_add(5), &nodes.ast);
    let mut builder = SetupBuilder::new(&nodes, scoping);
    builder.coverage_function(bindings.coverage_function, inputs, &mut body);
    if let Some(truthy) = bindings.truthy {
        body.push(builder.truthy_helper(truthy, bindings.coverage_function));
    }
    if let Some(helper) = bindings.optional_chain {
        body.push(builder.optional_chain_helper(helper, bindings.coverage_function));
    }
    let inserted = body.len();
    body.append(&mut program.body);
    program.body = body;
    inserted
}

/// Build an expression that gives the global object of the host. The coverage
/// setup uses the same expression.
///
/// Use it for generated code that runs next to the setup and needs the global
/// object. `scoping` describes the program, and `coverage_function` is the name
/// of its coverage function.
///
/// The expression is correct only in this context:
///
/// - It is in the body of an ordinary function, and the code calls that
///   function without a receiver: `(function () { return <expression>; })()`.
///   An arrow function is not sufficient. The expression can read `this`. At
///   the top level of a CommonJS file, `this` is `module.exports`.
/// - It runs after the setup and before the first statement of the source. The
///   program can give a new value to a name that the expression reads. Keep
///   the result in a variable for later use.
/// - No scope between the expression and the root scope declares `globalThis`,
///   `global`, `self`, or the name of the coverage function.
///
/// Sloppy code and strict code can both use it. When the program declares
/// `globalThis`, a content security policy without `unsafe-eval` can reject the
/// last fallback, as it does for the setup.
///
/// The identifiers have no reference id, and `scoping` does not change. A host
/// that needs semantic data for them registers the references, or builds new
/// semantic data.
///
/// `ast` gives each node its id. Use the builder of the program that gets the
/// expression, from [`AstBuilder::from_program`]. The Oxc printer finds the
/// comments of a node by its id, so an id must be unique in the program.
pub fn global_object_expression<'a>(
    ast: &AstBuilder<'a>,
    scoping: &Scoping,
    coverage_function: &str,
) -> Expression<'a> {
    let allocator = ast.allocator();
    let nodes = Nodes { ast: AstBuilder::from_counter(allocator, ast.counter()) };
    global_object(&nodes, GlobalShadows::of_program(scoping), |name| {
        let name = match name {
            RootName::CoverageFunction => allocator.alloc_str(coverage_function),
            RootName::Global(name) => name,
        };
        Expression::new_identifier(SPAN, Ident::from(name), &nodes.ast)
    })
}

/// True when the program declares `globalThis` at run time.
///
/// Generated code can then not use that name for the global object: the name
/// can be in its temporal dead zone, or have a value of the program. A
/// TypeScript `declare` statement has no effect at run time and does not count.
pub fn program_declares_global_this(scoping: &Scoping) -> bool {
    Shadow::of_root_name(scoping, "globalThis") != Shadow::None
}

/// Bytes that `template_raw` tests in one step.
const ESCAPE_SCAN_CHUNK: usize = 64;

/// True when `chunk` has a byte that can need an escape in a template literal.
///
/// The loop has no branch and no early exit, so the compiler turns it into
/// vector comparisons. Most chunks of coverage data have no such byte.
fn may_need_escape(chunk: &[u8]) -> bool {
    let mut found = 0_u8;
    for &byte in chunk {
        found |= u8::from(byte == b'\\')
            | u8::from(byte == b'`')
            | u8::from(byte == b'\r')
            | u8::from(byte == b'$');
    }
    found != 0
}

/// Escape `text` for the raw text of a template literal with no
/// substitutions, so the cooked value of the literal is `text`.
fn template_raw(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut raw: Option<String> = None;
    // Every escaped byte is ASCII, so each slice of `text` below starts and
    // ends on a character boundary.
    let mut copied = 0;
    let mut chunk_start = 0_usize;
    for chunk in bytes.chunks(ESCAPE_SCAN_CHUNK) {
        if may_need_escape(chunk) {
            for (offset, &byte) in chunk.iter().enumerate() {
                let index = chunk_start.saturating_add(offset);
                let escape = match byte {
                    b'\\' | b'`' => "\\",
                    b'\r' => "\\r",
                    b'$' if bytes.get(index.saturating_add(1)) == Some(&b'{') => "\\",
                    _ => continue,
                };
                let raw =
                    raw.get_or_insert_with(|| String::with_capacity(text.len().saturating_add(16)));
                raw.push_str(&text[copied..index]);
                raw.push_str(escape);
                // A carriage return is replaced. Each other byte stays after
                // its backslash.
                copied = if byte == b'\r' { index.saturating_add(1) } else { index };
            }
        }
        chunk_start = chunk_start.saturating_add(chunk.len());
    }
    match raw {
        None => Cow::Borrowed(text),
        Some(mut raw) => {
            raw.push_str(&text[copied..]);
            Cow::Owned(raw)
        }
    }
}

/// The builders that need no scoping.
struct Nodes<'a> {
    ast: AstBuilder<'a>,
}

/// How a root binding of the program shadows a global of the host. The order is
/// from the weakest to the strongest effect on the setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shadow {
    /// No declaration exists at run time. A TypeScript `declare` statement
    /// describes the global of the host, but its symbol is in the scoping.
    None,
    /// Only `var` declarations. When the setup runs, the name has the value of
    /// the host in a script, and is `undefined` in a module.
    Var,
    /// A lexical declaration, an import or a function. When the setup runs, the
    /// name is in its temporal dead zone or has a value of the program.
    Value,
}

impl Shadow {
    fn of_declaration(flags: SymbolFlags) -> Self {
        let other_values =
            (SymbolFlags::Value | SymbolFlags::Import) - SymbolFlags::FunctionScopedVariable;
        if flags.is_ambient() || !flags.can_be_referenced_by_value() {
            Self::None
        } else if flags.intersects(other_values) {
            Self::Value
        } else {
            Self::Var
        }
    }

    /// How the program shadows the global `name` at run time. One symbol can
    /// have several declarations, so each one is tested.
    fn of_root_name(scoping: &Scoping, name: &'static str) -> Self {
        let Some(symbol) = root_value(scoping, name) else {
            return Self::None;
        };
        match scoping.symbol_redeclarations(symbol) {
            [] => Self::of_declaration(scoping.symbol_flags(symbol)),
            declarations => declarations
                .iter()
                .map(|declaration| Self::of_declaration(declaration.flags))
                .max()
                .unwrap_or(Self::None),
        }
    }
}

/// The root binding of the program with the name `name`, if it is a value.
fn root_value(scoping: &Scoping, name: &'static str) -> Option<SymbolId> {
    scoping
        .get_root_binding(Ident::from(name))
        .filter(|&symbol| scoping.symbol_flags(symbol).can_be_referenced_by_value())
}

/// A name that [`global_object`] reads.
#[derive(Debug, Clone, Copy)]
enum RootName {
    CoverageFunction,
    Global(&'static str),
}

/// How the program shadows each name that can give the global object.
#[derive(Debug, Clone, Copy)]
struct GlobalShadows {
    global_this: Shadow,
    global: Shadow,
    self_: Shadow,
}

impl GlobalShadows {
    fn of_program(scoping: &Scoping) -> Self {
        Self {
            global_this: Shadow::of_root_name(scoping, "globalThis"),
            global: Shadow::of_root_name(scoping, "global"),
            self_: Shadow::of_root_name(scoping, "self"),
        }
    }
}

/// `typeof globalThis !== "undefined" ? globalThis : ...`, then `global`, then
/// `self`, then `this`.
///
/// The chain has no name with a [`Shadow::Value`] declaration. It keeps a name
/// with only `var` declarations. In a script, the `var` has the value of the
/// host until its initializer runs. In a module or a function wrapper it is
/// `undefined`, and `typeof` selects the next operand.
///
/// When the program declares `globalThis` at run time, the operand after
/// `globalThis` is `this || (<global, then self>)`. The `this` of sloppy code
/// is the global object, and a property named `global` can be another object.
/// The last operand is then `cov_fn.constructor("return this")()`, which a
/// content security policy without `unsafe-eval` rejects. That call runs only
/// when all of these conditions are true:
///
/// - The program declares `globalThis`, and the chain does not keep it or it is
///   `undefined`.
/// - The setup is strict code, as in a module, so `this` is `undefined`.
/// - `global` and `self` are each left out of the chain or `undefined`.
///
/// `read` builds an identifier that reads the name.
fn global_object<'a>(
    n: &Nodes<'a>,
    shadows: GlobalShadows,
    mut read: impl FnMut(RootName) -> Expression<'a>,
) -> Expression<'a> {
    let this = Expression::new_this_expression(SPAN, &n.ast);
    let named = [("global", shadows.global), ("self", shadows.self_)];
    let rest = if shadows.global_this == Shadow::None {
        first_defined(n, &named, this, &mut read)
    } else {
        let function_constructor = n.member(read(RootName::CoverageFunction), "constructor");
        let global_getter = n.call(function_constructor, [n.string("return this")]);
        let last = n.call(global_getter, []);
        let named = first_defined(n, &named, last, &mut read);
        n.logical(this, LogicalOperator::Or, named)
    };
    first_defined(n, &[("globalThis", shadows.global_this)], rest, &mut read)
}

/// `typeof <name> !== "undefined" ? <name> : ...` for each name in order, then
/// `otherwise`. A name with a [`Shadow::Value`] declaration is left out.
fn first_defined<'a>(
    n: &Nodes<'a>,
    names: &[(&'static str, Shadow)],
    otherwise: Expression<'a>,
    read: &mut impl FnMut(RootName) -> Expression<'a>,
) -> Expression<'a> {
    let mut selected = otherwise;
    for &(name, shadow) in names.iter().rev() {
        if shadow == Shadow::Value {
            continue;
        }
        let operand = read(RootName::Global(name));
        let type_of =
            Expression::new_unary_expression(SPAN, UnaryOperator::Typeof, operand, &n.ast);
        let defined = n.binary(type_of, BinaryOperator::StrictInequality, n.string("undefined"));
        let value = read(RootName::Global(name));
        selected = Expression::new_conditional_expression(SPAN, defined, value, selected, &n.ast);
    }
    selected
}

struct SetupBuilder<'a, 's> {
    nodes: &'s Nodes<'a>,
    scoping: &'s mut Scoping,
    root: ScopeId,
}

impl<'a, 's> SetupBuilder<'a, 's> {
    fn new(nodes: &'s Nodes<'a>, scoping: &'s mut Scoping) -> Self {
        Self { nodes, root: scoping.root_scope_id(), scoping }
    }

    fn coverage_function(
        &mut self,
        function: Binding<'a>,
        inputs: &SetupInputs<'_>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        let n = self.nodes;
        let scope = self.scope(self.root, ScopeFlags::Function);
        let path = self.local("path", scope);
        let hash = self.local("hash", scope);
        let gcv = self.local("gcv", scope);
        let coverage = self.local("coverage", scope);
        let data = self.local("coverageData", scope);
        let actual = self.local("actualCoverage", scope);

        let mut body = ArenaVec::with_capacity_in(11, &n.ast);
        body.push(n.var(path, Some(n.string(inputs.path))));
        body.push(n.var(hash, Some(n.string(inputs.hash))));
        body.push(n.var(gcv, Some(n.string(inputs.coverage_variable))));
        let shadows = GlobalShadows::of_program(self.scoping);
        let global = global_object(n, shadows, |name| match name {
            RootName::CoverageFunction => self.read(function, scope),
            RootName::Global(name) => self.global(name, scope),
        });
        body.push(n.var(coverage, Some(global)));

        body.push(n.var(data, Some(self.coverage_data(inputs.coverage_json, coverage, scope))));
        let data_hash = n.member_target(self.read(data, scope), "hash");
        let hash_value = self.read(hash, scope);
        body.push(n.assign(data_hash, hash_value));

        let store = n.index(self.read(coverage, scope), self.read(gcv, scope));
        let missing_store = n.not(store);
        body.push(self.if_then(missing_store, scope, |this, block| {
            let store = n.index_target(this.read(coverage, block), this.read(gcv, block));
            let empty = Expression::new_object_expression(SPAN, ArenaVec::new_in(&n.ast), &n.ast);
            n.assign(store, empty)
        }));

        let slot = FileSlot { coverage, gcv, path, scope };
        let missing = n.not(self.file_slot(slot));
        let current_hash = n.member(self.file_slot(slot), "hash");
        let stale =
            n.binary(current_hash, BinaryOperator::StrictInequality, self.read(hash, scope));
        let missing_or_stale = n.logical(missing, LogicalOperator::Or, stale);
        // A path that is literally `__proto__` cannot be installed with
        // `coverage[gcv][path] = ...`: that write would reach
        // `Object.prototype` instead of adding a key, so it goes through
        // `Object.defineProperty`.
        if inputs.path == "__proto__" {
            let not_own = n.not(self.has_own_property(slot));
            let test = n.logical(not_own, LogicalOperator::Or, missing_or_stale);
            body.push(self.if_then(test, scope, |this, block| {
                this.define_file_slot(FileSlot { scope: block, ..slot }, data)
            }));
        } else {
            body.push(self.if_then(missing_or_stale, scope, |this, block| {
                let store = n.index(this.read(coverage, block), this.read(gcv, block));
                let target = n.index_target(store, this.read(path, block));
                n.assign(target, this.read(data, block))
            }));
        }

        body.push(n.var(actual, Some(self.file_slot(slot))));

        let getter_scope = self.scope(scope, ScopeFlags::Function);
        let mut getter_body = ArenaVec::with_capacity_in(1, &n.ast);
        getter_body.push(n.return_value(self.read(actual, getter_scope)));
        let getter = Expression::new_function_expression_with_scope_id_and_pure_and_pife(
            SPAN,
            FunctionType::FunctionExpression,
            None,
            false,
            false,
            false,
            None,
            None,
            n.params(&[]),
            None,
            Some(FunctionBody::boxed(SPAN, ArenaVec::new_in(&n.ast), getter_body, &n.ast)),
            getter_scope,
            false,
            false,
            &n.ast,
        );
        let function_target = self.write_target(function, scope);
        body.push(n.assign(function_target, getter));
        body.push(n.return_value(self.read(actual, scope)));

        out.push(n.function_declaration(function, scope, &[], body));
        let call = n.call(self.read(function, self.root), []);
        out.push(Statement::new_expression_statement(SPAN, call, &n.ast));
    }

    /// The expression that gives the coverage data: `JSON.parse` of a
    /// template literal.
    ///
    /// A root binding of the program named `JSON` can make that object
    /// unusable when the setup runs. A lexical binding is in its temporal dead
    /// zone, and a function declaration of a script replaces the property of
    /// the global object. The data is then an object literal. Text that has
    /// no literal form goes to the `JSON` property of the global object.
    fn coverage_data(
        &mut self,
        json: CoverageJson<'_>,
        coverage: Binding<'a>,
        scope: ScopeId,
    ) -> Expression<'a> {
        let n = self.nodes;
        let json_object = if self.program_binding("JSON").is_some() {
            if let Some(literal) = json_expression(json.text, &n.ast) {
                return literal;
            }
            n.member(self.read(coverage, scope), "JSON")
        } else {
            self.global("JSON", scope)
        };
        n.call(n.member(json_object, "parse"), [n.template(json)])
    }

    /// The `Object` constructor of the host: `Object`, or `({}).constructor`
    /// when the program shadows that name.
    fn object_constructor(&mut self, scope: ScopeId) -> Expression<'a> {
        if self.shadow("Object") == Shadow::None {
            return self.global("Object", scope);
        }
        let ast = &self.nodes.ast;
        let literal = Expression::new_object_expression(SPAN, ArenaVec::new_in(ast), ast);
        self.nodes.member(literal, "constructor")
    }

    /// The `Array` constructor of the host: `Array`, or `[].constructor` when
    /// the program shadows that name.
    fn array_constructor(&mut self, scope: ScopeId) -> Expression<'a> {
        if self.shadow("Array") == Shadow::None {
            return self.global("Array", scope);
        }
        let ast = &self.nodes.ast;
        let literal = Expression::new_array_expression(SPAN, ArenaVec::new_in(ast), ast);
        self.nodes.member(literal, "constructor")
    }

    /// The truthy-value helper. It counts a value that is truthy and, as in
    /// Istanbul, not trivial: not an empty array and not an empty plain
    /// object. An object that is not plain, such as a class instance, always
    /// counts. Uses `Object.keys` so getters do not run, keeps `val` local so
    /// re-entrant proxy traps keep the outer value, and catches traps that
    /// throw.
    fn truthy_helper(
        &mut self,
        helper: Binding<'a>,
        coverage_function: Binding<'a>,
    ) -> Statement<'a> {
        let n = self.nodes;
        let scope = self.scope(self.root, ScopeFlags::Function);
        let val = self.local("val", scope);
        let id = self.local("id", scope);
        let idx = self.local("idx", scope);
        let count = self.local("count", scope);

        let outer_scope = self.scope(scope, ScopeFlags::empty());
        let mut outer_body = ArenaVec::with_capacity_in(3, &n.ast);
        outer_body.push(n.var(count, Some(Expression::new_boolean_literal(SPAN, true, &n.ast))));

        let typeof_val = Expression::new_unary_expression(
            SPAN,
            UnaryOperator::Typeof,
            self.read(val, outer_scope),
            &n.ast,
        );
        let is_object = n.binary(typeof_val, BinaryOperator::StrictEquality, n.string("object"));
        outer_body.push(self.if_then(is_object, outer_scope, |this, obj_scope| {
            this.truthy_object_check(val, count, obj_scope)
        }));

        let should_count = self.read(count, outer_scope);
        outer_body.push(self.if_then(should_count, outer_scope, |this, block| {
            let slot = this.read(idx, block);
            this.helper_counter(coverage_function, "bT", id, slot, block)
        }));

        let outer_block =
            Statement::new_block_statement_with_scope_id(SPAN, outer_body, outer_scope, &n.ast);
        let outer_if =
            Statement::new_if_statement(SPAN, self.read(val, scope), outer_block, None, &n.ast);

        let mut body = ArenaVec::with_capacity_in(2, &n.ast);
        body.push(outer_if);
        body.push(n.return_value(self.read(val, scope)));

        n.function_declaration(helper, scope, &[val, id, idx], body)
    }

    /// `try { if (Array.isArray(val)) { count = val.length > 0; } else if
    /// (Object.getPrototypeOf(val) === Object.prototype) { count =
    /// Object.keys(val).length > 0; } } catch {}`
    fn truthy_object_check(
        &mut self,
        val: Binding<'a>,
        count: Binding<'a>,
        obj_scope: ScopeId,
    ) -> Statement<'a> {
        let n = self.nodes;
        let try_scope = self.scope(obj_scope, ScopeFlags::empty());
        let is_array = n.member(self.array_constructor(try_scope), "isArray");
        let is_array_call = n.call(is_array, [self.read(val, try_scope)]);

        let array_scope = self.scope(try_scope, ScopeFlags::empty());
        let array_len = n.member(self.read(val, array_scope), "length");
        let mut array_body = ArenaVec::with_capacity_in(1, &n.ast);
        array_body.push(n.assign(self.write_target(count, array_scope), array_len));
        let array_block =
            Statement::new_block_statement_with_scope_id(SPAN, array_body, array_scope, &n.ast);

        let get_proto = n.member(self.object_constructor(try_scope), "getPrototypeOf");
        let proto = n.call(get_proto, [self.read(val, try_scope)]);
        let obj_proto = n.member(self.object_constructor(try_scope), "prototype");
        let is_plain = n.binary(proto, BinaryOperator::StrictEquality, obj_proto);
        let plain_if = self.if_then(is_plain, try_scope, |this, plain_scope| {
            let keys = n.member(this.object_constructor(plain_scope), "keys");
            let keys_call = n.call(keys, [this.read(val, plain_scope)]);
            let keys_len =
                n.binary(n.member(keys_call, "length"), BinaryOperator::GreaterThan, n.number(0.0));
            n.assign(this.write_target(count, plain_scope), keys_len)
        });

        let if_branch =
            Statement::new_if_statement(SPAN, is_array_call, array_block, Some(plain_if), &n.ast);
        let mut try_body = ArenaVec::with_capacity_in(1, &n.ast);
        try_body.push(if_branch);
        let try_block = BlockStatement::boxed_with_scope_id(SPAN, try_body, try_scope, &n.ast);

        let catch_scope = self.scope(obj_scope, ScopeFlags::CatchClause);
        let catch_body_scope = self.scope(catch_scope, ScopeFlags::empty());
        let catch_block = BlockStatement::boxed_with_scope_id(
            SPAN,
            ArenaVec::new_in(&n.ast),
            catch_body_scope,
            &n.ast,
        );
        let handler =
            CatchClause::boxed_with_scope_id(SPAN, None, catch_block, catch_scope, &n.ast);
        Statement::new_try_statement(SPAN, try_block, Some(handler), None, &n.ast)
    }

    /// The optional-chain helper. It counts arm 0 when the value is `null` or
    /// `undefined`, so the link stops the chain, and arm 1 otherwise. It
    /// returns the value, so the native `?.` semantics stay.
    fn optional_chain_helper(
        &mut self,
        helper: Binding<'a>,
        coverage_function: Binding<'a>,
    ) -> Statement<'a> {
        let n = self.nodes;
        let scope = self.scope(self.root, ScopeFlags::Function);
        let val = self.local("val", scope);
        let id = self.local("id", scope);

        let nullish = n.binary(
            self.read(val, scope),
            BinaryOperator::Equality,
            Expression::new_null_literal(SPAN, &n.ast),
        );
        let arm = Expression::new_conditional_expression(
            SPAN,
            nullish,
            n.number(0.0),
            n.number(1.0),
            &n.ast,
        );
        let mut body = ArenaVec::with_capacity_in(2, &n.ast);
        body.push(self.helper_counter(coverage_function, "b", id, arm, scope));
        body.push(n.return_value(self.read(val, scope)));
        n.function_declaration(helper, scope, &[val, id], body)
    }

    /// `++cov_fn().<map>[id][<slot>];`
    fn helper_counter(
        &mut self,
        coverage_function: Binding<'a>,
        map: &'static str,
        id: Binding<'a>,
        slot: Expression<'a>,
        scope: ScopeId,
    ) -> Statement<'a> {
        let n = self.nodes;
        let coverage = n.call(self.read(coverage_function, scope), []);
        let map = n.member(coverage, map);
        let branch = n.index(map, self.read(id, scope));
        let counter = n.index_member(branch, slot);
        let increment = Expression::new_update_expression(
            SPAN,
            UpdateOperator::Increment,
            true,
            SimpleAssignmentTarget::from(counter),
            &n.ast,
        );
        Statement::new_expression_statement(SPAN, increment, &n.ast)
    }

    /// `coverage[gcv][path]`
    fn file_slot(&mut self, slot: FileSlot<'a>) -> Expression<'a> {
        let n = self.nodes;
        let store = n.index(self.read(slot.coverage, slot.scope), self.read(slot.gcv, slot.scope));
        n.index(store, self.read(slot.path, slot.scope))
    }

    /// `Object.prototype.hasOwnProperty.call(coverage[gcv], path)`
    fn has_own_property(&mut self, slot: FileSlot<'a>) -> Expression<'a> {
        let n = self.nodes;
        let prototype = n.member(self.object_constructor(slot.scope), "prototype");
        let has_own = n.member(prototype, "hasOwnProperty");
        let call = n.member(has_own, "call");
        let store = n.index(self.read(slot.coverage, slot.scope), self.read(slot.gcv, slot.scope));
        n.call(call, [store, self.read(slot.path, slot.scope)])
    }

    /// `Object.defineProperty(coverage[gcv], path, { value: coverageData,
    /// enumerable: true, writable: true, configurable: true });`
    fn define_file_slot(&mut self, slot: FileSlot<'a>, data: Binding<'a>) -> Statement<'a> {
        let n = self.nodes;
        let define = n.member(self.object_constructor(slot.scope), "defineProperty");
        let store = n.index(self.read(slot.coverage, slot.scope), self.read(slot.gcv, slot.scope));
        let mut properties = ArenaVec::with_capacity_in(4, &n.ast);
        properties.push(n.property("value", self.read(data, slot.scope)));
        for flag in ["enumerable", "writable", "configurable"] {
            let enabled = Expression::new_boolean_literal(SPAN, true, &n.ast);
            properties.push(n.property(flag, enabled));
        }
        let descriptor = Expression::new_object_expression(SPAN, properties, &n.ast);
        let call = n.call(define, [store, self.read(slot.path, slot.scope), descriptor]);
        Statement::new_expression_statement(SPAN, call, &n.ast)
    }

    /// `if (<test>) { <statement> }`, with a scope for the block. `statement`
    /// builds the statement with that scope, so each reference in the block
    /// records the scope of the block.
    fn if_then(
        &mut self,
        test: Expression<'a>,
        parent: ScopeId,
        statement: impl FnOnce(&mut Self, ScopeId) -> Statement<'a>,
    ) -> Statement<'a> {
        let scope = self.scope(parent, ScopeFlags::empty());
        let statement = statement(self, scope);
        let mut body = ArenaVec::with_capacity_in(1, &self.nodes.ast);
        body.push(statement);
        let block =
            Statement::new_block_statement_with_scope_id(SPAN, body, scope, &self.nodes.ast);
        Statement::new_if_statement(SPAN, test, block, None, &self.nodes.ast)
    }

    fn scope(&mut self, parent: ScopeId, flags: ScopeFlags) -> ScopeId {
        let flags = self.scoping.get_new_scope_flags(flags, parent);
        self.scoping.add_scope(Some(parent), NodeId::DUMMY, flags)
    }

    /// Declare a `var` or a parameter of a setup function.
    fn local(&mut self, name: &'static str, scope: ScopeId) -> Binding<'a> {
        let symbol = self.scoping.create_symbol(
            SPAN,
            Ident::from(name),
            SymbolFlags::FunctionScopedVariable,
            scope,
            NodeId::DUMMY,
        );
        self.scoping.add_binding(scope, Ident::from(name), symbol);
        Binding { name, symbol }
    }

    fn reference(
        &mut self,
        binding: Binding<'a>,
        scope: ScopeId,
        flags: ReferenceFlags,
    ) -> oxc_syntax::reference::ReferenceId {
        let reference = self.scoping.create_reference(Reference::new_with_symbol_id(
            NodeId::DUMMY,
            binding.symbol,
            scope,
            flags,
        ));
        self.scoping.add_resolved_reference(binding.symbol, reference);
        reference
    }

    fn read(&mut self, binding: Binding<'a>, scope: ScopeId) -> Expression<'a> {
        let n = self.nodes;
        let reference = self.reference(binding, scope, ReferenceFlags::Read);
        Expression::new_identifier_with_reference_id(
            SPAN,
            Ident::from(binding.name),
            reference,
            &n.ast,
        )
    }

    fn write_target(&mut self, binding: Binding<'a>, scope: ScopeId) -> AssignmentTarget<'a> {
        let n = self.nodes;
        let reference = self.reference(binding, scope, ReferenceFlags::Write);
        AssignmentTarget::new_assignment_target_identifier_with_reference_id(
            SPAN,
            Ident::from(binding.name),
            reference,
            &n.ast,
        )
    }

    /// The root binding of the program with the name `name`, if it is a value.
    /// A setup function declares no binding with the name of a global it reads.
    fn program_binding(&self, name: &'static str) -> Option<Binding<'a>> {
        root_value(self.scoping, name).map(|symbol| Binding { name, symbol })
    }

    fn shadow(&self, name: &'static str) -> Shadow {
        Shadow::of_root_name(self.scoping, name)
    }

    /// Read a global such as `Object`. The reference resolves to a binding of
    /// the program with that name when one exists, as it does in a new semantic
    /// pass, and is unresolved otherwise. That binding is a `var` or a
    /// TypeScript `declare` statement: the setup does not read a name that
    /// another declaration shadows.
    fn global(&mut self, name: &'static str, scope: ScopeId) -> Expression<'a> {
        if let Some(binding) = self.program_binding(name) {
            return self.read(binding, scope);
        }
        let n = self.nodes;
        let reference = self.scoping.create_reference(Reference::new(
            NodeId::DUMMY,
            scope,
            ReferenceFlags::Read,
        ));
        self.scoping.add_root_unresolved_reference(Ident::from(name), reference);
        Expression::new_identifier_with_reference_id(SPAN, Ident::from(name), reference, &n.ast)
    }
}

impl<'a> Nodes<'a> {
    fn property(&self, key: &'static str, value: Expression<'a>) -> ObjectPropertyKind<'a> {
        ObjectPropertyKind::new_object_property(
            SPAN,
            PropertyKey::new_static_identifier(SPAN, key, &self.ast),
            value,
            false,
            &self.ast,
        )
    }

    fn function_declaration(
        &self,
        function: Binding<'a>,
        scope: ScopeId,
        params: &[Binding<'a>],
        body: ArenaVec<'a, Statement<'a>>,
    ) -> Statement<'a> {
        let id = BindingIdentifier::new_with_symbol_id(
            SPAN,
            Ident::from(function.name),
            function.symbol,
            &self.ast,
        );
        Statement::new_function_declaration_with_scope_id_and_pure_and_pife(
            SPAN,
            FunctionType::FunctionDeclaration,
            Some(id),
            false,
            false,
            false,
            None,
            None,
            self.params(params),
            None,
            Some(FunctionBody::boxed(SPAN, ArenaVec::new_in(&self.ast), body, &self.ast)),
            scope,
            false,
            false,
            &self.ast,
        )
    }

    fn params(&self, params: &[Binding<'a>]) -> oxc_allocator::Box<'a, FormalParameters<'a>> {
        let mut items = ArenaVec::with_capacity_in(params.len(), &self.ast);
        for param in params {
            items.push(FormalParameter::new(
                SPAN,
                ArenaVec::new_in(&self.ast),
                self.pattern(*param),
                None,
                None,
                false,
                None,
                false,
                false,
                &self.ast,
            ));
        }
        FormalParameters::boxed(SPAN, FormalParameterKind::FormalParameter, items, None, &self.ast)
    }

    fn pattern(&self, binding: Binding<'a>) -> BindingPattern<'a> {
        BindingPattern::new_binding_identifier_with_symbol_id(
            SPAN,
            Ident::from(binding.name),
            binding.symbol,
            &self.ast,
        )
    }

    /// `var <binding> = <init>;`
    fn var(&self, binding: Binding<'a>, init: Option<Expression<'a>>) -> Statement<'a> {
        let mut declarations = ArenaVec::with_capacity_in(1, &self.ast);
        declarations.push(VariableDeclarator::new(
            SPAN,
            self.pattern(binding),
            None,
            init,
            false,
            &self.ast,
        ));
        Statement::new_variable_declaration(
            SPAN,
            VariableDeclarationKind::Var,
            declarations,
            false,
            &self.ast,
        )
    }

    /// `<target> = <value>;`
    fn assign(&self, target: AssignmentTarget<'a>, value: Expression<'a>) -> Statement<'a> {
        let assignment = Expression::new_assignment_expression(
            SPAN,
            AssignmentOperator::Assign,
            target,
            value,
            &self.ast,
        );
        Statement::new_expression_statement(SPAN, assignment, &self.ast)
    }

    fn return_value(&self, value: Expression<'a>) -> Statement<'a> {
        Statement::new_return_statement(SPAN, Some(value), &self.ast)
    }

    fn call<const N: usize>(
        &self,
        callee: Expression<'a>,
        arguments: [Expression<'a>; N],
    ) -> Expression<'a> {
        let mut list = ArenaVec::with_capacity_in(N, &self.ast);
        list.extend(arguments.into_iter().map(Argument::from));
        Expression::new_call_expression(SPAN, callee, None, list, false, &self.ast)
    }

    fn member(&self, object: Expression<'a>, property: &'static str) -> Expression<'a> {
        Expression::from(self.static_member(object, property))
    }

    fn member_target(
        &self,
        object: Expression<'a>,
        property: &'static str,
    ) -> AssignmentTarget<'a> {
        AssignmentTarget::from(self.static_member(object, property))
    }

    fn static_member(
        &self,
        object: Expression<'a>,
        property: &'static str,
    ) -> MemberExpression<'a> {
        MemberExpression::new_static_member_expression(
            SPAN,
            object,
            IdentifierName::new(SPAN, property, &self.ast),
            false,
            &self.ast,
        )
    }

    fn index(&self, object: Expression<'a>, property: Expression<'a>) -> Expression<'a> {
        Expression::from(self.index_member(object, property))
    }

    fn index_target(
        &self,
        object: Expression<'a>,
        property: Expression<'a>,
    ) -> AssignmentTarget<'a> {
        AssignmentTarget::from(self.index_member(object, property))
    }

    fn index_member(
        &self,
        object: Expression<'a>,
        property: Expression<'a>,
    ) -> MemberExpression<'a> {
        MemberExpression::new_computed_member_expression(SPAN, object, property, false, &self.ast)
    }

    fn not(&self, operand: Expression<'a>) -> Expression<'a> {
        Expression::new_unary_expression(SPAN, UnaryOperator::LogicalNot, operand, &self.ast)
    }

    fn binary(
        &self,
        left: Expression<'a>,
        operator: BinaryOperator,
        right: Expression<'a>,
    ) -> Expression<'a> {
        Expression::new_binary_expression(SPAN, left, operator, right, &self.ast)
    }

    fn logical(
        &self,
        left: Expression<'a>,
        operator: LogicalOperator,
        right: Expression<'a>,
    ) -> Expression<'a> {
        Expression::new_logical_expression(SPAN, left, operator, right, &self.ast)
    }

    fn string(&self, value: &str) -> Expression<'a> {
        Expression::new_string_literal(SPAN, self.ast.allocator().alloc_str(value), None, &self.ast)
    }

    fn number(&self, value: f64) -> Expression<'a> {
        Expression::new_numeric_literal(SPAN, value, None, &self.ast)
    }

    /// A template literal with no substitutions whose cooked value is the
    /// text of `json`.
    fn template(&self, json: CoverageJson<'_>) -> Expression<'a> {
        let allocator = self.ast.allocator();
        let cooked: &'a str = allocator.alloc_str(json.text);
        let raw: &'a str = if json.needs_no_escape {
            cooked
        } else {
            match template_raw(json.text) {
                Cow::Borrowed(_) => cooked,
                Cow::Owned(raw) => allocator.alloc_str(&raw),
            }
        };
        let value = TemplateElementValue { raw: Str::from(raw), cooked: Some(cooked.into()) };
        let mut quasis = ArenaVec::with_capacity_in(1, &self.ast);
        quasis.push(TemplateElement::new(SPAN, value, true, &self.ast));
        Expression::new_template_literal(SPAN, quasis, ArenaVec::new_in(&self.ast), &self.ast)
    }
}

/// The locals that name the coverage object of the file,
/// `coverage[gcv][path]`, and the scope that reads them.
#[derive(Clone, Copy)]
struct FileSlot<'a> {
    coverage: Binding<'a>,
    gcv: Binding<'a>,
    path: Binding<'a>,
    scope: ScopeId,
}

#[cfg(test)]
mod tests {
    use super::template_raw;

    #[test]
    fn template_raw_borrows_text_that_needs_no_escape() {
        assert!(matches!(template_raw(r#"{"a":"$1 {x}"}"#), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn template_raw_escapes_each_character_that_ends_or_alters_the_literal() {
        assert_eq!(template_raw(r#"a\"b"#), r#"a\\"b"#);
        assert_eq!(template_raw("a`b"), "a\\`b");
        assert_eq!(template_raw("a${b}$c"), "a\\${b}$c");
        assert_eq!(template_raw("a\r\nb"), "a\\r\nb");
        assert_eq!(template_raw("\\é`"), "\\\\é\\`");
    }

    #[test]
    fn template_raw_escapes_across_the_scan_chunks() {
        let filler = "é".repeat(100);
        let text = format!("{filler}$") + "{" + &format!("{filler}`{filler}\r");
        let expected = format!("{filler}\\$") + "{" + &format!("{filler}\\`{filler}\\r");
        assert_eq!(template_raw(&text), expected);
        // A `$` that ends one chunk and a `{` that starts the next one.
        let split = format!("{}$", "a".repeat(63)) + "{b}";
        assert_eq!(template_raw(&split), format!("{}\\$", "a".repeat(63)) + "{b}");
    }
}
