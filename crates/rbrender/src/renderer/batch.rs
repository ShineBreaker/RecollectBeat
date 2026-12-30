use super::*;

impl Renderer {
    /// Fold each contiguous animation run into role/subdraw buckets. Instances within a run
    /// share the sampled authored frame, so one non-instanced draw covers them without moving
    /// that run past ordinary draws or other samples.
    pub(super) fn prepare_animation_batches(
        &mut self,
        enabled: FeatureState,
        ready: &std::ops::Range<u32>,
        hud_under: &std::ops::Range<u32>,
    ) -> BatchStats {
        self.render_ops.clear();
        self.batch_vertices.clear();
        self.staged_instances.clear();
        for bucket in self.batch_buckets.values_mut() {
            bucket.vertices.clear();
        }
        let mut stats = BatchStats::default();
        let instances_len = self.instance_buffer.len();
        if instances_len == 0 {
            return stats;
        }
        if !enabled.is_enabled() || self.animations.is_empty() {
            push_quad_splits(
                &mut self.render_ops,
                QuadSource::Instances,
                0,
                instances_len as u32,
                ready,
                hud_under,
                self.instance_buffer.instances(),
            );
            return stats;
        }
        let animations = &self.animations;
        let instances = self.instance_buffer.instances();
        self.role_ranks.clear();
        let mut ordinary_start = 0usize;
        let mut i = 0usize;
        while i < instances.len() {
            let role = instances[i].animation_id;
            if role == 0 {
                i += 1;
                continue;
            }
            let Some(layer) = animations.get(&role) else {
                i += 1;
                continue;
            };
            let sampled = layer.sample_key(instances[i].animation_tick);
            if ordinary_start < i {
                self.render_ops.push(RenderOp::Quads {
                    order: ordinary_start as u32,
                    source: QuadSource::Instances,
                    ready: false,
                    start: ordinary_start as u32,
                    end: i as u32,
                });
            }
            let rank = match self.role_ranks.iter().find(|(id, _)| *id == role) {
                Some(&(_, rank)) => rank,
                None => {
                    let rank = self.role_ranks.len() as u32;
                    self.role_ranks.push((role, rank));
                    rank
                }
            };
            let end = animation_run_end(instances, i, sampled, |tick| layer.sample_key(tick));
            stats.runs += 1;
            stats.instances += end - i;
            stats.single_runs += usize::from(end - i == 1);
            let batch = layer.atlas.as_ref().and_then(|atlas| {
                let range = atlas.frame_ranges.get(&sampled)?;
                Some((atlas, atlas.draws.get(range.clone())?))
            });
            if let Some((atlas, draws)) = batch {
                for (group, draw) in draws.iter().enumerate() {
                    let Some(source) = atlas
                        .source_vertices
                        .get(draw.vertices.start as usize..draw.vertices.end as usize)
                    else {
                        continue;
                    };
                    let key = (role, i as u32, group as u16, draw.blend);
                    let bucket = self
                        .batch_buckets
                        .entry(key)
                        .or_insert_with(|| BatchBucket {
                            vertices: Vec::new(),
                        });
                    for instance in &instances[i..end] {
                        push_transformed_vertices(&mut bucket.vertices, source, instance);
                    }
                }
            } else {
                self.render_ops.push(RenderOp::Fallback {
                    order: i as u32,
                    rank,
                    role,
                    sampled,
                    start: i as u32,
                    end: end as u32,
                });
            }
            i = end;
            ordinary_start = i;
        }
        if ordinary_start < instances.len() {
            self.render_ops.push(RenderOp::Quads {
                order: ordinary_start as u32,
                source: QuadSource::Instances,
                ready: false,
                start: ordinary_start as u32,
                end: instances.len() as u32,
            });
        }
        for (&(role, order, group, blend), bucket) in &self.batch_buckets {
            if bucket.vertices.is_empty() {
                continue;
            }
            self.render_ops.push(RenderOp::Batch {
                order,
                rank: self
                    .role_ranks
                    .iter()
                    .find(|(id, _)| *id == role)
                    .map_or(0, |&(_, rank)| rank),
                role,
                group,
                blend,
                vertices: 0..0,
            });
        }
        self.render_ops.sort_by_key(RenderOp::key);
        self.coalesce_quad_ops(ready, hud_under);
        self.upload_staged_instances();
        let mut offset = 0u32;
        for op in &mut self.render_ops {
            if let RenderOp::Batch {
                role,
                order,
                group,
                blend,
                vertices,
                ..
            } = op
            {
                let bucket = &self.batch_buckets[&(*role, *order, *group, *blend)];
                let len = bucket.vertices.len() as u32;
                stats.draws += 1;
                stats.vertices += len as usize;
                self.batch_vertices.extend_from_slice(&bucket.vertices);
                *vertices = offset..offset + len;
                offset += len;
            }
        }
        self.upload_batch_vertices();
        stats
    }

