//! Coverage records the transform produces.
//!
//! Every location is an Oxc byte [`Span`] into the host source text. The
//! kernel has no line, column or serialization model: a host converts the
//! spans to the position convention of its coverage format after the
//! traverse.

use oxc_span::Span;

/// One function counter, at the index of its counter id.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FunctionRecord {
    /// The declared name, the inferred name, or `(anonymous_N)`.
    pub name: String,
    /// The span of the name, or a one-character marker where a name would be.
    pub decl: Span,
    /// The span of the function body.
    pub body: Span,
}

/// The syntax that produced a branch counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchKind {
    /// An `if` statement.
    If,
    /// A `switch` statement.
    Switch,
    /// A conditional (`a ? b : c`) expression.
    Conditional,
    /// A logical expression or a logical assignment.
    Logical,
    /// A parameter default or a destructuring default.
    DefaultArgument,
    /// One `?.` link of an optional chain.
    OptionalChain,
}

/// One branch counter, at the index of its counter id.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BranchRecord {
    /// The syntax that produced the branch.
    pub kind: BranchKind,
    /// The span of the whole branching construct.
    pub span: Span,
    /// One span per arm, at the index of the arm counter. `None` is an arm
    /// with no source location, such as the implicit `else` of an `if` in the
    /// strict Istanbul profile. A record with no arms has no counter in the
    /// program.
    pub arms: Vec<Option<Span>>,
}

/// The coverage records of one program, in counter id order.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct CoverageMetadata {
    /// One span per statement counter.
    pub statements: Vec<Span>,
    /// One record per function counter.
    pub functions: Vec<FunctionRecord>,
    /// One record per branch counter.
    pub branches: Vec<BranchRecord>,
    /// The span of the code each arm runs, parallel to `branches[i].arms`.
    /// An empty span marks an arm with no code of its own. Empty unless
    /// [`TransformOptions::record_arm_bodies`](super::TransformOptions::record_arm_bodies)
    /// is set.
    pub branch_arm_bodies: Vec<Vec<Span>>,
    /// The ids of the branches that also have a truthy-value counter. Empty
    /// unless [`TransformOptions::report_logic`](super::TransformOptions::report_logic)
    /// is set.
    ///
    /// The helper of the setup runs `++cov_fn().bT[id][arm]`. For each id in
    /// this list, the coverage data of the host needs a `bT[id]` array with
    /// one zero for each arm of `branches[id]`. Without it, the instrumented
    /// program throws a `TypeError` when the helper counts a value.
    pub logical_branch_ids: Vec<usize>,
}

/// A coverage pragma comment that the transform found but did not apply.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnhandledPragma {
    /// The comment text, without the comment delimiters.
    pub comment: String,
    /// The span of the comment.
    pub span: Span,
}
