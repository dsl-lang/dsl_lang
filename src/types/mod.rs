// Hindley-Milner type inference engine with tensor shape types.
//
// Architecture:
//   1. Type representation — monotypes, polytypes, type variables
//   2. Substitution — mapping from type variables to types
//   3. Unification — Robinson's algorithm extended for tensor shapes
//   4. Inference — Algorithm W, constraint-based
//
// References:
//   - Damas & Milner, "Principal type-schemes for functional programs" (1982)
//   - Pierce, "Types and Programming Languages", Ch. 22
//   - Hindley, "The principal type-scheme of an object in combinatory logic" (1969)

pub mod infer;

use std::collections::HashMap;
use std::fmt;

// ─── Type Variable IDs ──────────────────────────────────────────────────

pub type TypeVarId = u32;
pub type ShapeVarId = u32;

// ─── Monotypes ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    // Primitives
    Int,
    Float,
    Bool,
    Str,
    Unit,

    // Type variable (unification placeholder)
    Var(TypeVarId),

    // Compound types
    Array(Box<Ty>),
    Fn(Vec<Ty>, Box<Ty>),  // (params) -> return

    // ML/DS: tensor with element type and shape dimensions
    // tensor[float, 3, 4] => Tensor(Float, [Concrete(3), Concrete(4)])
    Tensor(Box<Ty>, Vec<ShapeDim>),

    // Named user-defined types (structs, enums)
    Named(String),
}

// ─── Tensor Shape Dimensions ────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeDim {
    Concrete(usize),      // Known dimension: 3, 28, 784
    Var(ShapeVarId),      // Unknown dimension variable (for inference)
}

// ─── Polytypes (type schemes) ───────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct TypeScheme {
    pub quantified: Vec<TypeVarId>,    // universally quantified type vars
    pub shape_quantified: Vec<ShapeVarId>, // quantified shape vars
    pub ty: Ty,
}

impl TypeScheme {
    pub fn mono(ty: Ty) -> Self {
        TypeScheme {
            quantified: Vec::new(),
            shape_quantified: Vec::new(),
            ty,
        }
    }
}

// ─── Substitution ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct Subst {
    pub types: HashMap<TypeVarId, Ty>,
    pub shapes: HashMap<ShapeVarId, ShapeDim>,
}

impl Subst {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&self, ty: &Ty) -> Ty {
        match ty {
            Ty::Var(id) => {
                if let Some(resolved) = self.types.get(id) {
                    // Chase substitution chain
                    self.apply(resolved)
                } else {
                    ty.clone()
                }
            }
            Ty::Array(elem) => Ty::Array(Box::new(self.apply(elem))),
            Ty::Fn(params, ret) => Ty::Fn(
                params.iter().map(|p| self.apply(p)).collect(),
                Box::new(self.apply(ret)),
            ),
            Ty::Tensor(elem, dims) => Ty::Tensor(
                Box::new(self.apply(elem)),
                dims.iter().map(|d| self.apply_shape(d)).collect(),
            ),
            _ => ty.clone(),
        }
    }

    pub fn apply_shape(&self, dim: &ShapeDim) -> ShapeDim {
        match dim {
            ShapeDim::Var(id) => {
                if let Some(resolved) = self.shapes.get(id) {
                    self.apply_shape(resolved)
                } else {
                    dim.clone()
                }
            }
            ShapeDim::Concrete(_) => dim.clone(),
        }
    }

    #[allow(dead_code)]
    pub fn apply_scheme(&self, scheme: &TypeScheme) -> TypeScheme {
        // Don't substitute quantified variables
        let mut restricted = self.clone();
        for &v in &scheme.quantified {
            restricted.types.remove(&v);
        }
        for &v in &scheme.shape_quantified {
            restricted.shapes.remove(&v);
        }
        TypeScheme {
            quantified: scheme.quantified.clone(),
            shape_quantified: scheme.shape_quantified.clone(),
            ty: restricted.apply(&scheme.ty),
        }
    }

    /// Compose: apply `other` first, then `self`.
    /// Result substitution: s(t) = self(other(t))
    #[allow(dead_code)]
    pub fn compose(&self, other: &Subst) -> Subst {
        let mut result = Subst::new();

        // Apply self to all of other's mappings
        for (id, ty) in &other.types {
            result.types.insert(*id, self.apply(ty));
        }
        // Add self's own mappings (don't overwrite)
        for (id, ty) in &self.types {
            result.types.entry(*id).or_insert_with(|| ty.clone());
        }

        for (id, dim) in &other.shapes {
            result.shapes.insert(*id, self.apply_shape(dim));
        }
        for (id, dim) in &self.shapes {
            result.shapes.entry(*id).or_insert_with(|| dim.clone());
        }

        result
    }
}

