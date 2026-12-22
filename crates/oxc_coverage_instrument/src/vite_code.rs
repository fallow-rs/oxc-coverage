//! Finds the code that Vite adds to a module, so that V8 conversion can leave
//! it out of the coverage.
//!
//! Vite rewrites imports, exports and `import.meta.env` before it runs a
//! module, and the added code can map back to the original `import` line. The
//! rules here are the ones that `@vitest/coverage-v8` passes to
//! `ast-v8-to-istanbul` as `ignoreNode`.

use oxc_ast::ast::{
    AssignmentExpression, AssignmentTarget, BindingPattern, CallExpression, ConditionalExpression,
    Expression, ExpressionStatement, IfStatement, Program, VariableDeclaration, VariableDeclarator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};

const SSR_IMPORT_PREFIX: &str = "__vite_ssr_import_";
const SSR_IMPORT_META: &str = "__vite_ssr_import_meta__";
const SSR_EXPORTS: &str = "__vite_ssr_exports__";
const SSR_EXPORT_DEFAULT: &str = "__vite_ssr_export_default__";
const SSR_EXPORT_CALLS: [&str; 2] = ["__vite_ssr_exportName__", "__vite_ssr_exportAll__"];
const CJS_IMPORT_PREFIX: &str = "__vite__cjsImport";
const SWC_DECORATE: &str = "_ts_decorate";

/// The parts of a module that come from Vite.
#[derive(Debug, Default)]
pub struct ViteCode {
    /// Code to leave out together with everything inside it.
    pub ignored: Vec<(u32, u32)>,
    /// Statement locations to leave out. The code inside them stays, because
    /// it can hold user code, such as the function of a default export.
    pub statements: Vec<Span>,
    /// Branch locations to leave out.
    pub branches: Vec<Span>,
}

impl ViteCode {
    pub fn collect(program: &Program<'_>) -> Self {
        let mut code = Self::default();
        code.visit_program(program);
        code
    }

    fn ignore(&mut self, span: Span) {
        self.ignored.push((span.start, span.end));
    }
}

impl<'a> Visit<'a> for ViteCode {
    fn visit_variable_declaration(&mut self, declaration: &VariableDeclaration<'a>) {
        if !declaration.declarations.is_empty()
            && declaration.declarations.iter().all(is_import_binding)
        {
            self.ignore(declaration.span);
            return;
        }
        walk::walk_variable_declaration(self, declaration);
    }

    fn visit_variable_declarator(&mut self, declarator: &VariableDeclarator<'a>) {
        if is_import_binding(declarator) {
            self.ignore(declarator.span);
            return;
        }
        if binding_name(&declarator.id) == Some(SSR_EXPORT_DEFAULT)
            && let Some(init) = &declarator.init
        {
            self.statements.push(init.span());
        }
        walk::walk_variable_declarator(self, declarator);
    }

    fn visit_expression_statement(&mut self, statement: &ExpressionStatement<'a>) {
        match &statement.expression {
            Expression::CallExpression(call) if is_vite_call(call) => {
                self.ignore(statement.span);
                return;
            }
            Expression::AssignmentExpression(assignment) => match assigned_member(assignment) {
                Some((object, "env")) if is_import_meta(object) => {
                    self.ignore(statement.span);
                    return;
                }
                Some((Expression::Identifier(object), _)) if object.name == SSR_EXPORTS => {
                    self.statements.push(statement.span);
                }
                _ => {}
            },
            _ => {}
        }
        walk::walk_expression_statement(self, statement);
    }

    fn visit_if_statement(&mut self, statement: &IfStatement<'a>) {
        // The test block of `if (import.meta.vitest)`.
        if let Expression::StaticMemberExpression(test) = &statement.test
            && test.property.name == "vitest"
            && is_import_meta(&test.object)
        {
            self.ignore(statement.span);
            return;
        }
        walk::walk_if_statement(self, statement);
    }

    fn visit_conditional_expression(&mut self, conditional: &ConditionalExpression<'a>) {
        let test = match &conditional.test {
            Expression::UnaryExpression(unary) if unary.operator.is_not() => &unary.argument,
            test => test,
        };
        // `const React = cjs.__esModule ? cjs.default : cjs`
        if let Expression::StaticMemberExpression(member) = test
            && member.property.name == "__esModule"
            && is_identifier_with_prefix(&member.object, CJS_IMPORT_PREFIX)
        {
            self.branches.push(conditional.span);
        }
        walk::walk_conditional_expression(self, conditional);
    }
}

/// `const __vite_ssr_import_0__ = await ...`, `const x = __vite_ssr_import_0__.a.b`
/// and the interop call `const React = ((m, n) => ...)(__vite__cjsImport0_react, 1)`.
fn is_import_binding(declarator: &VariableDeclarator<'_>) -> bool {
    let Some(name) = binding_name(&declarator.id) else {
        return false;
    };
    if name.starts_with(SSR_IMPORT_PREFIX) {
        return true;
    }
    match &declarator.init {
        Some(Expression::StaticMemberExpression(member)) => match &member.object {
            Expression::StaticMemberExpression(object) => {
                is_identifier_with_prefix(&object.object, SSR_IMPORT_PREFIX)
            }
            _ => false,
        },
        Some(Expression::CallExpression(call)) => {
            matches!(call.callee.get_inner_expression(), Expression::ArrowFunctionExpression(_))
                && call
                    .arguments
                    .first()
                    .and_then(|argument| argument.as_expression())
                    .is_some_and(|argument| is_identifier_with_prefix(argument, CJS_IMPORT_PREFIX))
        }
        _ => false,
    }
}

fn is_vite_call(call: &CallExpression<'_>) -> bool {
    match &call.callee {
        Expression::Identifier(callee) => {
            callee.name == SWC_DECORATE || SSR_EXPORT_CALLS.contains(&callee.name.as_str())
        }
        // `Object.defineProperty(__vite_ssr_exports__, ...)`
        Expression::StaticMemberExpression(callee) => {
            callee.property.name == "defineProperty"
                && call
                    .arguments
                    .first()
                    .and_then(|argument| argument.as_expression())
                    .is_some_and(|argument| is_identifier_with_prefix(argument, SSR_EXPORTS))
        }
        _ => false,
    }
}

fn assigned_member<'e, 'a>(
    assignment: &'e AssignmentExpression<'a>,
) -> Option<(&'e Expression<'a>, &'e str)> {
    match &assignment.left {
        AssignmentTarget::StaticMemberExpression(member) => {
            Some((&member.object, member.property.name.as_str()))
        }
        _ => None,
    }
}

fn is_import_meta(expression: &Expression<'_>) -> bool {
    match expression {
        Expression::Identifier(identifier) => identifier.name == SSR_IMPORT_META,
        Expression::ImportMeta(_) => true,
        _ => false,
    }
}

fn is_identifier_with_prefix(expression: &Expression<'_>, prefix: &str) -> bool {
    matches!(expression, Expression::Identifier(identifier) if identifier.name.starts_with(prefix))
}

fn binding_name<'p>(pattern: &'p BindingPattern<'_>) -> Option<&'p str> {
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => Some(identifier.name.as_str()),
        _ => None,
    }
}
