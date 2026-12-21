// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;

use super::pipelines::{COLOUR_FORMAT, DEPTH_FORMAT};
use super::resources::VERTEX_STRIDE;
use crate::assembly::{Lighting, SurfacePass};

const SHADER: &str = include_str!("assembly.wgsl");
pub(super) const INSTANCE_BYTES: u64 = size_of::<crate::Instance>() as u64;
pub(super) const LIGHT_BYTES: u64 = size_of::<Lighting>() as u64;
const LIGHT_ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    8 => Float32x4, 9 => Float32x4, 10 => Float32x4,
    11 => Float32x4, 12 => Float32x4, 13 => Float32x4,
];

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Float32x2,
];

const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    3 => Float32x4,
    4 => Float32x4,
    5 => Float32x4,
    6 => Float32x4,
];

/// The vertex buffers of the instanced pipelines: the shared mesh, then the instances.
pub(super) const fn buffer_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 3] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: VERTEX_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: INSTANCE_BYTES,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: LIGHT_BYTES,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &LIGHT_ATTRIBUTES,
        }),
    ]
}

const TINT_ATTRIBUTE: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![7 => Unorm8x4];

/// Assembly pipelines with depth-writing passes before translucent surfaces.
#[derive(Debug)]
pub(super) struct AssemblyPipelines {
    pub(super) opaque: wgpu::RenderPipeline,
    pub(super) tinted: wgpu::RenderPipeline,
    pub(super) metal: wgpu::RenderPipeline,
    coated: wgpu::RenderPipeline,
    pub(super) cutout: wgpu::RenderPipeline,
    pub(super) translucent: wgpu::RenderPipeline,
    blended_texture: wgpu::RenderPipeline,
    pane: wgpu::RenderPipeline,
    tinted_pane: wgpu::RenderPipeline,
    glass_film: wgpu::RenderPipeline,
}

impl AssemblyPipelines {
    pub(super) const fn solid(&self) -> [(&wgpu::RenderPipeline, Option<SurfacePass>); 6] {
        [
            (&self.opaque, Some(SurfacePass::Opaque)),
            (&self.metal, Some(SurfacePass::Metal)),
            (&self.coated, Some(SurfacePass::Coated)),
            (&self.tinted, Some(SurfacePass::Tinted)),
            (&self.cutout, Some(SurfacePass::Cutout)),
            (&self.translucent, Some(SurfacePass::Translucent)),
        ]
    }

    /// Keeps all translucent materials in one back-to-front sequence.
    pub(super) fn for_group<'a>(
        &'a self,
        (pipeline, selected): (&'a wgpu::RenderPipeline, Option<SurfacePass>),
        group: SurfacePass,
    ) -> Option<&'a wgpu::RenderPipeline> {
        match selected {
            Some(SurfacePass::Translucent) => match group {
                SurfacePass::RefractivePane => Some(&self.pane),
                SurfacePass::TintedPane => Some(&self.tinted_pane),
                SurfacePass::GlassFilm => Some(&self.glass_film),
                SurfacePass::BlendedTexture => Some(&self.blended_texture),
                SurfacePass::Translucent => Some(pipeline),
                _ => None,
            },
            Some(required) if required != group => None,
            _ => Some(pipeline),
        }
    }

    pub(super) fn new(
        device: &wgpu::Device,
        (frame, material): (&wgpu::BindGroupLayout, &wgpu::BindGroupLayout),
        samples: u32,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("p4kx-viewer-assembly"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER)),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("p4kx-viewer-assembly"),
            bind_group_layouts: &[Some(frame), Some(material)],
            immediate_size: 0,
        });
        Self {
            opaque: pipeline(device, &layout, &module, samples, SurfacePass::Opaque),
            tinted: pipeline(device, &layout, &module, samples, SurfacePass::Tinted),
            metal: pipeline(device, &layout, &module, samples, SurfacePass::Metal),
            coated: pipeline(device, &layout, &module, samples, SurfacePass::Coated),
            cutout: pipeline(device, &layout, &module, samples, SurfacePass::Cutout),
            translucent: pipeline(device, &layout, &module, samples, SurfacePass::Translucent),
            blended_texture: pipeline(
                device,
                &layout,
                &module,
                samples,
                SurfacePass::BlendedTexture,
            ),
            pane: pipeline(
                device,
                &layout,
                &module,
                samples,
                SurfacePass::RefractivePane,
            ),
            tinted_pane: pipeline(device, &layout, &module, samples, SurfacePass::TintedPane),
            glass_film: pipeline(device, &layout, &module, samples, SurfacePass::GlassFilm),
        }
    }
}

const fn vertex_entry(pass: SurfacePass) -> &'static str {
    match pass {
        SurfacePass::GlassFilm => "vs_glass_film",
        SurfacePass::Tinted => "vs_tinted",
        _ => "vs_main",
    }
}

const fn fragment_entry(pass: SurfacePass) -> &'static str {
    match pass {
        SurfacePass::Metal => "fs_metal",
        SurfacePass::Coated => "fs_coated",
        SurfacePass::Cutout => "fs_cutout",
        SurfacePass::RefractivePane => "fs_pane",
        SurfacePass::TintedPane => "fs_tinted_pane",
        SurfacePass::BlendedTexture => "fs_blended_texture",
        SurfacePass::Opaque
        | SurfacePass::Tinted
        | SurfacePass::Translucent
        | SurfacePass::GlassFilm => "fs_main",
    }
}

fn blend(pass: SurfacePass) -> Option<wgpu::BlendState> {
    if pass != SurfacePass::TintedPane {
        return pass
            .is_translucent()
            .then_some(wgpu::BlendState::ALPHA_BLENDING);
    }
    Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::Constant,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendState::ALPHA_BLENDING.alpha,
    })
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    samples: u32,
    pass: SurfacePass,
) -> wgpu::RenderPipeline {
    let translucent = pass.is_translucent();
    let tinted = pass.uses_vertex_tints();
    let [mesh, instances, lights] = buffer_layouts();
    let buffers = [
        mesh,
        instances,
        lights,
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<[u8; 4]>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &TINT_ATTRIBUTE,
        }),
    ];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("p4kx-viewer-assembly"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vertex_entry(pass)),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: if tinted { &buffers } else { &buffers[..3] },
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(!translucent),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment_entry(pass)),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOUR_FORMAT,
                blend: blend(pass),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