// ─── Fresh Variable Generator ───────────────────────────────────────────

pub struct TyVarGen {
    next_type: TypeVarId,
    next_shape: ShapeVarId,
}

impl TyVarGen {
    pub fn new() -> Self {
        TyVarGen { next_type: 0, next_shape: 0 }
    }

    pub fn fresh(&mut self) -> Ty {
        let id = self.next_type;
        self.next_type += 1;
        Ty::Var(id)
    }

    pub fn fresh_id(&mut self) -> TypeVarId {
        let id = self.next_type;
        self.next_type += 1;
        id
    }

    pub fn fresh_shape(&mut self) -> ShapeDim {
        let id = self.next_shape;
        self.next_shape += 1;
        ShapeDim::Var(id)
    }

    pub fn fresh_shape_id(&mut self) -> ShapeVarId {
        let id = self.next_shape;
        self.next_shape += 1;
        id
    }
}

// ─── Type Environment ───────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct TypeEnv {
    bindings: Vec<HashMap<String, TypeScheme>>,
}

impl TypeEnv {
    pub fn new() -> Self {
        TypeEnv {
            bindings: vec![HashMap::new()],
        }
    }

    pub fn push_scope(&mut self) {
        self.bindings.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        self.bindings.pop();
    }

    pub fn bind(&mut self, name: String, scheme: TypeScheme) {
        self.bindings.last_mut().unwrap().insert(name, scheme);
    }

    pub fn lookup(&self, name: &str) -> Option<&TypeScheme> {
        for scope in self.bindings.iter().rev() {
            if let Some(scheme) = scope.get(name) {
                return Some(scheme);
            }
        }
        None
    }

    /// Remove a binding from the topmost scope that contains it
    pub fn remove(&mut self, name: &str) {
        for scope in self.bindings.iter_mut().rev() {
            if scope.remove(name).is_some() {
                return;
            }
        }
    }

    /// Collect all free type variables in the environment
    pub fn free_vars(&self) -> Vec<TypeVarId> {
        let mut fvs = Vec::new();
        for scope in &self.bindings {
            for scheme in scope.values() {
                let ty_fvs = free_type_vars(&scheme.ty);
                for v in ty_fvs {
                    if !scheme.quantified.contains(&v) && !fvs.contains(&v) {
                        fvs.push(v);
                    }
                }
            }
        }
        fvs
    }

    /// Collect all free shape variables in the environment
    pub fn free_shape_vars(&self) -> Vec<ShapeVarId> {
        let mut fvs = Vec::new();
        for scope in &self.bindings {
            for scheme in scope.values() {
                let sv = free_shape_vars(&scheme.ty);
                for v in sv {
                    if !scheme.shape_quantified.contains(&v) && !fvs.contains(&v) {
                        fvs.push(v);
                    }
                }
            }
        }
        fvs
    }
}

// ─── Free variable collection ───────────────────────────────────────────

pub fn free_type_vars(ty: &Ty) -> Vec<TypeVarId> {
    match ty {
        Ty::Var(id) => vec![*id],
        Ty::Array(elem) => free_type_vars(elem),
        Ty::Fn(params, ret) => {
            let mut fvs: Vec<TypeVarId> = params.iter().flat_map(free_type_vars).collect();
            fvs.extend(free_type_vars(ret));
            fvs.sort_unstable();
            fvs.dedup();
            fvs
        }
        Ty::Tensor(elem, _) => free_type_vars(elem),
        _ => Vec::new(),
    }
}

pub fn free_shape_vars(ty: &Ty) -> Vec<ShapeVarId> {
    match ty {
        Ty::Tensor(elem, dims) => {
            let mut fvs = free_shape_vars(elem);
            for d in dims {
                if let ShapeDim::Var(id) = d {
                    if !fvs.contains(id) {
                        fvs.push(*id);
                    }
                }
            }
            fvs
        }
        Ty::Array(elem) => free_shape_vars(elem),
        Ty::Fn(params, ret) => {
            let mut fvs: Vec<ShapeVarId> = params.iter().flat_map(free_shape_vars).collect();
            fvs.extend(free_shape_vars(ret));
            fvs.sort_unstable();
            fvs.dedup();
            fvs
        }
        _ => Vec::new(),
    }
}

