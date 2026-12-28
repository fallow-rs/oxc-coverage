//! The root bindings the transform generates: the coverage function and its
//! helpers, their collision-free names, and their symbols.

use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, Ident};
use oxc_semantic::Scoping;
use oxc_span::SPAN;
use oxc_syntax::node::NodeId;
use oxc_syntax::reference::{Reference, ReferenceFlags};
use oxc_syntax::scope::ScopeId;
use oxc_syntax::symbol::{SymbolFlags, SymbolId};
use oxc_traverse::TraverseCtx;

use super::{CoverageState, TransformOptions};

/// The suffixes the transform itself appends to the coverage function name:
/// the function, the truthy-value helper, and the optional-chain helper.
const KERNEL_SUFFIXES: [&str; 3] = ["", "_bt", "_oc"];

/// The names of the root bindings the transform generates for one program.
///
/// Resolve them once before the traverse. The result is free of collisions
/// with every binding and every unresolved reference of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageBindings {
    coverage_function: String,
}

impl CoverageBindings {
    /// Choose the coverage function name for `file_path`.
    ///
    /// The base name is `cov_` plus a hash of `file_path`. When the program
    /// already uses that name, or the name plus one of the helper suffixes,
    /// a numeric suffix makes it unique. `reserved_suffixes` lists more
    /// suffixes the host appends to the name for bindings of its own.
    ///
    /// # Panics
    ///
    /// Panics when the program uses every name up to the suffix `u32::MAX`.
    pub fn resolve(file_path: &str, scoping: &Scoping, reserved_suffixes: &[&str]) -> Self {
        let Self { coverage_function: base } = Self::unchecked(file_path);
        if binding_is_available(&base, scoping, reserved_suffixes) {
            return Self { coverage_function: base };
        }
        let mut suffix = 1_u32;
        loop {
            let candidate = format!("{base}_{suffix}");
            if binding_is_available(&candidate, scoping, reserved_suffixes) {
                return Self { coverage_function: candidate };
            }
            suffix = suffix.checked_add(1).expect("coverage binding suffix space exhausted");
        }
    }

    /// Take the base name for `file_path` with no collision check. Use this
    /// only when no code is printed from the program.
    pub fn unchecked(file_path: &str) -> Self {
        Self { coverage_function: format!("cov_{}", djb31_hex(file_path)) }
    }

    /// The name of the coverage function. Every helper name starts with it.
    pub fn coverage_function(&self) -> &str {
        &self.coverage_function
    }
}

fn binding_is_available(candidate: &str, scoping: &Scoping, reserved_suffixes: &[&str]) -> bool {
    let symbol_conflicts = |symbol: &str| {
        KERNEL_SUFFIXES
            .iter()
            .chain(reserved_suffixes)
            .any(|suffix| symbol_is_generated_binding(symbol, candidate, suffix))
    };
    let declared_names_available = scoping
        .iter_bindings()
        .all(|(_, bindings)| bindings.keys().all(|symbol| !symbol_conflicts(symbol.as_str())));
    declared_names_available
        && scoping
            .root_unresolved_references()
            .keys()
            .all(|symbol| !symbol_conflicts(symbol.as_str()))
}

fn symbol_is_generated_binding(symbol: &str, candidate: &str, suffix: &str) -> bool {
    symbol.len() == candidate.len().saturating_add(suffix.len())
        && symbol.starts_with(candidate)
        && symbol.ends_with(suffix)
}

/// Stable DJB31 hex hash. The coverage function name uses it, and a host can
/// use it for the stale-data guard hash of the coverage object.
pub fn djb31_hex(input: &str) -> String {
    // A host hashes the coverage JSON, which is megabytes for a large file.
    // One multiplication for each byte has to wait for the one before it, so
    // the loop adds eight bytes with one step of the hash.
    let (words, rest) = input.as_bytes().as_chunks::<8>();
    let hash = words
        .iter()
        .fold(0_u64, |hash, word| hash.wrapping_mul(31_u64.pow(8)).wrapping_add(djb31_word(*word)));
    let hash =
        rest.iter().fold(hash, |hash, byte| hash.wrapping_mul(31).wrapping_add(u64::from(*byte)));
    format!("{hash:x}")
}

/// The DJB31 hash of eight bytes. Each step joins neighbor lanes of the word
/// into lanes of twice the width, and no lane overflows.
const fn djb31_word(bytes: [u8; 8]) -> u64 {
    const BYTES: u64 = 0x00ff_00ff_00ff_00ff;
    const PAIRS: u64 = 0x0000_ffff_0000_ffff;
    const QUADS: u64 = 0x0000_0000_ffff_ffff;
    // In little-endian order, the low lane holds the earlier bytes.
    let word = u64::from_le_bytes(bytes);
    let pairs = (word & BYTES) * 31 + ((word >> 8) & BYTES);
    let quads = (pairs & PAIRS) * 31_u64.pow(2) + ((pairs >> 16) & PAIRS);
    (quads & QUADS) * 31_u64.pow(4) + (quads >> 32)
}

/// A generated root binding: its arena-interned name and the symbol the
/// transform declared for it, so every identifier that names it is a resolved
/// reference.
#[derive(Debug, Clone, Copy)]
pub struct Binding<'a> {
    pub(super) name: &'a str,
    pub(super) symbol: SymbolId,
}

