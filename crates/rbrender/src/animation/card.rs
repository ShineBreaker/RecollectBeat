use rbafp::{Scene, SceneInstance};

/// Per-step plate displacement in logical pixels and opacity of the stationary shadow.
/// The native card driver dispatches the root's touch label (0x1011eaf0, K168).
pub type CardTouch = Vec<[f32; 3]>;

/// K178, 0x10125bb0. The visible songs use these pitches even though the
/// nine placement templates are hidden by the folder driver.
pub const CARD_PITCH: [f32; 2] = [328., 154.];

pub(super) fn read_pitch(scene: &Scene) -> Result<Option<[f32; 2]>, String> {
    let mut movie = SceneInstance::new(scene).map_err(|e| e.to_string())?;
    movie.step().map_err(|e| e.to_string())?;
    let anchor = |name| {
        movie
            .root
            .placed
            .iter()
            .find(|p| p.movie_name.as_deref() == Some(name))
            .map(|p| p.matrix)
    };
    let (Some(first), Some(column), Some(row)) =
        (anchor("card_00"), anchor("card_03"), anchor("card_01"))
    else {
        return Ok(None);
    };
    let pitch = [column.tx - first.tx, row.ty - first.ty];
    Ok(pitch
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
        .then_some(pitch))
}

pub fn builtin_card_touch() -> CardTouch {
    let shadow = [
        255, 223, 191, 159, 128, 96, 64, 32, 0, 42, 85, 128, 169, 212, 255,
    ];
    shadow
        .into_iter()
        .enumerate()
        .map(|(i, a)| {
            // AFP translations use twentieths of a pixel.
            let shift = if i <= 8 {
                (i * 60 / 8) as f32 / 20.
            } else {
                (14 - i) as f32 / 2.
            };
            [shift, shift, f32::from(a as u8) / 255.]
        })
        .collect()
}

/// K188. Full-frame opacity, revealed width in logical pixels, and reveal opacity.
pub fn builtin_card_light() -> [[f32; 3]; 80] {
    // The exported sweep changes its opacity in discrete authored steps.
    const RELEASE: [u8; 42] = [
        255, 248, 242, 236, 230, 224, 218, 212, 206, 200, 194, 187, 181, 175, 169, 163, 157, 151,
        145, 139, 133, 128, 121, 115, 109, 103, 97, 91, 85, 79, 73, 67, 60, 54, 48, 42, 36, 30, 24,
        18, 12, 6,
    ];
    std::array::from_fn(|age| {
        let pulse = if age <= 10 {
            128 * age / 10
        } else {
            128 * (80 - age) / 70
        };
        let right = 163. + ((-163. + 326. * age.min(18) as f32 / 18.) * 20.).trunc() / 20.;
        let sweep = RELEASE.get(age.saturating_sub(18)).copied().unwrap_or(0);
        [pulse as f32 / 255., right, f32::from(sweep) / 255.]
    })
}

