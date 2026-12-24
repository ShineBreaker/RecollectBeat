use super::*;

fn position(top: bool) -> crate::ObjectPosition {
    if top {
        crate::ObjectPosition::Top
    } else {
        crate::ObjectPosition::Bottom
    }
}

#[test]
fn window_grades() {
    assert_eq!(grade_for_hit(WINDOWS_A, 3), Grade::Just);
    assert_eq!(grade_for_hit(WINDOWS_A, -2), Grade::Just);
    assert_eq!(grade_for_hit(WINDOWS_A, 4), Grade::Great);
    assert_eq!(grade_for_hit(WINDOWS_A, -5), Grade::Great);
    assert_eq!(grade_for_hit(WINDOWS_A, 6), Grade::Good);
    assert_eq!(grade_for_hit(WINDOWS_A, -6), Grade::Good);
    assert_eq!(grade_for_hit(WINDOWS_A, 16), Grade::Good);
}

#[test]
fn switch_point_window_uses_the_b_great_boundary_and_good_range() {
    assert_eq!(WINDOWS_B.great.max, 5);
    assert!(SWITCH_POINT_WINDOW.contains(-9));
    assert!(SWITCH_POINT_WINDOW.contains(9));
    assert!(!SWITCH_POINT_WINDOW.contains(-10));
    assert_eq!(LONG_HEAD_MISS_C0, -10);
}

#[test]
fn switch_release_footprint_covers_the_largest_selectable_note() {
    // 72 px note sprite * the 1.10 maximum renderer scale = 79.2 px, rounded up to 80 px.
    assert_eq!(SWITCH_RELEASE_HALF_EXTENT, 40);
    assert!(point_in_switch_release(100, 200, 140, 240));
    assert!(point_in_switch_release(100, 200, 60, 160));
    assert!(!point_in_switch_release(100, 200, 141, 200));
    assert!(!point_in_switch_release(100, 200, 100, 159));
}

#[test]
fn buckets() {
    assert_eq!(bucket_for(Grade::Miss, 0), 0);
    assert_eq!(bucket_for(Grade::Just, 0), 4);
    assert_eq!(bucket_for(Grade::Great, -2), 2);
    assert_eq!(bucket_for(Grade::Good, -12), 1);
    assert_eq!(bucket_for(Grade::Good, 16), 7);
}

#[test]
fn rect_grows_downwards_and_blocks_early_objects() {
    // local tap at (192, 1101), tap at (192, 1101)
    assert!(point_in_rect(
        Kind::Tap,
        position(false),
        -1,
        192,
        1101,
        192,
        1101,
        1098
    ));
    assert!(point_in_rect(
        Kind::Tap,
        position(false),
        -1,
        192,
        1200,
        192,
        1200,
        1098
    ));
    // too early: y below 976
    assert!(!point_in_rect(
        Kind::Tap,
        position(false),
        -1,
        192,
        970,
        192,
        970,
        1098
    ));
    // slide wide rectangle
    assert!(point_in_rect(
        Kind::Slide,
        position(false),
        0,
        192,
        1101,
        192 + 179,
        1101,
        1098
    ));
    assert!(!point_in_rect(
        Kind::Slide,
        position(false),
        1,
        192,
        1101,
        192 + 121,
        1101,
        1098
    ));
}

#[test]
fn wide_note_rectangles_follow_the_chart_width_flag() {
    assert!(point_in_rect_with_width(
        Kind::Tap,
        position(true),
        -1,
        1,
        500,
        500,
        500,
        500,
        1098
    ));
    assert!(!point_in_rect_with_width(
        Kind::Tap,
        position(true),
        -1,
        1,
        500,
        500,
        621,
        500,
        1098
    ));
    assert!(point_in_rect_with_width(
        Kind::Tap,
        position(true),
        -1,
        2,
        500,
        500,
        680,
        500,
        1098
    ));
    assert!(!point_in_rect_with_width(
        Kind::Tap,
        position(true),
        -1,
        2,
        500,
        500,
        681,
        500,
        1098
    ));
}

