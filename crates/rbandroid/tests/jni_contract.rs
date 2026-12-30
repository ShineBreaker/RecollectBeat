//! Source-level JNI contract check between the Kotlin declarations in `RbPlayer.kt` and the
//! `Java_io_recollectbeat_player_RbPlayer_*` exports in `crates/rbandroid`.
//!
//! The Android-only bridge is not compiled on the host, so a parameter added to one side only
//! would pass `just build-kotlin` and `just clippy-android` separately. This test pins the
//! explicit expected signature of `nativeLoadSong` (arity, order and the trailing
//! `audioOffsetMs` ↔ `audio_offset_ms`) and verifies arity/type parity for every other
//! declaration. It never normalizes camelCase to snake_case for name equality: the existing
//! `justCollection` ↔ `collection_enabled` pair differs and is covered by the explicit table.

use std::collections::BTreeMap;
use std::path::PathBuf;

type Params = Vec<(String, String)>;
type Signatures = BTreeMap<String, Params>;

fn find_matching(text: &str, open: usize, start: char, end: char) -> usize {
    let mut depth = 0usize;
    for (offset, ch) in text[open..].char_indices() {
        if ch == start {
            depth += 1;
        } else if ch == end {
            depth -= 1;
            if depth == 0 {
                return open + offset;
            }
        }
    }
    panic!("unclosed {start} in {text:?}");
}

fn split_top_level(text: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (offset, ch) in text.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            c if c == separator && depth == 0 => {
                parts.push(text[start..offset].to_owned());
                start = offset + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(text[start..].to_owned());
    parts
}

fn type_head(ty: &str) -> String {
    let ty = ty.trim();
    let head = ty.split(['<', ' ']).next().unwrap_or(ty);
    head.rsplit("::").next().unwrap_or(head).to_owned()
}

fn parse_rust_exports(source: &str) -> Signatures {
    let mut functions = BTreeMap::new();
    let marker = "fn Java_io_recollectbeat_player_RbPlayer_";
    let mut rest = source;
    while let Some(found) = rest.find(marker) {
        let after = &rest[found + marker.len()..];
        let name_end = after
            .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .unwrap_or(after.len());
        let name = after[..name_end].to_owned();
        let tail = &after[name_end..];
        let open = tail
            .find('(')
            .unwrap_or_else(|| panic!("no args for {name}"));
        let close = find_matching(tail, open, '(', ')');
        let params = split_top_level(&tail[open + 1..close], ',');
        let mut parsed = Vec::new();
        for param in params {
            let param = param.trim();
            if param.is_empty() {
                continue;
            }
            let (left, right) = param
                .split_once(':')
                .unwrap_or_else(|| panic!("bad Rust parameter {param:?} in {name}"));
            let param_name = left.trim().trim_start_matches("mut ").trim().to_owned();
            parsed.push((param_name, type_head(right)));
        }
        assert!(
            parsed.len() >= 2
                && matches!(parsed[0].0.as_str(), "env" | "_env")
                && matches!(parsed[1].0.as_str(), "this" | "_this"),
            "{name} must start with env and this: {parsed:?}"
        );
        parsed.drain(..2);
        functions.insert(name, parsed);
        rest = &tail[close + 1..];
    }
    functions
}

fn parse_kotlin_externals(source: &str) -> Signatures {
    let mut functions = BTreeMap::new();
    let marker = "external fun ";
    let mut rest = source;
    while let Some(found) = rest.find(marker) {
        let after = &rest[found + marker.len()..];
        let open = after
            .find('(')
            .unwrap_or_else(|| panic!("no args in {after:?}"));
        let name = after[..open].trim().to_owned();
        let close = find_matching(after, open, '(', ')');
        let params = split_top_level(&after[open + 1..close], ',');
        let mut parsed = Vec::new();
        for param in params {
            let param = param.trim();
            if param.is_empty() {
                continue;
            }
            let (left, right) = param
                .split_once(':')
                .unwrap_or_else(|| panic!("bad Kotlin parameter {param:?} in {name}"));
            parsed.push((left.trim().to_owned(), right.trim().to_owned()));
        }
        assert!(functions.insert(name, parsed).is_none());
        rest = &after[close + 1..];
    }
    functions
}

fn expected_rust_type(kotlin_type: &str) -> &'static str {
    match kotlin_type.trim_end_matches('?') {
        "String" => "JString",
        "Int" => "jint",
        "Float" => "jfloat",
        "Boolean" => "jboolean",
        "Long" => "jlong",
        "ByteArray" => "JByteArray",
        "IntArray" => "JIntArray",
        "FloatArray" => "JFloatArray",
        "Array<String>" => "JObjectArray",
        _ => "JObject",
    }
}