    /// Fold every ordinary range that is adjacent in the final draw order into one staged
    /// range. Animation batches sort at the first instance of their run, so later
    /// animation instances leave gaps in the instance buffer even when no draw op separates the
    /// ordinary ranges. Copying those ranges back-to-back preserves their exact draw order.
    fn coalesce_quad_ops(
        &mut self,
        ready: &std::ops::Range<u32>,
        hud_under: &std::ops::Range<u32>,
    ) {
        let mut remaining = std::mem::take(&mut self.render_ops);
        let mut out = std::mem::take(&mut self.coalesced_ops);
        out.clear();
        coalesce_quads(
            &mut remaining,
            self.instance_buffer.instances(),
            ready,
            hud_under,
            &mut self.staged_instances,
            &mut out,
        );
        self.render_ops = out;
        self.coalesced_ops = remaining;
    }

    pub(super) fn upload_staged_instances(&mut self) {
        if self.staged_instances.len() > self.staged_instance_capacity {
            self.staged_instance_capacity = self.staged_instances.len().next_power_of_two();
            self.staged_instance_buffers = std::array::from_fn(|_| {
                create_instance_staging_buffer(&self.device, self.staged_instance_capacity)
            });
            self.staged_instance_slot = 0;
        }
        self.staged_instance_slot = (self.staged_instance_slot + 1) % BATCH_BUFFER_SLOTS;
        if !self.staged_instances.is_empty() {
            pack_instances(&self.staged_instances, &mut self.staged_gpu_instances);
            self.queue.write_buffer(
                &self.staged_instance_buffers[self.staged_instance_slot],
                0,
                bytemuck::cast_slice(&self.staged_gpu_instances),
            );
        }
    }

    pub(super) fn upload_batch_vertices(&mut self) {
        if self.batch_vertices.len() > self.batch_vertex_capacity {
            self.batch_vertex_capacity = self.batch_vertices.len().next_power_of_two();
            self.batch_vertex_buffers = std::array::from_fn(|_| {
                create_batch_vertex_buffer(&self.device, self.batch_vertex_capacity)
            });
            self.batch_vertex_slot = 0;
        }
        self.batch_vertex_slot = (self.batch_vertex_slot + 1) % BATCH_BUFFER_SLOTS;
        if !self.batch_vertices.is_empty() {
            self.queue.write_buffer(
                &self.batch_vertex_buffers[self.batch_vertex_slot],
                0,
                bytemuck::cast_slice(&self.batch_vertices),
            );
        }
    }
}

/// Extend a contiguous animation run while its role and sampled authored frame match.
fn animation_run_end(
    instances: &[Instance],
    start: usize,
    sampled: (usize, usize),
    sample_key: impl Fn(i32) -> (usize, usize),
) -> usize {
    let id = instances[start].animation_id;
    let mut end = start + 1;
    while end < instances.len()
        && instances[end].animation_id == id
        && sample_key(instances[end].animation_tick) == sampled
    {
        end += 1;
    }
    end
}

