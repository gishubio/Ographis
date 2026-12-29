//! A junction: a point that wires are gathered at, with nothing done to what passes.

use super::*;
use crate::model::Result;

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "Junction",
    title: "Junction",
    hidden: false,
    group: Group::Transformer,
    category: "Workflow",
    desc: "Gathers wires: all that comes in on Input goes out on Output as it is, with nothing changed. Lead many wires to a junction and one on from it, or one stream to a junction and from it to many tools, so that a model with many wires has fewer and is easier to follow. Drawn small on the canvas, without its name.",
    inputs: &["Input"],
    outputs: &["Output"],
    ports: None,
    params: &[],
    run: run_junction,
    summary: |_| String::new(),
}];

fn run_junction(_p: &P, inp: &Inputs, _ctx: &mut NodeCtx) -> Result<Outputs> {
    Ok(vec![("Output".into(), input(inp, "Input").clone())])
}

/// Whether a node of this type is a junction, drawn small and without its name.
pub fn is_junction(kind: &str) -> bool {
    kind == "Junction"
}

/// Where a stream comes from, as node and port, followed back through junctions with one
/// wire in: so that a layer of a map, a part of a report or another stream kept apart is still
/// the same stream, with its settings and its name, when its wire is led through junctions.
/// A junction with several wires in gathers them into a stream of its own. `wires_into` gives
/// the wires into a node, as node and port they come from; `is_junction` whether a node is one.
pub fn origin(node: &str, port: &str, wires_into: &dyn Fn(&str) -> Vec<(String, String)>, is_junction: &dyn Fn(&str) -> bool) -> (String, String) {
    let mut at = (node.to_string(), port.to_string());
    // A ring of junctions cannot run, but is not followed for ever either.
    for _ in 0..64 {
        if !is_junction(&at.0) {
            break;
        }
        match wires_into(&at.0).as_slice() {
            [one] => at = one.clone(),
            _ => break,
        }
    }
    at
}