/// The pre-refactor point test, kept verbatim. The default scale must agree with it
/// everywhere, so the reference must not be `point_in_rect` (which now delegates to
/// `judge_rect` and would pass by construction).
#[allow(
    clippy::too_many_arguments,
    reason = "This independent reference predicate keeps the pre-refactor input shape"
)]
fn arcade_point_in_rect(
    kind: Kind,
    position: crate::ObjectPosition,
    t190: i32,
    isset: u8,
    x: i32,
    y: i32,
    tap_x: i32,
    tap_y: i32,
    line_y: i32,
) -> bool {
    let half_w = half_width_with_width(kind, t190, isset);
    let half_h = half_height(kind);
    if (tap_x - x).abs() > half_w {
        return false;
    }
    if position == crate::ObjectPosition::Top {
        return (tap_y - y).abs() <= half_h;
    }
    let lower_half = line_y > (crate::geometry::LINE_1P + crate::geometry::LINE_2P) / 2;
    if lower_half {
        if y < MIN_BOTTOM_HIT_Y {
            return false;
        }
        let upper = line_y - 108 - half_h;
        let lower = 2 * y - upper;
        (upper..=lower).contains(&tap_y)
    } else {
        let mirrored_gate = crate::geometry::LINE_1P + crate::geometry::LINE_2P - MIN_BOTTOM_HIT_Y;
        if y > mirrored_gate {
            return false;
        }
        let lower_edge = line_y + 108 + half_h;
        let upper_edge = 2 * y - lower_edge;
        (upper_edge..=lower_edge).contains(&tap_y)
    }
}

/// A contiguous window plus the three integers around each rectangle edge, so the sweep
/// covers interior, exterior and both sides of every boundary.
fn sweep_axis(base: i32, radius: i32, edges: [i32; 2]) -> Vec<i32> {
    let mut values: Vec<i32> = (base - radius..=base + radius).collect();
    for edge in edges {
        for delta in -1..=1 {
            values.push(edge + delta);
        }
    }
    values.sort_unstable();
    values.dedup();
    values
}

