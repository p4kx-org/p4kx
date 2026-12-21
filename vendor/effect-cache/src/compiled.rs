// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Diogo Trindade

use crate::hair_lobes::hair_cut;
use std::collections::BTreeMap;
use surface_graph::binding::{Blend, LitRule, MeshSource};
use surface_graph::graph::{Graph, NodeId};
use surface_graph::light::LightRule;
use surface_graph::tidy::hair::HairCut;
use surface_graph::tidy::lit::{self, LitCut};
use surface_graph::{Module, cut, translate, translate_lit};
pub type MeshBinding = BTreeMap<String, MeshSource>;
pub struct Translated {
    pub graph: Graph,
    pub roots: Vec<NodeId>,
    /// The cut of a lit forward pass.
    pub lit: Option<LitCut>,
    /// The two-lobe hair cut of a lit forward pass (the hair prototype).
    pub hair: Option<HairCut>,
}
const EMISSION_TARGET: &str = "SV_TARGET4";

/// The stack that the translator gets: it recurses one time for each nested
/// construct of the shader.
const TRANSLATOR_STACK: usize = 256 << 20;

/// Run `work` on a thread with [`TRANSLATOR_STACK`].
pub fn on_translator_stack<T: Send>(
    work: impl FnOnce() -> Result<T, String> + Send,
) -> Result<T, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(TRANSLATOR_STACK)
            .spawn_scoped(scope, work)
            .map_err(|e| format!("translator thread: {e}"))?
            .join()
            .map_err(|_| "the translator stopped with an error".to_owned())?
    })
}

/// The four scalars that the shader writes to the render target `target`.
/// An HLSL semantic has no case: the `Eye` pass `EyePS` writes `SV_Target0`.
fn target(t: &surface_graph::Translation, target: usize) -> Result<&[NodeId], String> {
    let name = format!("SV_TARGET{target}");
    t.outputs
        .iter()
        .find(|(output, _)| {
            output
                .rsplit('.')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(&name))
        })
        .map(|(_, scalars)| scalars.as_slice())
        .filter(|scalars| scalars.len() == 4)
        .ok_or_else(|| format!("the shader does not write four values to {name}"))
}

/// Opacity roots for a lit pass. SRC1_ALPHA uses the second alpha even
/// when the first alpha is a valid float containing depth metadata.
fn forward_opacity(t: &surface_graph::Translation, blend: Blend) -> Result<Vec<NodeId>, String> {
    match blend {
        Blend::DualSource => Ok(target(t, 1)?[..3].to_vec()),
        Blend::Source1Alpha => Ok(vec![target(t, 1)?[3]]),
        _ => Ok(vec![target(t, 0)?[3]]),
    }
}

/// Forward output roots before material binding, followed by the discard.
fn forward_roots(t: &mut surface_graph::Translation, blend: Blend) -> Result<Vec<NodeId>, String> {
    let targets = if matches!(blend, Blend::DualSource | Blend::Source1Alpha) {
        2
    } else {
        1
    };
    let mut roots = Vec::new();
    // A shader that always discards writes no target: the game draws nothing.
    if t.graph.const_bits(t.discard) == Some(1) {
        let zero = t.graph.float(0.0);
        roots.extend(std::iter::repeat_n(zero, 4 * targets));
    } else if blend == Blend::Source1Alpha {
        let zero = t.graph.float(0.0);
        roots.extend(&target(t, 0)?[..3]);
        // These channels never enter this blend equation. Keep their root
        // slots, but do not bind depth metadata or undefined second RGB.
        roots.extend([zero; 4]);
        roots.push(target(t, 1)?[3]);
    } else {
        for n in 0..targets {
            roots.extend(target(t, n)?);
        }
    }
    roots.push(t.discard);
    Ok(roots)
}

/// Translate a compiled pixel shader. `blend`: the blend of a forward pass,
/// `None` for a G-buffer shader. `lit`: the rule of a forward pass with
/// lighting, and the pixel inputs of the shader (its role rules name mesh
/// attributes). Its colour is cut at the lighting before the values of a
/// material are known: the shadow code of the sun reads view data that
/// `specialize` does not take.
pub fn translate_spirv(
    spirv: &[u8],
    blend: Option<Blend>,
    lit: Option<(&LitRule, &MeshBinding)>,
) -> Result<Translated, String> {
    on_translator_stack(|| {
        // The lit cut is made only for a forward pass. A lit material with no
        // blend is refused: the G-buffer path would drop its light.
        if lit.is_some() && blend.is_none() {
            return Err("a lit material without a forward blend has no lit cut".into());
        }
        let module = Module::parse(spirv).map_err(|e| e.to_string())?;
        if let (Some((rule, mesh)), Some(blend)) = (lit, blend) {
            let light = LightRule {
                sources: rule.light.clone(),
            };
            let mut t = translate_lit(&module, &light).map_err(|e| e.to_string())?;
            let first = target(&t, 0)?.to_vec();
            let colour = [first[0], first[1], first[2]];
            let opacity = forward_opacity(&t, blend)?;
            let mask = cut::lit_mask(&t.graph, &light);
            if opacity
                .iter()
                .chain([&t.discard])
                .any(|&n| mask[n as usize])
            {
                return Err("the opacity or the discard of a lit forward pass reads light".into());
            }
            let witness = std::mem::take(&mut t.witness);
            let (mut roots, lit, hair) = match &rule.roles.hair {
                Some(roles) => {
                    let cut = hair_cut(&mut t.graph, &light, &witness, mesh, roles, colour)?;
                    (cut.roots(), None, Some(cut))
                }
                None => {
                    let cut = lit::cut(&mut t.graph, &light, &witness, mesh, &rule.roles, colour)
                        .map_err(|e| {
                        format!("the lit colour does not fit the rules of the table: {e}")
                    })?;
                    (cut.roots(), Some(cut), None)
                }
            };
            roots.extend(opacity);
            roots.push(t.discard);
            return Ok(Translated {
                graph: t.graph,
                roots,
                lit,
                hair,
            });
        }
        let mut t = translate(&module).map_err(|e| e.to_string())?;
        let mut roots = Vec::new();
        if let Some(blend) = blend {
            let roots = forward_roots(&mut t, blend)?;
            return Ok(Translated {
                graph: t.graph,
                roots,
                lit: None,
                hair: None,
            });
        }
        for n in 0..3 {
            roots.extend(target(&t, n)?);
        }
        // The emission target, if the shader has one. It has no encode.
        let emission = t
            .outputs
            .iter()
            .find(|(output, _)| output.rsplit('.').next() == Some(EMISSION_TARGET));
        match emission.map(|(_, scalars)| scalars.as_slice()) {
            Some(&[r, g, b, _]) => roots.extend([r, g, b]),
            Some(_) => {
                return Err(format!(
                    "the shader does not write four values to {EMISSION_TARGET}"
                ));
            }
            None => {
                let zero = t.graph.float(0.0);
                roots.extend([zero; 3]);
            }
        }
        roots.push(t.discard);
        Ok(Translated {
            graph: t.graph,
            roots,
            lit: None,
            hair: None,
        })
    })
}