fn sources() -> (Signatures, Signatures) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let kotlin = std::fs::read_to_string(
        root.join("../../player/app/src/main/java/io/recollectbeat/player/RbPlayer.kt"),
    )
    .expect("read RbPlayer.kt");
    let mut rust_source =
        std::fs::read_to_string(root.join("src/jni_bridge.rs")).expect("read jni_bridge.rs");
    rust_source.push_str(
        &std::fs::read_to_string(root.join("src/jni_bridge/hit.rs")).expect("read hit.rs"),
    );
    (
        parse_kotlin_externals(&kotlin),
        parse_rust_exports(&rust_source),
    )
}

#[test]
fn every_kotlin_external_has_a_matching_rust_export() {
    let (kotlin, rust) = sources();
    let kotlin_names: Vec<&String> = kotlin.keys().collect();
    let rust_names: Vec<&String> = rust.keys().collect();
    assert_eq!(
        kotlin_names, rust_names,
        "declared and exported JNI method sets differ"
    );
}

#[test]
fn layout_solver_accepts_one_json_document() {
    let (kotlin, rust) = sources();
    assert_eq!(
        kotlin["nativeSolveLayout"],
        [("input".into(), "String".into())]
    );
    assert_eq!(
        rust["nativeSolveLayout"],
        [("input".into(), "JString".into())]
    );
}

#[test]
fn native_load_song_signature_is_explicitly_pinned() {
    let (kotlin, rust) = sources();
    // (Kotlin parameter, Kotlin type, Rust parameter, Rust type). The trailing audio offset
    // was appended to both sides together; `justCollection` is named `collection_enabled` in
    // Rust and is listed explicitly instead of relying on a name convention.
    let expected = [
        ("dir", "String", "dir", "JString"),
        ("difficulty", "String", "difficulty", "JString"),
        ("playerSide", "Int", "player_side", "jint"),
        ("hiSpeed", "Float", "hi_speed", "jfloat"),
        ("recordsDir", "String", "records_dir", "JString"),
        (
            "justCollection",
            "Boolean",
            "collection_enabled",
            "jboolean",
        ),
        ("gaugeMode", "String", "gauge_mode", "JString"),
        (
            "opponentOpacityPercent",
            "Int",
            "opponent_opacity_percent",
            "jint",
        ),
        ("autoplay", "Boolean", "autoplay", "jboolean"),
        ("judgeAreaPercent", "Int", "judge_area_percent", "jint"),
        ("audioOffsetMs", "Int", "audio_offset_ms", "jint"),
        ("verticalFall", "Boolean", "vertical_fall", "jboolean"),
        (
            "infiniteJustReflec",
            "Boolean",
            "infinite_just_reflec",
            "jboolean",
        ),
        ("opponentLevel", "Int", "opponent_level", "jint"),
        (
            "opponentJustReflec",
            "Boolean",
            "opponent_just_reflec",
            "jboolean",
        ),
        ("modsJson", "String", "mods_json", "JString"),
    ];
    let kotlin_params = kotlin.get("nativeLoadSong").expect("Kotlin nativeLoadSong");
    let rust_params = rust.get("nativeLoadSong").expect("Rust nativeLoadSong");
    assert_eq!(kotlin_params.len(), 16, "Kotlin nativeLoadSong arity");
    assert_eq!(
        rust_params.len(),
        16,
        "Rust nativeLoadSong arity after env/this"
    );
    for (index, (k_name, k_type, r_name, r_type)) in expected.iter().enumerate() {
        assert_eq!(kotlin_params[index].0, *k_name, "Kotlin name at {index}");
        assert_eq!(kotlin_params[index].1, *k_type, "Kotlin type at {index}");
        assert_eq!(rust_params[index].0, *r_name, "Rust name at {index}");
        assert_eq!(rust_params[index].1, *r_type, "Rust type at {index}");
    }
    assert_eq!(kotlin_params[10].0, "audioOffsetMs");
    assert_eq!(rust_params[10].0, "audio_offset_ms");
    assert_eq!(kotlin_params[11].0, "verticalFall");
    assert_eq!(rust_params[11].0, "vertical_fall");
}

