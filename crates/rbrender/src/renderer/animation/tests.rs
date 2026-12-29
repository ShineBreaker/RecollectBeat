use super::*;
use crate::animation::FrameSlot;

fn image(width: u32, height: u32, seed: u8) -> Arc<AnimationImage> {
    let pixels = (0..width * height * 4)
        .map(|index| seed.wrapping_add(index as u8))
        .collect();
    Arc::new(AnimationImage {
        width,
        height,
        pixels,
    })
}

fn vertex(uv: [f32; 2]) -> Vertex {
    Vertex {
        position: [0.0; 2],
        uv,
        mult: [1.0; 4],
        add: [0.0; 4],
        w: 1.0,
        batch_center: [0.0; 2],
        batch_projection: 0,
    }
}

fn draw(start: u32, end: u32, texture: Option<usize>, blend: Blend) -> Draw {
    Draw {
        vertices: start..end,
        texture,
        frame_slot: None,
        blend,
    }
}

fn run_atlas(
    vertices: &[Vertex],
    draws: &[Draw],
    frames: &[Range<usize>],
    images: &[Arc<AnimationImage>],
) -> Option<AtlasBuild> {
    build_atlas(vertices, draws, frames, images, 4096, ATLAS_PIXEL_BUDGET)
}

#[test]
#[allow(
    clippy::single_range_in_vec_init,
    reason = "This test intentionally passes one frame range."
)]
fn shared_atlas_packs_identical_images_once_across_roles() {
    let shared = image(2, 2, 1);
    let first_local = image(1, 1, 40);
    let second_local = image(3, 1, 80);
    let vertices = (0..6).map(|_| vertex([0.5, 0.5])).collect::<Vec<_>>();
    let draws_a = [
        draw(0, 3, Some(0), Blend::Add),
        draw(3, 6, Some(1), Blend::Normal),
    ];
    let draws_b = [
        draw(0, 3, Some(0), Blend::Add),
        draw(3, 6, Some(1), Blend::Normal),
    ];
    let images_a = [Arc::clone(&shared), first_local];
    let images_b = [shared, second_local];
    let ranges = [0..2].to_vec();
    let clips = [
        SharedClip {
            role: Role::Hit,
            vertices: &vertices,
            draws: &draws_a,
            ranges: ranges.clone(),
            images: &images_a,
        },
        SharedClip {
            role: Role::SlideHit,
            vertices: &vertices,
            draws: &draws_b,
            ranges: ranges.clone(),
            images: &images_b,
        },
    ];
    let (plan, geometry) =
        build_shared_atlas(&clips, 4096, ATLAS_PIXEL_BUDGET).expect("both clips fit");
    assert_eq!(
        plan.regions.len(),
        3,
        "the shared image is packed once: {:?}",
        plan.regions.keys().collect::<Vec<_>>()
    );
    assert_eq!(geometry.len(), 2);
    assert_eq!(geometry[0].0, Role::Hit);
    assert_eq!(geometry[1].0, Role::SlideHit);
    assert_eq!(
        geometry[0].1.vertices[0].uv, geometry[1].1.vertices[0].uv,
        "both roles sample the shared image from one region"
    );
    assert_ne!(
        geometry[0].1.vertices[3].uv, geometry[1].1.vertices[3].uv,
        "the role-local images keep separate regions"
    );
    assert!(geometry
        .iter()
        .all(|(_, built)| built.frames[&(0, 2)] == (0..2)));
    assert!(
        build_shared_atlas(&clips, 4096, 1).is_none(),
        "a group over the pixel budget falls back"
    );
}

#[test]
fn atlas_uvs_use_the_interior_and_replicate_every_edge_texel() {
    let image = Arc::new(AnimationImage {
        width: 2,
        height: 2,
        pixels: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    });
    let vertices = vec![vertex([0.0, 0.0]), vertex([1.0, 1.0]), vertex([0.25, 0.75])];
    let draws = [draw(0, 3, Some(0), Blend::Normal)];
    let built = run_atlas(
        &vertices,
        &draws,
        std::slice::from_ref(&(0..1)),
        std::slice::from_ref(&image),
    )
    .unwrap();
    let region = built.plan.regions[&AtlasKey::Image(0)];
    let atlas = (built.plan.width, built.plan.height);
    assert_eq!(built.vertices[0].uv, atlas_uv(region, atlas, [0.0, 0.0]));
    assert_eq!(built.vertices[1].uv, atlas_uv(region, atlas, [1.0, 1.0]));
    assert_eq!(built.vertices[2].uv, atlas_uv(region, atlas, [0.25, 0.75]));

    let pixel = |x: u32, y: u32| {
        let at = ((y * built.plan.width + x) * 4) as usize;
        let mut value = [0; 4];
        value.copy_from_slice(&built.plan.pixels[at..at + 4]);
        value
    };
    for x in region.x..region.x + region.width {
        assert_eq!(pixel(x, region.y - 1), pixel(x, region.y), "top {x}");
        assert_eq!(
            pixel(x, region.y + region.height),
            pixel(x, region.y + region.height - 1),
            "bottom {x}"
        );
    }
    for y in region.y..region.y + region.height {
        assert_eq!(pixel(region.x - 1, y), pixel(region.x, y), "left {y}");
        assert_eq!(
            pixel(region.x + region.width, y),
            pixel(region.x + region.width - 1, y),
            "right {y}"
        );
    }
    assert_eq!(pixel(region.x - 1, region.y - 1), pixel(region.x, region.y));
    assert_eq!(
        pixel(region.x + region.width, region.y + region.height),
        pixel(region.x + region.width - 1, region.y + region.height - 1)
    );
}

