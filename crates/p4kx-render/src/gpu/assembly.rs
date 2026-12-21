// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use super::assembly_pipelines::{INSTANCE_BYTES, LIGHT_BYTES};
use super::device::guarded;
use super::limits::{Rejected, check_buffer};
use super::resources::{MaterialTexture, VERTEX_STRIDE, filled};
use super::{AssemblyDraw, BASE_TEXTURE, Drawn, Frame, GpuReport, Renderer, Shading};
use crate::assembly::{AssemblyScene, SurfacePass};

/// The shared meshes, the instance buffer and the textures of an Assembly, destroyed when
/// dropped.
#[derive(Debug)]
pub(super) struct AssemblyBuffers {
    vertices: wgpu::Buffer,
    tints: Option<wgpu::Buffer>,
    indices: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: usize,
    textures: Vec<Option<MaterialTexture>>,
    report: Arc<GpuReport>,
}

fn bytes(count: usize, each: u64) -> u64 {
    u64::try_from(count)
        .ok()
        .and_then(|count| count.checked_mul(each))
        .unwrap_or(u64::MAX)
}

impl AssemblyBuffers {
    fn bind(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        let split = bytes(self.capacity, INSTANCE_BYTES);
        pass.set_vertex_buffer(1, self.instances.slice(..split));
        pass.set_vertex_buffer(2, self.instances.slice(split..));
        if let Some(tints) = &self.tints {
            pass.set_vertex_buffer(3, tints.slice(..));
        }
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
    }

    fn upload(
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        (layout, sampler): (&wgpu::BindGroupLayout, &wgpu::Sampler),
        scene: &AssemblyScene,
        report: &Arc<GpuReport>,
    ) -> Result<Self, Rejected> {
        let limit = device.limits().max_buffer_size;
        let capacity = scene.item_count().max(1);
        check_buffer(bytes(scene.vertices().len(), VERTEX_STRIDE), limit)?;
        check_buffer(bytes(scene.indices().len(), 4), limit)?;
        check_buffer(bytes(capacity, INSTANCE_BYTES + LIGHT_BYTES), limit)?;
        let vertices = filled(
            (device, queue),
            ("p4kx-viewer-assembly-vertices", wgpu::BufferUsages::VERTEX),
            bytemuck::cast_slice(scene.vertices()),
        );
        let tints = scene.vertex_tints().map(|tints| {
            filled(
                (device, queue),
                ("p4kx-viewer-assembly-tints", wgpu::BufferUsages::VERTEX),
                bytemuck::cast_slice(tints),
            )
        });
        let indices = filled(
            (device, queue),
            ("p4kx-viewer-assembly-indices", wgpu::BufferUsages::INDEX),
            bytemuck::cast_slice(scene.indices()),
        );
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("p4kx-viewer-assembly-instances"),
            size: bytes(capacity, INSTANCE_BYTES + LIGHT_BYTES),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        report.buffer_created(3 + usize::from(tints.is_some()));
        report.assembly_created();
        let textures: Vec<Option<MaterialTexture>> = scene
            .textures()
            .iter()
            .map(|texture| {
                let (pixels, mips) = texture.take_pixels();
                MaterialTexture::upload(
                    device,
                    queue,
                    layout,
                    sampler,
                    (texture.width, texture.height, &pixels),
                    &mips,
                )
                .ok()
            })
            .collect();
        report.texture_created(textures.iter().flatten().count());
        Ok(Self {
            vertices,
            tints,
            indices,
            instances,
            capacity,
            textures,
            report: Arc::clone(report),
        })
    }
}

impl Drop for AssemblyBuffers {
    fn drop(&mut self) {
        self.vertices.destroy();
        self.indices.destroy();
        self.instances.destroy();
        if let Some(tints) = &self.tints {
            tints.destroy();
        }
        self.report
            .buffer_destroyed(3 + usize::from(self.tints.is_some()));
        self.report.assembly_destroyed();
        self.report
            .texture_destroyed(self.textures.iter().flatten().count());
    }
}

fn pane_transmission(colour: [f32; 4]) -> wgpu::Color {
    let [red, green, blue, reflected] = colour.map(f64::from);
    let transmitted = 1.0 - reflected;
    wgpu::Color {
        r: red * transmitted,
        g: green * transmitted,
        b: blue * transmitted,
        a: 1.0,
    }
}