// ─── Unification ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct TypeError {
    pub message: String,
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Type error: {}", self.message)
    }
}

impl std::error::Error for TypeError {}

/// Occurs check: does type variable `id` appear free in `ty`?
fn occurs_in(id: TypeVarId, ty: &Ty) -> bool {
    match ty {
        Ty::Var(v) => *v == id,
        Ty::Array(elem) => occurs_in(id, elem),
        Ty::Fn(params, ret) => params.iter().any(|p| occurs_in(id, p)) || occurs_in(id, ret),
        Ty::Tensor(elem, _) => occurs_in(id, elem),
        _ => false,
    }
}

/// Robinson's unification algorithm, extended for tensor shapes
pub fn unify(a: &Ty, b: &Ty, subst: &mut Subst) -> Result<(), TypeError> {
    let a = subst.apply(a);
    let b = subst.apply(b);

    match (&a, &b) {
        // Identical types
        (Ty::Int, Ty::Int) | (Ty::Float, Ty::Float) | (Ty::Bool, Ty::Bool)
        | (Ty::Str, Ty::Str) | (Ty::Unit, Ty::Unit) => Ok(()),

        (Ty::Named(n1), Ty::Named(n2)) if n1 == n2 => Ok(()),

        // Variable on either side → bind
        (Ty::Var(id), t) | (t, Ty::Var(id)) => {
            if let Ty::Var(id2) = t {
                if *id == *id2 {
                    return Ok(());
                }
            }
            if occurs_in(*id, t) {
                return Err(TypeError {
                    message: format!("infinite type: t{} occurs in {}", id, display_ty(t)),
                });
            }
            subst.types.insert(*id, t.clone());
            Ok(())
        }

        // Array
        (Ty::Array(a_elem), Ty::Array(b_elem)) => {
            unify(a_elem, b_elem, subst)
        }

        // Functions
        (Ty::Fn(a_params, a_ret), Ty::Fn(b_params, b_ret)) => {
            if a_params.len() != b_params.len() {
                return Err(TypeError {
                    message: format!(
                        "function arity mismatch: expected {} parameters, got {}",
                        a_params.len(), b_params.len()
                    ),
                });
            }
            for (ap, bp) in a_params.iter().zip(b_params.iter()) {
                unify(ap, bp, subst)?;
            }
            unify(a_ret, b_ret, subst)
        }

        // Tensors — element type + shape dimensions
        (Ty::Tensor(a_elem, a_dims), Ty::Tensor(b_elem, b_dims)) => {
            unify(a_elem, b_elem, subst)?;
            if a_dims.len() != b_dims.len() {
                return Err(TypeError {
                    message: format!(
                        "tensor rank mismatch: {} dimensions vs {} dimensions",
                        a_dims.len(), b_dims.len()
                    ),
                });
            }
            for (ad, bd) in a_dims.iter().zip(b_dims.iter()) {
                unify_shape(ad, bd, subst)?;
            }
            Ok(())
        }

        _ => Err(TypeError {
            message: format!(
                "cannot unify {} with {}",
                display_ty(&a), display_ty(&b)
            ),
        }),
    }
}

/// Unify two shape dimensions
pub fn unify_shape(a: &ShapeDim, b: &ShapeDim, subst: &mut Subst) -> Result<(), TypeError> {
    let a = subst.apply_shape(a);
    let b = subst.apply_shape(b);

    match (&a, &b) {
        (ShapeDim::Concrete(x), ShapeDim::Concrete(y)) => {
            if x != y {
                Err(TypeError {
                    message: format!("shape dimension mismatch: {} vs {}", x, y),
                })
            } else {
                Ok(())
            }
        }
        (ShapeDim::Var(id), dim) | (dim, ShapeDim::Var(id)) => {
            if let ShapeDim::Var(id2) = dim {
                if *id == *id2 {
                    return Ok(());
                }
            }
            subst.shapes.insert(*id, dim.clone());
            Ok(())
        }
    }
}

// ─── Generalization ─────────────────────────────────────────────────────

/// Generalize a type into a type scheme by quantifying free variables
/// not present in the environment
pub fn generalize(env: &TypeEnv, ty: &Ty, subst: &Subst) -> TypeScheme {
    let ty = subst.apply(ty);
    let env_fvs = env.free_vars();
    let env_sfvs = env.free_shape_vars();

    let ty_fvs: Vec<TypeVarId> = free_type_vars(&ty)
        .into_iter()
        .filter(|v| !env_fvs.contains(v))
        .collect();

    let shape_fvs: Vec<ShapeVarId> = free_shape_vars(&ty)
        .into_iter()
        .filter(|v| !env_sfvs.contains(v))
        .collect();

    TypeScheme {
        quantified: ty_fvs,
        shape_quantified: shape_fvs,
        ty,
    }
}