fn push_transformed_vertices(
    out: &mut Vec<crate::animation::Vertex>,
    source: &[crate::animation::Vertex],
    instance: &Instance,
) {
    let alpha = instance.color[3];
    let (sin, cos) = (instance.rotation_sin, instance.rotation_cos);
    for vertex in source {
        let x = vertex.position[0] * instance.half[0];
        let y = vertex.position[1] * instance.half[1];
        let rotated_x = cos * x + sin * y;
        let rotated_y = -sin * x + cos * y;
        let mut mult = vertex.mult;
        let mut add = vertex.add;
        mult[3] *= alpha;
        add[3] *= alpha;
        out.push(crate::animation::Vertex {
            position: [
                instance.center[0] + rotated_x,
                instance.center[1] + rotated_y,
            ],
            uv: vertex.uv,
            mult,
            add,
            w: vertex.w,
            batch_center: instance.center,
            batch_projection: instance.proj_mode,
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum QuadBinding {
    Atlas,
    Ready,
    Hud(u32),
}

/// Split one ordinary range at the READY lettering and behind-notes HUD boundaries. HUD
/// instances are grouped into contiguous runs of one texture id so the renderer can bind that
/// texture without disturbing the surrounding atlas draw order.
fn quad_spans(
    start: u32,
    end: u32,
    ready: &std::ops::Range<u32>,
    hud: &std::ops::Range<u32>,
    instances: &[Instance],
) -> Vec<(u32, u32, QuadBinding)> {
    let mut spans = Vec::new();
    if start >= end {
        return spans;
    }
    let mut cuts = vec![start, end];
    for range in [ready, hud] {
        if range.start > start && range.start < end {
            cuts.push(range.start);
        }
        if range.end > start && range.end < end {
            cuts.push(range.end);
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    for pair in cuts.windows(2) {
        let (span_start, span_end) = (pair[0], pair[1]);
        if span_start >= span_end {
            continue;
        }
        if !hud.is_empty() && span_start >= hud.start && span_end <= hud.end {
            let mut run_start = span_start;
            let mut run_id = hud_texture_id(instances, run_start);
            for index in span_start + 1..span_end {
                let id = hud_texture_id(instances, index);
                if id != run_id {
                    spans.push((run_start, index, QuadBinding::Hud(run_id)));
                    run_start = index;
                    run_id = id;
                }
            }
            spans.push((run_start, span_end, QuadBinding::Hud(run_id)));
        } else if !ready.is_empty() && span_start >= ready.start && span_end <= ready.end {
            spans.push((span_start, span_end, QuadBinding::Ready));
        } else {
            spans.push((span_start, span_end, QuadBinding::Atlas));
        }
    }
    spans
}

fn hud_texture_id(instances: &[Instance], index: u32) -> u32 {
    instances
        .get(index as usize)
        .map_or(0, |instance| instance.animation_tick as u32)
}

fn push_quad_splits(
    out: &mut Vec<RenderOp>,
    source: QuadSource,
    start: u32,
    end: u32,
    ready: &std::ops::Range<u32>,
    hud: &std::ops::Range<u32>,
    instances: &[Instance],
) {
    for (span_start, span_end, binding) in quad_spans(start, end, ready, hud, instances) {
        match binding {
            QuadBinding::Hud(id) => {
                out.push(RenderOp::Hud {
                    order: span_start,
                    source,
                    id,
                    start: span_start,
                    end: span_end,
                });
            }
            QuadBinding::Atlas | QuadBinding::Ready => {
                out.push(RenderOp::Quads {
                    order: span_start,
                    source,
                    ready: binding == QuadBinding::Ready,
                    start: span_start,
                    end: span_end,
                });
            }
        }
    }
}

fn coalesce_quads(
    ops: &mut Vec<RenderOp>,
    instances: &[Instance],
    ready: &std::ops::Range<u32>,
    hud: &std::ops::Range<u32>,
    staged: &mut Vec<Instance>,
    out: &mut Vec<RenderOp>,
) {
    let mut iter = ops.drain(..).peekable();
    let mut in_staged_run = false;
    while let Some(op) = iter.next() {
        match op {
            RenderOp::Quads { start, end, .. } => {
                let followed_by_quad = matches!(iter.peek(), Some(RenderOp::Quads { .. }));
                if followed_by_quad || in_staged_run {
                    stage_quad_splits(out, staged, instances, start, end, ready, hud);
                    in_staged_run = true;
                } else {
                    push_quad_splits(
                        out,
                        QuadSource::Instances,
                        start,
                        end,
                        ready,
                        hud,
                        instances,
                    );
                }
            }
            other => {
                out.push(other);
                in_staged_run = false;
            }
        }
    }
}

fn stage_quad_splits(
    out: &mut Vec<RenderOp>,
    staged: &mut Vec<Instance>,
    instances: &[Instance],
    start: u32,
    end: u32,
    ready: &std::ops::Range<u32>,
    hud: &std::ops::Range<u32>,
) {
    for (span_start, span_end, binding) in quad_spans(start, end, ready, hud, instances) {
        let staged_start = staged.len() as u32;
        staged.extend_from_slice(&instances[span_start as usize..span_end as usize]);
        let staged_end = staged.len() as u32;
        match binding {
            QuadBinding::Hud(id) => out.push(RenderOp::Hud {
                order: span_start,
                source: QuadSource::Staged,
                id,
                start: staged_start,
                end: staged_end,
            }),
            QuadBinding::Atlas | QuadBinding::Ready => {
                let ready_letters = binding == QuadBinding::Ready;
                if let Some(RenderOp::Quads {
                    source: QuadSource::Staged,
                    ready,
                    end,
                    ..
                }) = out.last_mut()
                {
                    if *ready == ready_letters && *end == staged_start {
                        *end = staged_end;
                        continue;
                    }
                }
                out.push(RenderOp::Quads {
                    order: span_start,
                    source: QuadSource::Staged,
                    ready: ready_letters,
                    start: staged_start,
                    end: staged_end,
                });
            }
        }
    }
}

#[cfg(test)]
mod animation_batch_tests {
    use super::{
        animation_run_end, coalesce_quads, push_quad_splits, push_transformed_vertices, quad_spans,
        stage_quad_splits, BatchKey, Instance, QuadBinding, QuadSource, RenderOp,
    };
    use crate::animation::{Blend, Role, Vertex};
    use bytemuck::Zeroable;

    #[test]
    fn hud_ranges_split_into_texture_bound_spans() {
        let mut instances = vec![instance(0, 0); 6];
        instances[2].animation_tick = 7;
        instances[3].animation_tick = 7;
        instances[4].animation_tick = 8;
        let spans = quad_spans(0, 6, &(0..0), &(2..5), &instances);
        assert_eq!(
            spans,
            [
                (0, 2, QuadBinding::Atlas),
                (2, 4, QuadBinding::Hud(7)),
                (4, 5, QuadBinding::Hud(8)),
                (5, 6, QuadBinding::Atlas),
            ]
        );
        let ready = quad_spans(0, 3, &(1..2), &(0..0), &instances);
        assert_eq!(
            ready,
            [
                (0, 1, QuadBinding::Atlas),
                (1, 2, QuadBinding::Ready),
                (2, 3, QuadBinding::Atlas),
            ]
        );
        let mut ops = Vec::new();
        push_quad_splits(
            &mut ops,
            QuadSource::Instances,
            0,
            6,
            &(0..0),
            &(2..5),
            &instances,
        );
        assert!(matches!(
            ops[1],
            RenderOp::Hud {
                id: 7,
                start: 2,
                end: 4,
                ..
            }
        ));
        assert!(matches!(
            ops[2],
            RenderOp::Hud {
                id: 8,
                start: 4,
                end: 5,
                ..
            }
        ));
    }

    fn instance(animation_id: u32, animation_tick: i32) -> Instance {
        Instance {
            animation_id,
            animation_tick,
            ..Instance::zeroed()
        }
    }

    fn sampled_key(tick: i32) -> (usize, usize) {
        if tick < 2 {
            (0, 2)
        } else {
            (2, 6)
        }
    }

    #[test]
    fn batch_scan_groups_contiguous_equal_sampled_frames() {
        let role = Role::HoldLoop as u32;
        let instances = [instance(role, 0), instance(role, 1), instance(role, 2)];
        assert_eq!(animation_run_end(&instances, 0, (0, 2), sampled_key), 2);
    }

    #[test]
    fn batch_scan_stops_at_role_changes_and_ordinary_quads() {
        let first = instance(Role::HoldLoop as u32, 0);
        let cases = [
            (
                [
                    first,
                    instance(Role::HoldLoop as u32, 1),
                    instance(Role::SwitchHeadOn as u32, 0),
                ],
                2,
            ),
            (
                [first, instance(Role::HoldLoop as u32, 1), instance(0, 0)],
                2,
            ),
        ];
        for (instances, expected) in cases {
            assert_eq!(
                animation_run_end(&instances, 0, (0, 2), sampled_key),
                expected
            );
        }
    }

    #[test]
    fn separate_sampled_runs_keep_distinct_batches_in_draw_order() {
        let role = Role::HoldLoop as u32;
        let instances = [instance(role, 0), instance(0, 0), instance(role, 2)];
        let first_end = animation_run_end(&instances, 0, (0, 2), sampled_key);
        let second_end = animation_run_end(&instances, 2, (2, 6), sampled_key);
        let first_key: BatchKey = (role, 0, 0, Blend::Add);
        let second_key: BatchKey = (role, 2, 0, Blend::Add);
        assert_ne!(first_key, second_key);
        assert_eq!(first_end, 1);
        assert_eq!(second_end, 3);

        let mut ops = [
            RenderOp::Batch {
                order: 2,
                rank: 0,
                role,
                group: 0,
                blend: Blend::Add,
                vertices: 0..0,
            },
            RenderOp::Quads {
                order: 1,
                source: QuadSource::Instances,
                ready: false,
                start: 1,
                end: 2,
            },
            RenderOp::Batch {
                order: 0,
                rank: 0,
                role,
                group: 0,
                blend: Blend::Add,
                vertices: 0..0,
            },
        ];
        ops.sort_by_key(RenderOp::key);
        assert!(matches!(ops[0], RenderOp::Batch { order: 0, .. }));
        assert!(matches!(ops[1], RenderOp::Quads { order: 1, .. }));
        assert!(matches!(ops[2], RenderOp::Batch { order: 2, .. }));
    }

    #[test]
    fn batch_transform_matches_the_instanced_shader() {
        let instance = Instance {
            center: [100.0, 200.0],
            half: [2.0, 3.0],
            color: [0.0, 0.0, 0.0, 0.5],
            rotation_sin: 0.6,
            rotation_cos: 0.8,
            ..Instance::zeroed()
        };
        let source = [Vertex {
            position: [1.0, -1.0],
            uv: [0.25, 0.75],
            mult: [0.1, 0.2, 0.3, 0.4],
            add: [0.5, 0.6, 0.7, 0.8],
            w: 1.5,
            batch_center: [0.0; 2],
            batch_projection: 0,
        }];
        let instance = Instance {
            proj_mode: super::PROJ_UPRIGHT_TEXT | super::PROJ_LANE_COVER_CLIP,
            ..instance
        };
        let mut out = Vec::new();
        push_transformed_vertices(&mut out, &source, &instance);
        assert_eq!(out.len(), 1);
        // rotation * (vertex * extent), with the shader's column-major matrix.
        let x = 2.0;
        let y = -3.0;
        assert!((out[0].position[0] - (100.0 + 0.8 * x + 0.6 * y)).abs() < 1e-4);
        assert!((out[0].position[1] - (200.0 - 0.6 * x + 0.8 * y)).abs() < 1e-4);
        assert_eq!(out[0].uv, [0.25, 0.75]);
        assert_eq!(out[0].mult, [0.1, 0.2, 0.3, 0.2]);
        assert_eq!(out[0].add, [0.5, 0.6, 0.7, 0.4]);
        assert_eq!(out[0].w, 1.5);
        assert_eq!(out[0].batch_center, instance.center);
        assert_eq!(out[0].batch_projection, instance.proj_mode);
    }

    #[test]
    fn render_ops_keep_ordinary_ranges_before_animation_at_the_same_index() {
        let quads = RenderOp::Quads {
            order: 4,
            source: QuadSource::Instances,
            ready: false,
            start: 0,
            end: 4,
        };
        let batch = RenderOp::Batch {
            order: 4,
            rank: 0,
            role: Role::HoldLoop as u32,
            group: 0,
            blend: Blend::Add,
            vertices: 0..0,
        };
        let later_group = RenderOp::Batch {
            order: 4,
            rank: 0,
            role: Role::HoldLoop as u32,
            group: 1,
            blend: Blend::Normal,
            vertices: 0..0,
        };
        assert!(quads.key() < batch.key());
        assert!(batch.key() < later_group.key());
    }

    fn centered_instance(x: f32) -> Instance {
        Instance {
            center: [x, 0.0],
            ..Instance::zeroed()
        }
    }

    #[test]
    fn staged_ordinary_ranges_merge_in_draw_order_and_split_at_ready() {
        let instances: Vec<_> = (0..6).map(|x| centered_instance(x as f32)).collect();
        let ready = 1..5;
        let mut staged = Vec::new();
        let mut ops = Vec::new();
        stage_quad_splits(&mut ops, &mut staged, &instances, 0, 2, &ready, &(0..0));
        stage_quad_splits(&mut ops, &mut staged, &instances, 4, 6, &ready, &(0..0));
        assert_eq!(
            staged
                .iter()
                .map(|instance| instance.center[0])
                .collect::<Vec<_>>(),
            [0.0, 1.0, 4.0, 5.0]
        );
        assert_eq!(ops.len(), 3);
        assert!(matches!(
            ops[0],
            RenderOp::Quads {
                source: QuadSource::Staged,
                ready: false,
                start: 0,
                end: 1,
                ..
            }
        ));
        assert!(matches!(
            ops[1],
            RenderOp::Quads {
                source: QuadSource::Staged,
                ready: true,
                start: 1,
                end: 3,
                ..
            }
        ));
        assert!(matches!(
            ops[2],
            RenderOp::Quads {
                source: QuadSource::Staged,
                ready: false,
                start: 3,
                end: 4,
                ..
            }
        ));
    }

    #[test]
    fn an_animation_batch_keeps_staged_ordinary_ranges_separate() {
        let instances: Vec<_> = (0..6).map(|x| centered_instance(x as f32)).collect();
        let mut staged = Vec::new();
        let mut ops = Vec::new();
        stage_quad_splits(&mut ops, &mut staged, &instances, 0, 2, &(0..0), &(0..0));
        ops.push(RenderOp::Batch {
            order: 2,
            rank: 0,
            role: Role::HoldLoop as u32,
            group: 0,
            blend: Blend::Add,
            vertices: 0..0,
        });
        stage_quad_splits(&mut ops, &mut staged, &instances, 4, 6, &(0..0), &(0..0));
        assert_eq!(ops.len(), 3);
        assert!(matches!(
            ops[0],
            RenderOp::Quads {
                start: 0,
                end: 2,
                ..
            }
        ));
        assert!(matches!(ops[1], RenderOp::Batch { .. }));
        assert!(matches!(
            ops[2],
            RenderOp::Quads {
                start: 2,
                end: 4,
                ..
            }
        ));
    }

    #[test]
    fn adjacent_ordinary_ops_share_one_staged_draw_but_batches_are_barriers() {
        let instances: Vec<_> = (0..10).map(|x| centered_instance(x as f32)).collect();
        let mut ops = vec![
            RenderOp::Quads {
                order: 0,
                source: QuadSource::Instances,
                ready: false,
                start: 0,
                end: 2,
            },
            RenderOp::Quads {
                order: 2,
                source: QuadSource::Instances,
                ready: false,
                start: 3,
                end: 4,
            },
            RenderOp::Quads {
                order: 4,
                source: QuadSource::Instances,
                ready: false,
                start: 5,
                end: 6,
            },
            RenderOp::Batch {
                order: 6,
                rank: 0,
                role: Role::HoldLoop as u32,
                group: 0,
                blend: Blend::Add,
                vertices: 0..0,
            },
            RenderOp::Quads {
                order: 7,
                source: QuadSource::Instances,
                ready: false,
                start: 7,
                end: 8,
            },
            RenderOp::Quads {
                order: 9,
                source: QuadSource::Instances,
                ready: false,
                start: 9,
                end: 10,
            },
        ];
        let mut staged = Vec::new();
        let mut out = Vec::new();
        coalesce_quads(
            &mut ops,
            &instances,
            &(0..0),
            &(0..0),
            &mut staged,
            &mut out,
        );
        assert_eq!(out.len(), 3);
        assert!(matches!(
            out[0],
            RenderOp::Quads {
                source: QuadSource::Staged,
                start: 0,
                end: 4,
                ..
            }
        ));
        assert!(matches!(out[1], RenderOp::Batch { .. }));
        assert!(matches!(
            out[2],
            RenderOp::Quads {
                source: QuadSource::Staged,
                start: 4,
                end: 6,
                ..
            }
        ));
        assert_eq!(
            staged
                .iter()
                .map(|instance| instance.center[0])
                .collect::<Vec<_>>(),
            [0.0, 1.0, 3.0, 5.0, 7.0, 9.0]
        );
    }
}