pub(super) fn read_touch(scene: &Scene) -> Result<Option<CardTouch>, String> {
    if !scene.labels.contains_key("touch") {
        return Ok(None);
    }
    let mut movie = SceneInstance::new(scene).map_err(|e| e.to_string())?;
    if scene.labels.contains_key("normal") {
        movie
            .root
            .goto_label("normal", true)
            .map_err(|e| e.to_string())?;
    }
    movie.step().map_err(|e| e.to_string())?;
    let origin = |m: &SceneInstance| {
        m.root
            .placed
            .iter()
            .find(|p| p.movie_name.as_deref() == Some("card_base"))
            .map(|p| [p.matrix.tx, p.matrix.ty])
    };
    let Some([ox, oy]) = origin(&movie) else {
        return Ok(None);
    };
    movie
        .root
        .goto_label("touch", true)
        .map_err(|e| e.to_string())?;
    let mut frames = Vec::new();
    for _ in 0..scene.frames.len() {
        movie.step().map_err(|e| e.to_string())?;
        let Some([x, y]) = origin(&movie) else {
            return Ok(None);
        };
        let shadow = movie
            .root
            .placed
            .iter()
            .find(|p| p.movie_name.as_deref() == Some("card_base_sdw"))
            .map_or(1., |p| if p.visible { p.mult_color[3] } else { 0. });
        frames.push([x - ox, y - oy, shadow]);
        if !movie.root.playing && movie.root.requested_frame.is_none() {
            break;
        }
    }
    Ok(Some(frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difficulty_light_cycles_through_56_images_under_the_digits() {
        use super::super::{Animation, Role};
        let Some(dir) = std::env::var_os("RB_FULL_ANIM_DIR") else {
            return;
        };
        for (archive, role, parent) in [
            ("music", Role::SelectDifficultyLight, "main_dif"),
            ("result", Role::ResultDifficultyLight, "music_main_dif"),
        ] {
            let path = std::path::Path::new(&dir).join(format!("{archive}.anim.json"));
            let package =
                rbafp::AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
            let clip =
                Animation::compile(package.scene("main_dif_select_eff").unwrap(), Some(role))
                    .unwrap();
            let mut orb = SceneInstance::new(package.scene(parent).unwrap()).unwrap();
            orb.step().unwrap();
            let depth = |name| {
                orb.root
                    .placed
                    .iter()
                    .find(|p| p.movie_name.as_deref() == Some(name))
                    .unwrap()
                    .depth
            };
            assert!(depth("main_dif_base") < depth("main_dif_select_eff"));
            assert!(depth("main_dif_select_eff") < depth("main_dif_select"));
            assert!(depth("main_dif_select") < depth("main_difas"));
            assert!(depth("main_difas") < depth("main_dif_title"));
            for tick in 0..224 {
                let frame = &clip.draws[clip.frames.sample(tick)];
                assert_eq!(frame.len(), 1, "{archive} step {tick}");
                assert_eq!(
                    clip.textures[frame[0].texture.unwrap()],
                    format!("time_eff_{:02}", tick % 112 / 2)
                );
                let half = 23. / 40.;
                for x in [-half, half] {
                    for y in [-half, half] {
                        assert!(frame[0].vertices.clone().any(|i| {
                            let [vx, vy] = clip.vertices[i as usize].position;
                            (vx - x).abs() < 1e-6 && (vy - y).abs() < 1e-6
                        }));
                    }
                }
            }
        }
    }

    #[test]
    fn card_base_light_and_mask_use_the_shared_eighty_step_cycle() {
        let Some(dir) = std::env::var_os("RB_FULL_ANIM_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join("music.anim.json");
        let archive = rbafp::AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        for (role, _, name) in super::super::BINDINGS
            .iter()
            .filter(|(r, _, _)| super::super::Role::MENU_MOVIES[1..5].contains(r))
        {
            let model = super::super::Animation::compile(archive.scene(name).unwrap(), Some(*role))
                .unwrap();
            assert_eq!(model.frame_count(), 80);
            for (age, [pulse, edge, alpha]) in builtin_card_light().into_iter().enumerate() {
                let frame = &model.draws[model.frames.sample(age as i32)];
                assert_eq!(frame.len(), if age < 60 { 3 } else { 2 });
                let vertices = |i: usize| {
                    let range = &frame[i].vertices;
                    &model.vertices[range.start as usize..range.end as usize]
                };
                assert_eq!(model.textures[frame[0].texture.unwrap()], *name);
                assert_eq!(model.textures[frame[1].texture.unwrap()], "card_base_light");
                assert!((vertices(1)[0].mult[3] - pulse).abs() < 1e-6);
                if age < 60 {
                    assert!(matches!(frame[2].blend, super::super::Blend::Add));
                    assert!((vertices(2)[0].mult[3] - alpha).abs() < 1e-6);
                    let right = vertices(2)
                        .iter()
                        .map(|v| (v.position[0] + 1.) * 163.)
                        .fold(0., f32::max);
                    assert!(
                        (right - edge).abs() < 0.051,
                        "{name} {age}: {right} / {edge}"
                    );
                }
            }
        }
    }

    #[test]
    fn card_touch_reaches_three_pixels_before_the_six_step_release() {
        let fallback = builtin_card_touch();
        assert_eq!(fallback[1], [0.35, 0.35, 223. / 255.]);
        assert_eq!(fallback[8], [3., 3., 0.]);
        assert_eq!(fallback[14], [0., 0., 1.]);
        let Some(dir) = std::env::var_os("RB_FULL_ANIM_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join("music.anim.json");
        let package = rbafp::AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            read_pitch(package.scene("card_all").unwrap()).unwrap(),
            Some(CARD_PITCH)
        );
        assert_eq!(read_pitch(package.scene("card").unwrap()).unwrap(), None);
        let actual = read_touch(package.scene("card").unwrap()).unwrap().unwrap();
        assert!(actual.len() >= fallback.len());
        for (i, frame) in actual.iter().enumerate() {
            let expected = fallback[i.min(14)];
            for channel in 0..3 {
                assert!(
                    (frame[channel] - expected[channel]).abs() < 0.0001,
                    "{i}: {frame:?}"
                );
            }
        }
    }
}
