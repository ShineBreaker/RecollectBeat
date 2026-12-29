use super::*;

impl Animation {
    pub(super) fn compile(scene: &Scene, role: Option<Role>) -> Result<Self, String> {
        if scene.fps != 60.0 || !scene.unhandled.is_empty() {
            return Err(format!("unsupported animation metadata in {}", scene.name));
        }
        let [left, right, top, bottom] = scene.rect.map(|value| value as f32);
        let size = [right - left, bottom - top];
        if size.iter().any(|extent| *extent <= 0.0) {
            return Err("empty scene canvas".into());
        }
        let mut result = Self {
            textures: Vec::new(),
            required_textures: 0,
            frame_textures: BTreeMap::new(),
            origin: [left, top],
            vertices: Vec::new(),
            draws: Vec::new(),
            frames: AnimationFrames::default(),
            size,
        };
        let switched = matches!(
            role,
            Some(SwitchHeadOn | SwitchHeadOff | SwitchBodyOn | SwitchBodyOff | SwitchTail)
        );
        result.frames.off_label = switched && scene.labels.contains_key("off");
        result.frames.on_label = switched && scene.labels.contains_key("on");
        let labels: &[Option<&str>] = if result.frames.off_label || result.frames.on_label {
            &[Some("off"), Some("on")]
        } else if switched {
            &[Some("on")]
        } else {
            &[None]
        };
        let mut leaves = Vec::new();
        // These layers play while their gameplay actor is active (–129,
        //, //). A short root may hold
        // a longer running child.
        let complete_cycle = switched
            || role.is_some_and(|r| Role::RESULT_RANKS.contains(&r))
            || role.is_some_and(|r| Role::STAGE_FRAMES.contains(&r))
            || matches!(
                role,
                Some(
                    CardSelect
                        | SelectDifficultyLight
                        | ResultDifficultyLight
                        | NewRecord
                        | ResultClearTitle
                        | ResultFailedTitle
                        | Collection
                        | CollectionTop
                        | CollectionBig
                        | CollectionSmall
                        | HoldLoop
                        | LongTailRed
                        | SwitchLongTail
                        | FrameDown
                        | LongTailBlue
                        | TopRingGlow
                        | Background
                        | BackgroundClear
                        | Background2
                        | Background2Clear
                        | Background3
                        | Background3Clear
                        | SlideBigRed
                        | SlideBigBlue
                        | SlideSmallRed
                        | SlideSmallBlue
                        | ReflecFlight
                        | ReflecTop
                )
            );
        for &label in labels {
            let mut instance = SceneInstance::new(scene).map_err(|error| error.to_string())?;
            if let Some(label) = label.filter(|label| scene.labels.contains_key(*label)) {
                // / dispatch deep-goto-play-label (0xf09).
                instance
                    .root
                    .goto_label(label, rbafp::eval::Seek::Deep)
                    .map_err(|error| error.to_string())?;
            }
            let mut track = FrameTrack::default();
            let mut cycle = TimelineCycle::new(scene.frames.len());
            loop {
                instance.step().map_err(|error| error.to_string())?;
                if complete_cycle {
                    let index = track.ranges.len();
                    if let Some(start) = cycle.observe(index, &instance.root)? {
                        track.repeat_from = start;
                        break;
                    }
                }
                leaves.clear();
                flatten(
                    &instance.root,
                    &instance.registry,
                    Matrix::IDENTITY,
                    &mut leaves,
                    &|id| {
                        scene
                            .shapes
                            .get(&id.to_string())
                            .and_then(|shape| shape.bounds)
                    },
                );
                let range = result.append_frame(scene, &leaves, role)?;
                track.ranges.push(range);
                if !complete_cycle && track.ranges.len() == scene.frames.len() {
                    break;
                }
            }
            if label == Some("off") {
                result.frames.idle = Some(track);
            } else {
                result.frames.active = track;
            }
        }
        result.required_textures = result.textures.len();
        for (&slot, indices) in &mut result.frame_textures {
            for &name in slot.textures() {
                let index = result
                    .textures
                    .iter()
                    .position(|t| t == name)
                    .unwrap_or_else(|| {
                        result.textures.push(name.into());
                        result.textures.len() - 1
                    });
                indices.push(index);
            }
        }
        // Clip masks are evaluated in scene coordinates before this normalization. The GPU
        // uses the same centre/extent/rotation instance as the corresponding gameplay sprite.
        for vertex in &mut result.vertices {
            vertex.position = [
                (vertex.position[0] - left) * 2.0 / size[0] - 1.0,
                (vertex.position[1] - top) * 2.0 / size[1] - 1.0,
            ];
        }
        Ok(result)
    }
    fn append_frame(
        &mut self,
        scene: &Scene,
        leaves: &[rbafp::eval::DisplayLeaf],
        role: Option<Role>,
    ) -> Result<Range<usize>, String> {
        let first = self.draws.len();
        let stage_frame = role.is_some_and(|r| Role::STAGE_FRAMES.contains(&r));
        for leaf in leaves {
            let shape = &scene.shapes[&leaf.shape_id.to_string()];
            for param in &shape.render_params {
                if param.flags & 1 == 0 {
                    continue;
                }
                let name = leaf.movie_name.as_deref().unwrap_or("");
                // The cabinet hides these locating quads and draws profile content
                // separately. An authored bitmap in a skin is already usable as-is.
                if stage_frame && param.texture.is_none() && stage_frame::profile_locator(name) {
                    continue;
                }
                let frame_slot = if stage_frame {
                    param
                        .texture
                        .as_deref()
                        .and_then(|t| FrameSlot::from_art(name, t))
                } else {
                    None
                };
                if let Some(slot) = frame_slot {
                    self.frame_textures.entry(slot).or_default();
                }
                // //: impact, ring glow and both stage damage movies
                // set AFP 8 on the root. All child fills inherit it.
                let blend = match role {
                    Some(
                        Hit
                        | HitAlternate
                        | SlideHit
                        | SlideHitAlternate
                        | Keep
                        | Damage
                        | TopRingGlow
                        | DamageLowerRed
                        | DamageLowerBlue
                        | DamageUpperRed
                        | DamageUpperBlue
                        | SelectDifficultyLight
                        | ResultDifficultyLight,
                    ) => Blend::Add,
                    _ => Blend::from_afp(leaf.blend)
                        .ok_or_else(|| format!("unsupported AFP blend mode {}", leaf.blend))?,
                };
                if param.mode != 4
                    || !matches!(param.flags, 3 | 9 | 67)
                    || param.indices.len() != usize::from(param.tri_count)
                    || !param.indices.len().is_multiple_of(3)
                {
                    return Err(format!(
                        "unsupported material or triangle data on shape {}",
                        leaf.shape_id
                    ));
                }
                let start = self.vertices.len() as u32;
                // A named slot uses the driver's selected image. Its authoring
                // placeholder (e.g. frame_round_03) need not exist in the skin.
                let texture =
                    if let Some(name) = param.texture.as_ref().filter(|_| frame_slot.is_none()) {
                        if name.is_empty()
                            || name.contains(['/', '\\'])
                            || matches!(name.as_str(), "." | "..")
                        {
                            return Err(format!("invalid texture name {name:?}"));
                        }
                        Some(
                            match self.textures.iter().position(|existing| existing == name) {
                                Some(index) => index,
                                None => {
                                    self.textures.push(name.clone());
                                    self.textures.len() - 1
                                }
                            },
                        )
                    } else {
                        None
                    };
                let color = param.blend_color.as_deref().unwrap_or(&[1.0; 4]);
                let base: &[f32; 4] = color.try_into().map_err(|_| "invalid RGBA color")?;
                for indices in param.indices.as_chunks::<3>().0 {
                    let mut vertices = Vec::with_capacity(3);
                    for index in indices {
                        let index = usize::from(*index);
                        let &[x, y] = shape
                            .vertex_points
                            .get(index)
                            .ok_or("invalid vertex index")?;
                        let w = leaf.world.weight(x, y);
                        if !(w.is_finite() && w > 0.0) {
                            return Err("geometry crosses the AFP camera plane".into());
                        }
                        let (x, y) = leaf.world.apply(x, y);
                        let uv = if param.texture.is_some() {
                            *param
                                .local_uv
                                .get(index)
                                .ok_or("missing local texture coordinates")?
                        } else {
                            [0.0; 2]
                        };
                        vertices.push(Vertex {
                            position: [x, y],
                            w,
                            uv,
                            mult: std::array::from_fn(|channel| {
                                leaf.mult_color[channel] * base[channel]
                            }),
                            add: leaf.add_color,
                            batch_center: [0.0; 2],
                            batch_projection: 0,
                        });
                    }
                    for mask in &leaf.masks {
                        clip_polygon(&mut vertices, mask);
                    }
                    for pair in vertices.get(1..).unwrap_or_default().windows(2) {
                        if self.vertices.len() >= 2_000_000 {
                            return Err("animation geometry exceeds buffer limit".into());
                        }
                        self.vertices.extend([vertices[0], pair[0], pair[1]]);
                    }
                }
                if start != self.vertices.len() as u32 {
                    self.draws.push(Draw {
                        vertices: start..self.vertices.len() as u32,
                        texture,
                        frame_slot,
                        blend,
                    });
                }
            }
        }

        Ok(first..self.draws.len())
    }
}