/// Instantiate a type scheme by replacing quantified variables with fresh ones
pub fn instantiate(scheme: &TypeScheme, gen: &mut TyVarGen) -> Ty {
    let mut subst = Subst::new();
    for &v in &scheme.quantified {
        subst.types.insert(v, gen.fresh());
    }
    for &v in &scheme.shape_quantified {
        subst.shapes.insert(v, gen.fresh_shape());
    }
    subst.apply(&scheme.ty)
}

// ─── Display helpers ────────────────────────────────────────────────────

pub fn display_ty(ty: &Ty) -> String {
    match ty {
        Ty::Int => "int".to_string(),
        Ty::Float => "float".to_string(),
        Ty::Bool => "bool".to_string(),
        Ty::Str => "string".to_string(),
        Ty::Unit => "unit".to_string(),
        Ty::Var(id) => format!("t{}", id),
        Ty::Array(elem) => format!("[{}]", display_ty(elem)),
        Ty::Fn(params, ret) => {
            let p: Vec<String> = params.iter().map(|p| display_ty(p)).collect();
            format!("({}) -> {}", p.join(", "), display_ty(ret))
        }
        Ty::Tensor(elem, dims) => {
            let d: Vec<String> = dims.iter().map(|d| display_shape_dim(d)).collect();
            format!("tensor[{}, {}]", display_ty(elem), d.join(", "))
        }
        Ty::Named(name) => name.clone(),
    }
}

pub fn display_shape_dim(dim: &ShapeDim) -> String {
    match dim {
        ShapeDim::Concrete(n) => format!("{}", n),
        ShapeDim::Var(id) => format!("s{}", id),
    }
}