#[test]
fn adjacent_same_blend_draws_share_one_atlas_range() {
    let images = [image(2, 2, 1), image(3, 1, 40)];
    let vertices = (0..12).map(|_| vertex([0.5, 0.5])).collect::<Vec<_>>();
    let draws = [
        draw(0, 6, Some(0), Blend::Add),
        draw(6, 12, Some(1), Blend::Add),
    ];
    let built = run_atlas(&vertices, &draws, std::slice::from_ref(&(0..2)), &images).unwrap();
    assert_eq!(built.draws.len(), 1);
    assert_eq!(built.draws[0].vertices, 0..12);
    assert_eq!(built.draws[0].blend, Blend::Add);
    assert_eq!(built.frames[&(0, 2)], 0..1);
    assert_ne!(built.vertices[0].uv, built.vertices[6].uv);
}

#[test]
fn blend_changes_split_draws_and_preserve_order() {
    let images = [image(1, 1, 0), image(1, 1, 20), image(1, 1, 40)];
    let vertices = (0..9).map(|_| vertex([0.5, 0.5])).collect::<Vec<_>>();
    let draws = [
        draw(0, 3, Some(0), Blend::Add),
        draw(3, 6, Some(1), Blend::Normal),
        draw(6, 9, Some(2), Blend::Add),
    ];
    let built = run_atlas(&vertices, &draws, std::slice::from_ref(&(0..3)), &images).unwrap();
    let blends: Vec<_> = built.draws.iter().map(|draw| draw.blend).collect();
    let ranges: Vec<_> = built
        .draws
        .iter()
        .map(|draw| draw.vertices.clone())
        .collect();
    assert_eq!(blends, vec![Blend::Add, Blend::Normal, Blend::Add]);
    assert_eq!(ranges, vec![0..3, 3..6, 6..9]);
}

#[test]
fn keep_previous_uses_the_frame_local_blend_then_merges() {
    let images = [image(1, 1, 1), image(1, 1, 2)];
    let vertices = (0..15).map(|_| vertex([0.5, 0.5])).collect::<Vec<_>>();
    let draws = [
        draw(0, 3, Some(0), Blend::Add),
        draw(3, 6, Some(1), Blend::KeepPrevious),
        draw(6, 9, Some(1), Blend::KeepPrevious),
        draw(9, 12, Some(0), Blend::KeepPrevious),
        draw(12, 15, Some(1), Blend::Normal),
    ];
    let built = run_atlas(&vertices, &draws, &[0..3, 3..5], &images).unwrap();
    assert_eq!(built.draws.len(), 2);
    assert_eq!(built.draws[0].vertices, 0..9);
    assert_eq!(built.draws[0].blend, Blend::Add);
    assert_eq!(built.draws[1].vertices, 9..15);
    assert_eq!(built.draws[1].blend, Blend::Normal);
    assert_eq!(built.frames[&(0, 3)], 0..1);
    assert_eq!(built.frames[&(3, 5)], 1..2);
}

#[test]
fn frame_slot_draws_disable_the_atlas() {
    let vertices = vec![vertex([0.0; 2]); 3];
    let draws = [Draw {
        vertices: 0..3,
        texture: None,
        frame_slot: Some(FrameSlot::Round),
        blend: Blend::Add,
    }];
    assert!(run_atlas(&vertices, &draws, std::slice::from_ref(&(0..1)), &[]).is_none());
}

#[test]
fn oversize_atlases_fall_back_whole() {
    let image = image(8, 8, 0);
    let vertices = vec![vertex([0.0; 2]); 3];
    let draws = [draw(0, 3, Some(0), Blend::Normal)];
    assert!(
        build_atlas(
            &vertices,
            &draws,
            std::slice::from_ref(&(0..1)),
            std::slice::from_ref(&image),
            8,
            ATLAS_PIXEL_BUDGET,
        )
        .is_none(),
        "a 10x10 padded cell exceeds an 8px atlas"
    );
    assert!(
        build_atlas(
            &vertices,
            &draws,
            std::slice::from_ref(&(0..1)),
            std::slice::from_ref(&image),
            4096,
            32,
        )
        .is_none(),
        "the padded atlas exceeds the pixel budget"
    );
}

#[test]
fn texture_none_uses_a_white_atlas_region() {
    let vertices = vec![vertex([0.0; 2]); 3];
    let draws = [draw(0, 3, None, Blend::Normal)];
    let built = run_atlas(&vertices, &draws, std::slice::from_ref(&(0..1)), &[]).unwrap();
    let region = built.plan.regions[&AtlasKey::White];
    assert_eq!((region.width, region.height), (1, 1));
    assert!(built.plan.pixels.iter().all(|channel| *channel == 255));
    assert_eq!(
        built.vertices[0].uv,
        atlas_uv(region, (built.plan.width, built.plan.height), [0.0, 0.0])
    );
}

#[test]
fn authored_frames_never_merge_across_their_boundary() {
    let vertices = (0..6).map(|_| vertex([0.5, 0.5])).collect::<Vec<_>>();
    let draws = [draw(0, 3, None, Blend::Add), draw(3, 6, None, Blend::Add)];
    let built = run_atlas(&vertices, &draws, &[0..1, 1..2], &[]).unwrap();
    assert_eq!(built.draws.len(), 2);
    assert_eq!(built.frames[&(0, 1)], 0..1);
    assert_eq!(built.frames[&(1, 2)], 1..2);
}

#[test]
fn uvs_outside_the_source_image_fall_back_to_per_image_draws() {
    let image = image(1, 1, 0);
    let vertices = vec![vertex([0.0, 0.0]), vertex([1.5, 0.0]), vertex([0.0, 1.0])];
    let draws = [draw(0, 3, Some(0), Blend::Normal)];
    assert!(run_atlas(&vertices, &draws, std::slice::from_ref(&(0..1)), &[image],).is_none());
}