fn clip_polygon(vertices: &mut Vec<Vertex>, points: &[(f32, f32); 4]) {
    let cross = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| ax * by - ay * bx;
    let area: f32 = (0..4)
        .map(|index| cross(points[index], points[(index + 1) % 4]))
        .sum();
    if area == 0.0 {
        vertices.clear();
        return;
    }
    for edge in 0..4 {
        let (x, y) = points[edge];
        let (next_x, next_y) = points[(edge + 1) % 4];
        let distance = |vertex: Vertex| {
            cross(
                (next_x - x, next_y - y),
                (vertex.position[0] - x, vertex.position[1] - y),
            ) * area.signum()
        };
        clip_edge(vertices, distance);
    }
}

fn clip_edge(vertices: &mut Vec<Vertex>, distance: impl Fn(Vertex) -> f32) {
    if vertices.iter().all(|v| distance(*v) >= 0.0) {
        return;
    }
    let input = std::mem::take(vertices);
    let Some(mut previous) = input.last().copied() else {
        return;
    };
    for current in input {
        let before = distance(previous);
        let after = distance(current);
        if (before >= 0.0) != (after >= 0.0) {
            let weight = before / (before - after);
            let lerp = |left: [f32; 2], right: [f32; 2]| {
                std::array::from_fn(|i| left[i] + weight * (right[i] - left[i]))
            };
            vertices.push(Vertex {
                position: lerp(previous.position, current.position),
                w: 1.0 / ((1.0 - weight) / previous.w + weight / current.w),
                uv: std::array::from_fn(|i| {
                    ((1.0 - weight) * previous.uv[i] / previous.w
                        + weight * current.uv[i] / current.w)
                        / ((1.0 - weight) / previous.w + weight / current.w)
                }),
                ..current
            });
        }
        if after >= 0.0 {
            vertices.push(current);
        }
        previous = current;
    }
}
