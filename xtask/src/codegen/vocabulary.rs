//! The children a property container's declaration names, read from the generated models for the operations reference
//! (`opspec.rs`), so the list of names `set` takes cannot drift from the tables the check reads.

use super::automaton::NONE;
use super::{Input, Ir, ModelRow, build};
use std::path::Path;

/// For each path, the children that a container's declaration names in the WordprocessingML namespace, found by walking the generated
/// models from the root of a document part through `path` (local names in that namespace), as the core's `Ctx::from_path`
/// does. Each name comes with whether its declaration holds text. This is what `set` and `clear` accept (design
/// `document-and-ops.md` 2.5), so the operations reference lists it from here and cannot drift from the check.
pub fn container_children(
    codegen_dir: &Path,
    paths: &[&[&str]],
) -> Result<Vec<Vec<(String, bool)>>, String> {
    let input = Input::load(codegen_dir)?;
    let ir = build(&input)?;
    paths.iter().map(|path| children_at(&ir, path)).collect()
}

fn children_at(ir: &Ir, path: &[&str]) -> Result<Vec<(String, bool)>, String> {
    let w = ir
        .namespaces
        .iter()
        .position(|n| n.uri == "http://schemas.openxmlformats.org/wordprocessingml/2006/main")
        .ok_or("the schema has no WordprocessingML namespace")?;
    let mut decl = ir
        .parts
        .iter()
        .find(|p| p.variant == "Document")
        .map(|p| usize::from(p.root))
        .ok_or("the schema has no document part")?;
    let model_of = |decl: usize| -> Option<&ModelRow> {
        let row = ir.decls.get(decl)?;
        (row.model != NONE).then(|| ir.models.get(usize::from(row.model)))?
    };
    for local in path {
        let model = model_of(decl).ok_or_else(|| format!("no content model above w:{local}"))?;
        let col = model
            .alpha_name
            .iter()
            .position(|n| {
                ir.names
                    .get(usize::from(*n))
                    .is_some_and(|(ns, l)| *ns == w && l == local)
            })
            .ok_or_else(|| format!("w:{local} is not a child there"))?;
        decl = model
            .alpha_decl
            .get(col)
            .map(|d| usize::from(*d))
            .ok_or("a child has no declaration")?;
    }
    let model = model_of(decl).ok_or("the container has no content model")?;
    let mut out: Vec<(String, bool)> = model
        .alpha_name
        .iter()
        .zip(&model.alpha_decl)
        .filter_map(|(n, d)| {
            let (ns, local) = ir.names.get(usize::from(*n))?;
            let text = ir.decls.get(usize::from(*d)).is_some_and(|r| r.leaf_text);
            (*ns == w).then(|| (local.clone(), text))
        })
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}