#[test]
fn gameplay_hud_uses_fixed_arrays_and_generation_scoped_sampling() {
    let (kotlin, rust) = sources();
    let kt = include_str!("../../../player/app/src/main/java/io/recollectbeat/player/RbPlayer.kt");
    let rs = include_str!("../src/jni_bridge.rs");
    for (name, args, kt_result, rs_result) in [
        (
            "nativePollHudFrame",
            vec![("words", "IntArray")],
            "Boolean",
            "jboolean",
        ),
        (
            "nativeHudGaugeInfo",
            vec![("role", "Int")],
            "String?",
            "JString",
        ),
        (
            "nativeSampleHudGauge",
            vec![
                ("role", "Int"),
                ("generation", "Long"),
                ("value", "Int"),
                ("out", "FloatArray"),
            ],
            "Int",
            "jint",
        ),
    ] {
        assert_eq!(kotlin[name].len(), args.len());
        assert_eq!(rust[name].len(), args.len());
        for (i, (param, ty)) in args.into_iter().enumerate() {
            assert_eq!(kotlin[name][i], (param.to_owned(), ty.to_owned()));
            assert_eq!(
                rust[name][i],
                (param.to_owned(), expected_rust_type(ty).to_owned())
            );
        }
        let kt_decl = kt.split_once(&format!("external fun {name}(")).unwrap().1;
        let rs_decl = rs
            .split_once(&format!("fn Java_io_recollectbeat_player_RbPlayer_{name}"))
            .unwrap()
            .1;
        assert_eq!(
            kt_decl
                .split_once(')')
                .unwrap()
                .1
                .lines()
                .next()
                .unwrap()
                .trim(),
            format!(": {kt_result}")
        );
        let result = rs_decl
            .split_once("->")
            .unwrap()
            .1
            .split_once('{')
            .unwrap()
            .0;
        assert_eq!(type_head(result), rs_result);
    }
    assert!(!kotlin.contains_key("nativeSetHideFieldHud"));
    assert!(!rust.contains_key("nativeSetHideFieldHud"));
}

#[test]
fn native_set_audio_offset_signature_is_explicitly_pinned() {
    let (kotlin, rust) = sources();
    let kotlin_params = kotlin
        .get("nativeSetAudioOffset")
        .expect("Kotlin nativeSetAudioOffset");
    let rust_params = rust
        .get("nativeSetAudioOffset")
        .expect("Rust nativeSetAudioOffset");
    assert_eq!(
        kotlin_params,
        &vec![("offsetMs".to_owned(), "Int".to_owned())],
        "Kotlin nativeSetAudioOffset"
    );
    assert_eq!(
        rust_params,
        &vec![("offset_ms".to_owned(), "jint".to_owned())],
        "Rust nativeSetAudioOffset"
    );
}

#[test]
fn native_performance_mode_and_stats_are_explicitly_pinned() {
    let (kotlin, rust) = sources();
    assert_eq!(
        kotlin
            .get("nativeSetPerformanceMode")
            .expect("Kotlin nativeSetPerformanceMode"),
        &vec![("mode".to_owned(), "Int".to_owned())],
        "Kotlin nativeSetPerformanceMode"
    );
    assert_eq!(
        rust.get("nativeSetPerformanceMode")
            .expect("Rust nativeSetPerformanceMode"),
        &vec![("mode".to_owned(), "jint".to_owned())],
        "Rust nativeSetPerformanceMode"
    );
    assert!(kotlin
        .get("nativePerformanceStats")
        .expect("Kotlin nativePerformanceStats")
        .is_empty());
    assert!(rust
        .get("nativePerformanceStats")
        .expect("Rust nativePerformanceStats")
        .is_empty());

    // 返回值不经参数表比对（parse 只记录参数），按声明文本钉住 Long ↔ jlong。
    let kt = include_str!("../../../player/app/src/main/java/io/recollectbeat/player/RbPlayer.kt");
    let kt_decl = kt
        .split_once("external fun nativePerformanceStats(")
        .unwrap()
        .1;
    assert_eq!(
        kt_decl
            .split_once(')')
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap()
            .trim(),
        ": Long"
    );
    let rs = include_str!("../src/jni_bridge.rs");
    let rs_decl = rs
        .split_once("fn Java_io_recollectbeat_player_RbPlayer_nativePerformanceStats")
        .unwrap()
        .1;
    let result = rs_decl
        .split_once("->")
        .unwrap()
        .1
        .split_once('{')
        .unwrap()
        .0;
    assert_eq!(type_head(result), "jlong");
}

#[test]
fn remaining_native_declarations_match_in_arity_and_types() {
    let (kotlin, rust) = sources();
    for (name, kotlin_params) in &kotlin {
        if matches!(name.as_str(), "nativeLoadSong" | "nativeSetAudioOffset") {
            continue;
        }
        let rust_params = rust
            .get(name)
            .unwrap_or_else(|| panic!("Rust export missing for {name}"));
        assert_eq!(
            rust_params.len(),
            kotlin_params.len(),
            "{name}: arity differs (Kotlin {kotlin_params:?}, Rust {rust_params:?})"
        );
        for (index, (_, kotlin_type)) in kotlin_params.iter().enumerate() {
            let expected = expected_rust_type(kotlin_type);
            assert_eq!(
                rust_params[index].1, expected,
                "{name}[{index}]: Kotlin {kotlin_type} expects Rust {expected}, got {:?}",
                rust_params[index]
            );
        }
    }
}