// ─── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unify_primitives() {
        let mut subst = Subst::new();
        assert!(unify(&Ty::Int, &Ty::Int, &mut subst).is_ok());
        assert!(unify(&Ty::Float, &Ty::Float, &mut subst).is_ok());
        assert!(unify(&Ty::Int, &Ty::Float, &mut subst).is_err());
    }

    #[test]
    fn test_unify_var() {
        let mut subst = Subst::new();
        unify(&Ty::Var(0), &Ty::Int, &mut subst).unwrap();
        assert_eq!(subst.apply(&Ty::Var(0)), Ty::Int);
    }

    #[test]
    fn test_unify_var_chain() {
        let mut subst = Subst::new();
        unify(&Ty::Var(0), &Ty::Var(1), &mut subst).unwrap();
        unify(&Ty::Var(1), &Ty::Float, &mut subst).unwrap();
        assert_eq!(subst.apply(&Ty::Var(0)), Ty::Float);
    }

    #[test]
    fn test_unify_array() {
        let mut subst = Subst::new();
        let a = Ty::Array(Box::new(Ty::Var(0)));
        let b = Ty::Array(Box::new(Ty::Int));
        unify(&a, &b, &mut subst).unwrap();
        assert_eq!(subst.apply(&Ty::Var(0)), Ty::Int);
    }

    #[test]
    fn test_unify_fn() {
        let mut subst = Subst::new();
        let a = Ty::Fn(vec![Ty::Var(0), Ty::Var(1)], Box::new(Ty::Var(2)));
        let b = Ty::Fn(vec![Ty::Int, Ty::Float], Box::new(Ty::Bool));
        unify(&a, &b, &mut subst).unwrap();
        assert_eq!(subst.apply(&Ty::Var(0)), Ty::Int);
        assert_eq!(subst.apply(&Ty::Var(1)), Ty::Float);
        assert_eq!(subst.apply(&Ty::Var(2)), Ty::Bool);
    }

    #[test]
    fn test_unify_fn_arity_mismatch() {
        let mut subst = Subst::new();
        let a = Ty::Fn(vec![Ty::Int], Box::new(Ty::Int));
        let b = Ty::Fn(vec![Ty::Int, Ty::Int], Box::new(Ty::Int));
        assert!(unify(&a, &b, &mut subst).is_err());
    }

    #[test]
    fn test_occurs_check() {
        let mut subst = Subst::new();
        // t0 = [t0] should fail (infinite type)
        let result = unify(&Ty::Var(0), &Ty::Array(Box::new(Ty::Var(0))), &mut subst);
        assert!(result.is_err());
        assert!(result.unwrap_err().message.contains("infinite type"));
    }

    #[test]
    fn test_unify_tensor_shapes() {
        let mut subst = Subst::new();
        let a = Ty::Tensor(
            Box::new(Ty::Float),
            vec![ShapeDim::Var(0), ShapeDim::Concrete(4)],
        );
        let b = Ty::Tensor(
            Box::new(Ty::Float),
            vec![ShapeDim::Concrete(3), ShapeDim::Concrete(4)],
        );
        unify(&a, &b, &mut subst).unwrap();
        assert_eq!(subst.apply_shape(&ShapeDim::Var(0)), ShapeDim::Concrete(3));
    }

    #[test]
    fn test_tensor_rank_mismatch() {
        let mut subst = Subst::new();
        let a = Ty::Tensor(Box::new(Ty::Float), vec![ShapeDim::Concrete(3)]);
        let b = Ty::Tensor(
            Box::new(Ty::Float),
            vec![ShapeDim::Concrete(3), ShapeDim::Concrete(4)],
        );
        assert!(unify(&a, &b, &mut subst).is_err());
    }

    #[test]
    fn test_tensor_shape_mismatch() {
        let mut subst = Subst::new();
        let a = Ty::Tensor(
            Box::new(Ty::Float),
            vec![ShapeDim::Concrete(3), ShapeDim::Concrete(4)],
        );
        let b = Ty::Tensor(
            Box::new(Ty::Float),
            vec![ShapeDim::Concrete(3), ShapeDim::Concrete(5)],
        );
        assert!(unify(&a, &b, &mut subst).is_err());
    }

    #[test]
    fn test_generalize_and_instantiate() {
        let env = TypeEnv::new();
        let mut gen = TyVarGen::new();

        // The identity function: t0 -> t0
        let id_ty = Ty::Fn(vec![Ty::Var(100)], Box::new(Ty::Var(100)));
        let scheme = generalize(&env, &id_ty, &Subst::new());
        assert_eq!(scheme.quantified.len(), 1);
        assert!(scheme.quantified.contains(&100));

        // Instantiate should give fresh vars
        let inst = instantiate(&scheme, &mut gen);
        match inst {
            Ty::Fn(params, ret) => {
                assert_eq!(params.len(), 1);
                // Should be a fresh variable, not 100
                if let Ty::Var(id) = &params[0] {
                    assert_ne!(*id, 100);
                    assert_eq!(params[0], *ret);
                } else {
                    panic!("expected Var");
                }
            }
            _ => panic!("expected Fn"),
        }
    }

    #[test]
    fn test_subst_compose() {
        let mut s1 = Subst::new();
        s1.types.insert(0, Ty::Var(1));
        let mut s2 = Subst::new();
        s2.types.insert(1, Ty::Int);

        let composed = s2.compose(&s1);
        // s1 maps t0 -> t1, s2 maps t1 -> Int
        // composed: t0 -> Int (since s2 is applied to s1's result), t1 -> Int
        assert_eq!(composed.apply(&Ty::Var(0)), Ty::Int);
        assert_eq!(composed.apply(&Ty::Var(1)), Ty::Int);
    }

    #[test]
    fn test_tensor_shape_var_inference() {
        let mut subst = Subst::new();
        // tensor[float, M, N] unified with tensor[float, 28, N]
        let a = Ty::Tensor(
            Box::new(Ty::Float),
            vec![ShapeDim::Var(0), ShapeDim::Var(1)],
        );
        let b = Ty::Tensor(
            Box::new(Ty::Float),
            vec![ShapeDim::Concrete(28), ShapeDim::Var(1)],
        );
        unify(&a, &b, &mut subst).unwrap();
        assert_eq!(subst.apply_shape(&ShapeDim::Var(0)), ShapeDim::Concrete(28));
    }

    #[test]
    fn test_display_types() {
        assert_eq!(display_ty(&Ty::Int), "int");
        assert_eq!(display_ty(&Ty::Array(Box::new(Ty::Float))), "[float]");
        assert_eq!(
            display_ty(&Ty::Fn(vec![Ty::Int, Ty::Int], Box::new(Ty::Bool))),
            "(int, int) -> bool"
        );
        assert_eq!(
            display_ty(&Ty::Tensor(
                Box::new(Ty::Float),
                vec![ShapeDim::Concrete(3), ShapeDim::Concrete(4)]
            )),
            "tensor[float, 3, 4]"
        );
    }
}