impl Renderer {
    pub(super) fn prepare_assembly(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame,
        view: &AssemblyDraw,
    ) -> Vec<wgpu::CommandBuffer> {
        let serial = view.scene.serial();
        if self.report.is_lost() || self.report.has_failed(serial) {
            return Vec::new();
        }
        self.mesh.clear();
        self.posed = 0;
        let ((), upload_failed) = guarded(device, || {
            self.upload_assembly((device, queue), &view.scene);
        });
        if upload_failed {
            self.assembly.clear();
            self.drawn = None;
            self.report.reject(serial);
            return Vec::new();
        }
        let wanted = Drawn {
            pose: 0,
            list: view.list.serial(),
            bones: None,
            serial,
            uniforms: frame.uniforms,
            size: frame.size,
            colours: frame.colours,
            shading: frame.shading,
        };
        if self.target.is_some() && self.drawn == Some(wanted) {
            return Vec::new();
        }
        let (commands, failed) = guarded(device, || self.record(device, queue, frame));
        if failed {
            self.report.fail(serial);
            self.assembly.clear();
            self.target = None;
            self.drawn = None;
            return Vec::new();
        }
        self.drawn = Some(wanted);
        self.report.drew();
        commands.into_iter().collect()
    }

    fn upload_assembly(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        scene: &AssemblyScene,
    ) {
        let serial = scene.serial();
        if self.assembly.key() == Some(serial) || self.report.is_rejected(serial) {
            return;
        }
        self.assembly.clear();
        self.drawn = None;
        let layouts = (&self.pipelines.material_layout, &self.material_sampler);
        match AssemblyBuffers::upload((device, queue), layouts, scene, &self.report) {
            Ok(buffers) => {
                self.assembly.store(serial, buffers);
                self.report.uploaded(serial);
            }
            Err(_rejected) => self.report.reject(serial),
        }
    }

    pub(super) fn write_instances(&self, queue: &wgpu::Queue, view: &AssemblyDraw) {
        let Some(buffers) = self.assembly.get(view.scene.serial()) else {
            return;
        };
        let instances = view.list.instances();
        let shown = instances.get(..buffers.capacity).unwrap_or(instances);
        queue.write_buffer(&buffers.instances, 0, bytemuck::cast_slice(shown));
        if let Some(lighting) = &view.list.lighting
            && let Some(lights) = lighting.get(..shown.len())
        {
            queue.write_buffer(
                &buffers.instances,
                bytes(buffers.capacity, INSTANCE_BYTES),
                bytemuck::cast_slice(lights),
            );
        }
    }

    fn hologram_pipeline(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        shading: Shading,
    ) -> Option<&wgpu::RenderPipeline> {
        let (Shading::Hologram(look), Some(pipelines)) =
            (shading, self.pipelines.hologram.as_ref())
        else {
            return None;
        };
        let cap = f64::from(look.cap());
        pass.set_blend_constant(wgpu::Color {
            r: cap,
            g: cap,
            b: cap,
            a: cap,
        });
        Some(&pipelines.colour)
    }

    pub(super) fn draw_assembly(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &AssemblyDraw,
        shading: Shading,
    ) {
        let (Some(buffers), Some(white)) = (
            self.assembly.get(view.scene.serial()),
            self.textures.get(BASE_TEXTURE),
        ) else {
            return;
        };
        pass.set_bind_group(0, &self.frame_group, &[]);
        buffers.bind(pass);
        let (mut instances, mut calls) = (0_u64, 0_u64);
        let solid = self.pipelines.assembly.solid();
        let hologram = self
            .hologram_pipeline(pass, shading)
            .map(|pipeline| [(pipeline, None)]);
        let steps = hologram
            .as_ref()
            .map_or(solid.as_slice(), <[_; 1]>::as_slice);
        for &step in steps {
            let mut active = None;
            for run in view.list.draws() {
                let Some(group) = view.scene.groups().get(run.group as usize) else {
                    continue;
                };
                let Some(pipeline) = self.pipelines.assembly.for_group(step, group.pass) else {
                    continue;
                };
                if step.1.is_some() && group.pass.uses_vertex_tints() && buffers.tints.is_none() {
                    continue;
                }
                if step.1.is_some() && group.pass == SurfacePass::TintedPane {
                    let Some(instance) = view.list.instances().get(run.first as usize) else {
                        continue;
                    };
                    pass.set_blend_constant(pane_transmission(instance[3]));
                }
                if active != Some(pipeline) {
                    pass.set_pipeline(pipeline);
                    active = Some(pipeline);
                }
                let texture = group
                    .texture
                    .and_then(|at| buffers.textures.get(at as usize))
                    .and_then(Option::as_ref);
                if group.pass.requires_texture() && texture.is_none() {
                    continue;
                }
                pass.set_bind_group(1, &texture.unwrap_or(white).group, &[]);
                let first = group.first_index;
                pass.draw_indexed(
                    first..first.saturating_add(group.index_count),
                    0,
                    run.first..run.first.saturating_add(run.count),
                );
                instances += u64::from(run.count);
                calls += 1;
            }
        }
        self.report.drew_instances(instances, calls);
    }
}