impl<'a> Binding<'a> {
    fn declare(
        allocator: &'a Allocator,
        scoping: &mut Scoping,
        name: &str,
        flags: SymbolFlags,
    ) -> Self {
        let name = allocator.alloc_str(name);
        let root = scoping.root_scope_id();
        let symbol = scoping.create_symbol(SPAN, Ident::from(name), flags, root, NodeId::DUMMY);
        scoping.add_binding(root, Ident::from(name), symbol);
        Self { name, symbol }
    }

    /// Build an identifier expression that reads this binding.
    pub(super) fn read(self, ctx: &mut TraverseCtx<'a, CoverageState>) -> Expression<'a> {
        ctx.create_bound_ident_expr(SPAN, Ident::from(self.name), self.symbol, ReferenceFlags::Read)
    }

    /// A read of the binding from `scope`. Use it when the identifier goes
    /// into a scope that is not the current scope of the traversal.
    pub(super) fn read_in(
        self,
        scope: ScopeId,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) -> Expression<'a> {
        let reference =
            Reference::new_with_symbol_id(NodeId::DUMMY, self.symbol, scope, ReferenceFlags::Read);
        let scoping = ctx.scoping_mut();
        let reference = scoping.create_reference(reference);
        scoping.add_resolved_reference(self.symbol, reference);
        Expression::new_identifier_with_reference_id(SPAN, Ident::from(self.name), reference, ctx)
    }
}

/// The bindings the traverse references. The coverage function always exists.
/// The truthy-value helper exists when `report_logic` is set, because every
/// logical operand then calls it. The optional-chain helper is declared at its
/// first use, so a program with no tracked `?.` link gets no helper.
pub struct TransformBindings<'a> {
    coverage_function: Binding<'a>,
    truthy: Option<Binding<'a>>,
    optional_chain_name: Option<&'a str>,
    optional_chain: Option<Binding<'a>>,
}

impl<'a> TransformBindings<'a> {
    pub(super) fn declare(
        allocator: &'a Allocator,
        scoping: &mut Scoping,
        names: &CoverageBindings,
        options: &TransformOptions,
    ) -> Self {
        let base = names.coverage_function();
        let coverage_function = Binding::declare(allocator, scoping, base, SymbolFlags::Function);
        let truthy = options.report_logic.then(|| {
            Binding::declare(allocator, scoping, &format!("{base}_bt"), SymbolFlags::Function)
        });
        let optional_chain_name =
            options.track_optional_chain.then(|| allocator.alloc_str(&format!("{base}_oc")));
        Self { coverage_function, truthy, optional_chain_name, optional_chain: None }
    }

    pub(super) const fn coverage_function(&self) -> Binding<'a> {
        self.coverage_function
    }

    /// The truthy-value helper. `None` unless `report_logic` is set.
    pub(super) const fn truthy_helper(&self) -> Option<Binding<'a>> {
        self.truthy
    }

    /// The optional-chain helper, declared on the first call. `None` unless
    /// `track_optional_chain` is set.
    pub(super) fn optional_chain_helper(
        &mut self,
        ctx: &mut TraverseCtx<'a, CoverageState>,
    ) -> Option<Binding<'a>> {
        if self.optional_chain.is_none() {
            let name = self.optional_chain_name?;
            let scoping = ctx.scoping_mut();
            let root = scoping.root_scope_id();
            let symbol = scoping.create_symbol(
                SPAN,
                Ident::from(name),
                SymbolFlags::Function,
                root,
                NodeId::DUMMY,
            );
            scoping.add_binding(root, Ident::from(name), symbol);
            self.optional_chain = Some(Binding { name, symbol });
        }
        self.optional_chain
    }

    /// Whether `callee` reads the optional-chain helper. The symbol decides,
    /// because [`CoverageBindings::unchecked`] permits a program that uses the
    /// name of the helper.
    pub(super) fn is_optional_chain_helper(
        &self,
        callee: &Expression<'_>,
        scoping: &Scoping,
    ) -> bool {
        let (Some(helper), Expression::Identifier(identifier)) = (self.optional_chain, callee)
        else {
            return false;
        };
        identifier.reference_id.get().is_some_and(|reference| {
            scoping.get_reference(reference).symbol_id() == Some(helper.symbol)
        })
    }

    pub(super) fn into_setup(self) -> SetupBindings<'a> {
        SetupBindings {
            coverage_function: self.coverage_function,
            truthy: self.truthy,
            optional_chain: self.optional_chain,
        }
    }
}

/// The generated root bindings a traverse declared symbols for, which
/// [`insert_coverage_setup`](super::insert_coverage_setup) gives declarations.
#[derive(Debug, Clone, Copy)]
pub struct SetupBindings<'a> {
    pub(super) coverage_function: Binding<'a>,
    pub(super) truthy: Option<Binding<'a>>,
    pub(super) optional_chain: Option<Binding<'a>>,
}

#[cfg(test)]
mod tests {
    use super::djb31_hex;

    #[test]
    fn djb31_equals_the_hash_of_one_byte_at_a_time() {
        // U+10FFFF has the bytes `F4 8F BF BF`, and DEL is the largest ASCII
        // byte, so the text has large values in each lane of a word.
        let text =
            "\u{7f}\u{10ffff}\0a\u{10ffff}\u{7ff}\u{ffff}\u{7f}\u{10ffff}\u{10ffff}zz".repeat(3);
        for end in (0..=text.len()).filter(|&end| text.is_char_boundary(end)) {
            let expected = text[..end]
                .bytes()
                .fold(0_u64, |hash, byte| hash.wrapping_mul(31).wrapping_add(u64::from(byte)));
            assert_eq!(djb31_hex(&text[..end]), format!("{expected:x}"), "length {end}");
        }
    }
}