#[test]
fn default_area_matches_the_arcade_point_test_on_a_full_grid() {
    // Product extension (`JudgeArea`): at the default scale the rectangle must accept
    // exactly the points the arcade predicate accepted, including the empty mirrored band.
    let positions = [(192, 1101), (384, 204), (640, 976)];
    let line_ys = [1098, 204, 26];
    let mut compared = 0usize;
    for kind in [Kind::Tap, Kind::Long, Kind::Slide, Kind::SwitchLong] {
        for top in [false, true] {
            for t190 in [-1, 0, 1] {
                for isset in [0u8, 1, 2] {
                    for line_y in line_ys {
                        for (x, y) in positions {
                            let rect = judge_rect(
                                kind,
                                position(top),
                                t190,
                                isset,
                                x,
                                y,
                                line_y,
                                JudgeArea::default(),
                            );
                            let (x_edges, y_edges) =
                                rect.map_or(([x, x], [y, y]), |r| ([r.x0, r.x1], [r.y0, r.y1]));
                            let xs = sweep_axis(x, 200, x_edges);
                            let ys = sweep_axis(y, 120, y_edges);
                            for &tap_x in &xs {
                                for &tap_y in &ys {
                                    let expected = arcade_point_in_rect(
                                        kind,
                                        position(top),
                                        t190,
                                        isset,
                                        x,
                                        y,
                                        tap_x,
                                        tap_y,
                                        line_y,
                                    );
                                    assert_eq!(
                                        rect.is_some_and(|r| r.contains(tap_x, tap_y)),
                                        expected,
                                        "{kind:?} top={top} t190={t190} isset={isset} \
                                             line={line_y} obj=({x},{y}) tap=({tap_x},{tap_y})"
                                    );
                                    compared += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        compared > 10_000_000,
        "the sweep must compare a dense grid, compared {compared} points"
    );
}

#[test]
fn area_scales_half_extents_but_not_the_gate_or_the_band_constant() {
    let rect = |percent: u16, y: i32| {
        judge_rect(
            Kind::Tap,
            position(false),
            -1,
            0,
            192,
            y,
            1098,
            JudgeArea::from_percent(percent).expect("valid percent"),
        )
    };
    // Tap: half width 130, half height 97. 50 % rounds 48.5 to 49 and 150 % 145.5 to 146;
    // the 108 band constant and the 976 gate are not scaled.
    let band = |half_h: i32| (1098 - 108 - half_h, 1101);
    for (percent, half_w, half_h) in [(50, 65, 49), (100, 130, 97), (150, 195, 146)] {
        let (y0, y) = band(half_h);
        let expected = Rect {
            x0: 192 - half_w,
            x1: 192 + half_w,
            y0,
            y1: 2 * y - y0,
        };
        assert_eq!(rect(percent, 1101), Some(expected), "area {percent} %");
    }
    assert!(rect(150, MIN_BOTTOM_HIT_Y).is_some());
    assert_eq!(rect(150, MIN_BOTTOM_HIT_Y - 1), None);
    assert_eq!(rect(50, MIN_BOTTOM_HIT_Y - 1), None);

    // The chart width flag (120 / 180 px half widths) takes the same factor.
    let wide = |percent: u16, isset: u8| {
        judge_rect(
            Kind::Tap,
            position(true),
            -1,
            isset,
            500,
            500,
            1098,
            JudgeArea::from_percent(percent).expect("valid percent"),
        )
        .expect("top rect")
    };
    assert_eq!(wide(50, 1).x1 - wide(50, 1).x0, 2 * 60);
    assert_eq!(wide(150, 2).x1 - wide(150, 2).x0, 2 * 270);
    assert_eq!(wide(100, 1).x1 - wide(100, 1).x0, 2 * 120);
    // Long notes keep their longer half extents (144 / 108), scaled the same way.
    let long = judge_rect(
        Kind::Long,
        position(true),
        -1,
        0,
        500,
        500,
        1098,
        JudgeArea::from_percent(50).expect("valid percent"),
    )
    .expect("top rect");
    assert_eq!((long.x1 - long.x0, long.y1 - long.y0), (2 * 72, 2 * 54));
}

#[test]
fn judge_area_rejects_out_of_range_percentages() {
    for percent in [
        JUDGE_AREA_MIN_PERCENT,
        JUDGE_AREA_DEFAULT_PERCENT,
        JUDGE_AREA_MAX_PERCENT,
    ] {
        assert_eq!(
            JudgeArea::from_percent(percent).expect("valid").percent(),
            percent
        );
    }
    for percent in [
        0,
        JUDGE_AREA_MIN_PERCENT - 1,
        JUDGE_AREA_MAX_PERCENT + 1,
        u16::MAX,
    ] {
        assert!(
            JudgeArea::from_percent(percent).is_err(),
            "{percent} % accepted"
        );
    }
    assert_eq!(JudgeArea::default().percent(), JUDGE_AREA_DEFAULT_PERCENT);
}

#[test]
fn high_hi_speed_can_make_the_mirrored_band_empty() {
    // x2.0 is raw level 10: the upper judge line recedes to 204 - 894 = -690, so the mirrored
    // band's lower edge is -690 + 108 + half_h (< 0). An object at y = 300 is above the
    // mirrored gate (326) but has not entered the band: the interval is empty.
    for percent in [50, 100, 150] {
        let area = JudgeArea::from_percent(percent).expect("valid percent");
        assert_eq!(
            judge_rect(Kind::Tap, position(false), -1, 0, 384, 300, -690, area),
            None,
            "empty mirrored band at {percent} %"
        );
        for tap_y in [0, 100, 300, 500, 1026] {
            assert!(!point_in_rect_with_area(
                Kind::Tap,
                position(false),
                -1,
                0,
                384,
                300,
                384,
                tap_y,
                -690,
                area
            ));
        }
    }
    // Inside the band the rectangle exists again (y = -600 lies between -715 and -485).
    assert!(judge_rect(
        Kind::Tap,
        position(false),
        -1,
        0,
        384,
        -600,
        -690,
        JudgeArea::default()
    )
    .is_some());
    // The 326 mirrored gate itself is unscaled: at the arcade line the band is wide enough,
    // so only the gate can reject y = 327.
    assert!(
        judge_rect(
            Kind::Tap,
            position(false),
            -1,
            0,
            384,
            326,
            204,
            JudgeArea::default()
        )
        .is_some(),
        "y = 326 is on the mirrored gate"
    );
    assert_eq!(
        judge_rect(
            Kind::Tap,
            position(false),
            -1,
            0,
            384,
            327,
            204,
            JudgeArea::default()
        ),
        None
    );
}

fn centre(zone: &JudgeZone) -> (i32, i32) {
    (
        (zone.rect.x0 + zone.rect.x1) / 2,
        (zone.rect.y0 + zone.rect.y1) / 2,
    )
}

/// The zone standing on x = 384 of screen half `side`.
fn lane_zone(zones: &[JudgeZone], side: usize) -> Rect {
    zones
        .iter()
        .find(|zone| zone.route_side == side && !zone.top && centre(zone).0 == 384)
        .expect("a lane zone on x = 384")
        .rect
}

#[test]
fn judge_zones_stand_on_every_lane_and_ring_of_the_local_halves() {
    // Product extension: solo play has the lower half only. Side 1 mirrors the lane table
    // (slots 9..=15 read right to left); the TOP slots 25/26/27 are x = 128/640/384
    // before that mirror.
    use rbchart::Difficulty;
    let solo = |difficulty| {
        judge_zones(
            crate::geometry::Geo::arcade(),
            JudgeArea::default(),
            [false, true],
            difficulty,
        )
    };
    let ring_centres = |zones: &[JudgeZone]| {
        zones
            .iter()
            .filter(|zone| zone.top)
            .map(centre)
            .collect::<Vec<_>>()
    };
    let zones = solo(Difficulty::Hard);
    assert_eq!(
        zones
            .iter()
            .filter(|zone| !zone.top)
            .map(centre)
            .collect::<Vec<_>>(),
        [
            (672, 1098),
            (576, 1098),
            (480, 1098),
            (384, 1098),
            (288, 1098),
            (192, 1098),
            (96, 1098)
        ]
    );
    assert_eq!(ring_centres(&zones), [(640, 871), (128, 871), (384, 871)]);
    // An ordinary tap on its arrival point: 130 px either side, 108 + 97 above and below
    // the judgement line; a TOP tap is judged in its own box around the ring.
    assert_eq!(
        zones[0].rect,
        Rect {
            x0: 542,
            x1: 802,
            y0: 893,
            y1: 1303
        }
    );
    assert_eq!(
        zones[7].rect,
        Rect {
            x0: 510,
            x1: 770,
            y0: 774,
            y1: 968
        }
    );

    // The rings follow the difficulty (``): the two outer ones only up to
    // MEDIUM, the centre one from HARD on. The seven lane zones never change.
    for (difficulty, rings) in [
        (Difficulty::Basic, 2),
        (Difficulty::Medium, 2),
        (Difficulty::Hard, 3),
        (Difficulty::Special, 3),
        (Difficulty::WhiteHard, 3),
    ] {
        let zones = solo(difficulty);
        assert_eq!(zones.len(), 7 + rings, "{difficulty:?}");
        let mut centres = ring_centres(&zones);
        centres.sort_unstable();
        let mut expected = vec![(128, 871), (640, 871)];
        if rings == 3 {
            expected.push((384, 871));
        }
        expected.sort_unstable();
        assert_eq!(centres, expected, "{difficulty:?}");
    }
}

#[test]
fn judge_zones_follow_the_area_scale_and_the_hi_speed_lines() {
    // Product extension: dual play has both halves, twenty zones in all.
    let both = |geo, area| judge_zones(geo, area, [true, true], rbchart::Difficulty::Hard);
    assert_eq!(
        both(crate::geometry::Geo::arcade(), JudgeArea::default()).len(),
        20
    );
    assert_eq!(
        judge_zones(
            crate::geometry::Geo::arcade(),
            JudgeArea::default(),
            [true, true],
            rbchart::Difficulty::Basic
        )
        .len(),
        18,
        "BASIC has no centre ring on either half"
    );

    // 50 %: half width 65, half height 49. The upper half is the lower one mirrored.
    let zones = both(
        crate::geometry::Geo::arcade(),
        JudgeArea::from_percent(50).expect("valid percent"),
    );
    assert_eq!(
        lane_zone(&zones, 1),
        Rect {
            x0: 319,
            x1: 449,
            y0: 941,
            y1: 1255
        }
    );
    assert_eq!(
        lane_zone(&zones, 0),
        Rect {
            x0: 319,
            x1: 449,
            y0: 47,
            y1: 361
        }
    );

    // 150 %: half width 195, half height 146.
    let zones = both(
        crate::geometry::Geo::arcade(),
        JudgeArea::from_percent(150).expect("valid percent"),
    );
    assert_eq!(
        lane_zone(&zones, 1),
        Rect {
            x0: 189,
            x1: 579,
            y0: 844,
            y1: 1352
        }
    );
    assert_eq!(
        lane_zone(&zones, 0),
        Rect {
            x0: 189,
            x1: 579,
            y0: -50,
            y1: 458
        }
    );

    // x2.0 (raw level 10): the upper judgement line recedes by 894 px and its ring by as
    // much; the lower half does not move.
    let zones = both(
        crate::geometry::Geo::new(2.0).expect("valid speed"),
        JudgeArea::default(),
    );
    assert_eq!(zones.len(), 20, "a zone never empties at any HI-SPEED");
    assert_eq!(
        lane_zone(&zones, 0),
        Rect {
            x0: 254,
            x1: 514,
            y0: -895,
            y1: -485
        }
    );
    assert_eq!(
        lane_zone(&zones, 1),
        Rect {
            x0: 254,
            x1: 514,
            y0: 893,
            y1: 1303
        }
    );
    let upper_ring = zones
        .iter()
        .find(|zone| zone.route_side == 0 && zone.top && centre(zone).0 == 384)
        .expect("the upper centre ring");
    assert_eq!(centre(upper_ring), (384, 431 - 894));
}

fn outlines_at(
    percent: u16,
    local_halves: [bool; 2],
    difficulty: rbchart::Difficulty,
) -> Vec<JudgeOutline> {
    judge_outlines(
        crate::geometry::Geo::arcade(),
        JudgeArea::from_percent(percent).expect("valid percent"),
        local_halves,
        difficulty,
    )
}

/// The outline of `shape` standing on x = 384.
fn centre_outline(outlines: &[JudgeOutline], shape: OutlineShape, top: bool) -> Rect {
    outlines
        .iter()
        .find(|outline| {
            outline.shape == shape
                && outline.top == top
                && (outline.rect.x0 + outline.rect.x1) / 2 == 384
        })
        .unwrap_or_else(|| panic!("no {shape:?} outline on x = 384 (top = {top})"))
        .rect
}

#[test]
fn judge_outlines_cover_lanes_rings_and_the_slide_shapes() {
    // Product extension: a long note on every lane and ring of the zones, plus the five
    // slide shapes of the loader's lane remap. Side 1 mirrors the lane table, so lane 1
    // (slot 10) is on the right at x = 576 / 640 and lane 5 (slot 14) on the left.
    let outlines = outlines_at(100, [false, true], rbchart::Difficulty::Hard);
    assert_eq!(
        outlines
            .iter()
            .filter(|outline| outline.shape == OutlineShape::Long)
            .count(),
        7 + 3
    );
    assert!(outlines.iter().all(|outline| outline.route_side == 1));
    assert!(outlines
        .iter()
        .filter(|outline| outline.shape == OutlineShape::Slide)
        .all(|outline| !outline.top));
    // A long note on the line: 144 px either side, 108 + 108 above and below it. On a ring
    // it is judged in its own 144 x 108 box.
    assert_eq!(
        centre_outline(&outlines, OutlineShape::Long, false),
        Rect {
            x0: 240,
            x1: 528,
            y0: 882,
            y1: 1314
        }
    );
    assert_eq!(
        centre_outline(&outlines, OutlineShape::Long, true),
        Rect {
            x0: 240,
            x1: 528,
            y0: 763,
            y1: 979
        }
    );
    // Slides are as tall as a tap; the remap marker picks the width and shifts the arrival
    // point: narrow (half width 120) on x = 128 / 640, wide (180) on x = 192 / 576.
    let mut slides: Vec<_> = outlines
        .iter()
        .filter(|outline| outline.shape == OutlineShape::Slide)
        .map(|outline| {
            (
                outline.rect.x0,
                outline.rect.x1,
                outline.rect.y0,
                outline.rect.y1,
            )
        })
        .collect();
    slides.sort_unstable();
    assert_eq!(
        slides,
        [
            (8, 248, 893, 1303),
            (12, 372, 893, 1303),
            (264, 504, 893, 1303),
            (396, 756, 893, 1303),
            (520, 760, 893, 1303)
        ]
    );

    // BASIC has no centre ring, so no outline for a TOP long note there either.
    let outlines = outlines_at(100, [false, true], rbchart::Difficulty::Basic);
    assert_eq!(
        outlines.len(),
        7 + 2 + 5,
        "BASIC: seven lanes, two rings, five slides"
    );
    assert!(outlines
        .iter()
        .filter(|outline| outline.top)
        .all(|outline| (outline.rect.x0 + outline.rect.x1) / 2 != 384));
    assert_eq!(
        outlines_at(100, [true, true], rbchart::Difficulty::Hard).len(),
        2 * (7 + 3 + 5),
        "dual play has both halves"
    );
}

#[test]
fn judge_outlines_follow_the_area_scale() {
    // The scale widens the half width and the half height of these rectangles like every
    // other one: a long note 144 / 108 px, the narrow centre slide 120 / 97 px.
    for (percent, long, slide) in [
        (
            50,
            Rect {
                x0: 312,
                x1: 456,
                y0: 936,
                y1: 1260,
            },
            Rect {
                x0: 324,
                x1: 444,
                y0: 941,
                y1: 1255,
            },
        ),
        (
            100,
            Rect {
                x0: 240,
                x1: 528,
                y0: 882,
                y1: 1314,
            },
            Rect {
                x0: 264,
                x1: 504,
                y0: 893,
                y1: 1303,
            },
        ),
        (
            150,
            Rect {
                x0: 168,
                x1: 600,
                y0: 828,
                y1: 1368,
            },
            Rect {
                x0: 204,
                x1: 564,
                y0: 844,
                y1: 1352,
            },
        ),
    ] {
        let outlines = outlines_at(percent, [false, true], rbchart::Difficulty::Hard);
        assert_eq!(
            centre_outline(&outlines, OutlineShape::Long, false),
            long,
            "{percent} %"
        );
        assert_eq!(
            centre_outline(&outlines, OutlineShape::Slide, false),
            slide,
            "{percent} %"
        );
    }
}
