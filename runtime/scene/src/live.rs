use super::*;

/// What live play hands a frame's 3D: its scene, and the colour clearing behind it.
#[derive(Clone, Copy)]
pub struct Shot<'a> {
    pub scene: &'a [Node3],
    pub clear: Option<&'a str>,
}

/// A live game's 3D (live.rs): its rows made frame by frame from that frame's own scene, as play computed it, instead
/// of from a scripted run stepped ahead (scene_program). Parts are matched across frames by the identity `tracks`
/// gives them (a name, else kind and shape counted in tree order), so a part keeps its row as a render's does. The
/// columns a render takes from a part's first frame (shape, surface, light colour, a model's file) are taken from the
/// frame it first shows here; the columns a render keys come from each frame. A part missing from a frame is hidden (a
/// light goes dark), as a render's `visible` column hides it. Each frame only what changed goes to the engine.
#[derive(Default, Clone)]
pub struct LiveScene {
    /// identity (as `tracks` keys it) -> row id
    pub(crate) ids: std::collections::HashMap<String, String>,
    /// per row id: its kind, its first values, what was last sent, whether its colour has changed (a render keys
    /// col_r/g/b on every frame once it does), and the frames it has been missing
    pub(crate) rows: std::collections::HashMap<String, LiveRow>,
    /// rows made per group (lights, meshes, models, panels, decals): the next one's number
    pub(crate) made: [usize; 5],
    pub(crate) cam: BTreeMap<String, V>,
    /// frame 0 was stepped when play opened (live.rs), and nothing since
    pub warm: bool,
    /// identity -> a panel's `src`, or an <Instances>' placements (its shared data-at), as the full path last made its row
    /// (the fast path leaves it a new one)
    pub(crate) panel_srcs: std::collections::HashMap<String, std::sync::Arc<str>>,
    /// what the lights' sets were made from when the full path last made them (light_sig): the fast path, which
    /// doesn't make them, goes the full way when it differs
    pub(crate) light_sig: String,
}

#[derive(Clone)]
pub(crate) struct LiveRow {
    pub(crate) kind: String,
    pub(crate) first: BTreeMap<String, V>,
    pub(crate) sent: BTreeMap<String, V>,
    pub(crate) recoloured: bool,
    pub(crate) missing: u32,
    /// seen this frame (frame_fast's mark)
    pub(crate) seen: bool,
}

/// A row missing this many frames is dropped from the engine (its entity, mesh and surface freed) and forgotten: a game
/// that spawns entities with fresh names (`rock-${id}`) would otherwise keep every one it ever made, hidden. Coming back
/// later, it's a new row with the same values, so nothing drawn changes.
pub(crate) const LIVE_FORGET: u32 = 240;

/// The kinds a live frame keys column by column (live_dynamic); every other kind is diffed whole.
pub(crate) const LIVE_GROUPS: [&str; 5] = ["light", "mesh", "model", "panel", "decal"];

/// A <Model animations>'s keyed columns (its clips' times and weights) and a <Model morphs>'s (its targets' weights).
pub(crate) const MIX_COLS: [(&str, &str); 4] = [("mix0_t", "mix0_w"), ("mix1_t", "mix1_w"), ("mix2_t", "mix2_w"), ("mix3_t", "mix3_w")];
/// Up to 64 nodes of a <Model graph> (the u64 of Bevy's AnimationMask caps its masked nodes at 64 too: model.rs):
/// each node's keyed weight and clip time. Only the nodes a graph has are columns, so a bigger cap costs nothing a frame.
pub(crate) const GRAPH_NODES: usize = 64;
pub(crate) const GRAPH_COLS: [[&str; 2]; GRAPH_NODES] = [["g0_w", "g0_t"], ["g1_w", "g1_t"], ["g2_w", "g2_t"], ["g3_w", "g3_t"], ["g4_w", "g4_t"], ["g5_w", "g5_t"], ["g6_w", "g6_t"], ["g7_w", "g7_t"], ["g8_w", "g8_t"], ["g9_w", "g9_t"], ["g10_w", "g10_t"], ["g11_w", "g11_t"], ["g12_w", "g12_t"], ["g13_w", "g13_t"], ["g14_w", "g14_t"], ["g15_w", "g15_t"], ["g16_w", "g16_t"], ["g17_w", "g17_t"], ["g18_w", "g18_t"], ["g19_w", "g19_t"], ["g20_w", "g20_t"], ["g21_w", "g21_t"], ["g22_w", "g22_t"], ["g23_w", "g23_t"], ["g24_w", "g24_t"], ["g25_w", "g25_t"], ["g26_w", "g26_t"], ["g27_w", "g27_t"], ["g28_w", "g28_t"], ["g29_w", "g29_t"], ["g30_w", "g30_t"], ["g31_w", "g31_t"], ["g32_w", "g32_t"], ["g33_w", "g33_t"], ["g34_w", "g34_t"], ["g35_w", "g35_t"], ["g36_w", "g36_t"], ["g37_w", "g37_t"], ["g38_w", "g38_t"], ["g39_w", "g39_t"], ["g40_w", "g40_t"], ["g41_w", "g41_t"], ["g42_w", "g42_t"], ["g43_w", "g43_t"], ["g44_w", "g44_t"], ["g45_w", "g45_t"], ["g46_w", "g46_t"], ["g47_w", "g47_t"], ["g48_w", "g48_t"], ["g49_w", "g49_t"], ["g50_w", "g50_t"], ["g51_w", "g51_t"], ["g52_w", "g52_t"], ["g53_w", "g53_t"], ["g54_w", "g54_t"], ["g55_w", "g55_t"], ["g56_w", "g56_t"], ["g57_w", "g57_t"], ["g58_w", "g58_t"], ["g59_w", "g59_t"], ["g60_w", "g60_t"], ["g61_w", "g61_t"], ["g62_w", "g62_t"], ["g63_w", "g63_t"]];
/// Up to 64 morph weights a model (Bevy takes 256; a MakeHuman face has 34 expression units).
pub(crate) const MORPH_COLS: [&str; 64] = ["morph0", "morph1", "morph2", "morph3", "morph4", "morph5", "morph6", "morph7", "morph8", "morph9", "morph10", "morph11", "morph12", "morph13", "morph14", "morph15", "morph16", "morph17", "morph18", "morph19", "morph20", "morph21", "morph22", "morph23", "morph24", "morph25", "morph26", "morph27", "morph28", "morph29", "morph30", "morph31", "morph32", "morph33", "morph34", "morph35", "morph36", "morph37", "morph38", "morph39", "morph40", "morph41", "morph42", "morph43", "morph44", "morph45", "morph46", "morph47", "morph48", "morph49", "morph50", "morph51", "morph52", "morph53", "morph54", "morph55", "morph56", "morph57", "morph58", "morph59", "morph60", "morph61", "morph62", "morph63"];

/// The columns a frame may change, per kind (what `rows_into` and `camera` key); everything else is the first frame's.
pub(crate) fn live_dynamic(kind: &str) -> &'static [&'static str] {
    match kind {
        "light" => &["lux", "lumens", "x", "y", "z", "dir_x", "dir_y", "dir_z", "rot_qx", "rot_qy", "rot_qz", "rot_qw", "inner", "outer", "frame_sets", "frame_set_i"],
        "mesh" => &["x", "y", "z", "q_x", "q_y", "q_z", "q_w", "scale_x", "scale_y", "scale_z", "visible", "shape", "col_r", "col_g", "col_b", "rough", "metal", "emissive_k", "opacity", "sh_r", "sh_g", "sh_b", "rim_k", "spec_k", "outline_w", "pass", "inst"],
        "model" => &["x", "y", "z", "q_x", "q_y", "q_z", "q_w", "scale_x", "scale_y", "scale_z", "visible", "anim_t", "mix0_t", "mix0_w", "mix1_t", "mix1_w", "mix2_t", "mix2_w", "mix3_t", "mix3_w", "morph0", "morph1", "morph2", "morph3", "morph4", "morph5", "morph6", "morph7", "morph8", "morph9", "morph10", "morph11", "morph12", "morph13", "morph14", "morph15", "morph16", "morph17", "morph18", "morph19", "morph20", "morph21", "morph22", "morph23", "morph24", "morph25", "morph26", "morph27", "morph28", "morph29", "morph30", "morph31", "morph32", "morph33", "morph34", "morph35", "morph36", "morph37", "morph38", "morph39", "morph40", "morph41", "morph42", "morph43", "morph44", "morph45", "morph46", "morph47", "morph48", "morph49", "morph50", "morph51", "morph52", "morph53", "morph54", "morph55", "morph56", "morph57", "morph58", "morph59", "morph60", "morph61", "morph62", "morph63", "g0_w", "g0_t", "g1_w", "g1_t", "g2_w", "g2_t", "g3_w", "g3_t", "g4_w", "g4_t", "g5_w", "g5_t", "g6_w", "g6_t", "g7_w", "g7_t", "g8_w", "g8_t", "g9_w", "g9_t", "g10_w", "g10_t", "g11_w", "g11_t", "g12_w", "g12_t", "g13_w", "g13_t", "g14_w", "g14_t", "g15_w", "g15_t", "g16_w", "g16_t", "g17_w", "g17_t", "g18_w", "g18_t", "g19_w", "g19_t", "g20_w", "g20_t", "g21_w", "g21_t", "g22_w", "g22_t", "g23_w", "g23_t", "g24_w", "g24_t", "g25_w", "g25_t", "g26_w", "g26_t", "g27_w", "g27_t", "g28_w", "g28_t", "g29_w", "g29_t", "g30_w", "g30_t", "g31_w", "g31_t", "g32_w", "g32_t", "g33_w", "g33_t", "g34_w", "g34_t", "g35_w", "g35_t", "g36_w", "g36_t", "g37_w", "g37_t", "g38_w", "g38_t", "g39_w", "g39_t", "g40_w", "g40_t", "g41_w", "g41_t", "g42_w", "g42_t", "g43_w", "g43_t", "g44_w", "g44_t", "g45_w", "g45_t", "g46_w", "g46_t", "g47_w", "g47_t", "g48_w", "g48_t", "g49_w", "g49_t", "g50_w", "g50_t", "g51_w", "g51_t", "g52_w", "g52_t", "g53_w", "g53_t", "g54_w", "g54_t", "g55_w", "g55_t", "g56_w", "g56_t", "g57_w", "g57_t", "g58_w", "g58_t", "g59_w", "g59_t", "g60_w", "g60_t", "g61_w", "g61_t", "g62_w", "g62_t", "g63_w", "g63_t", "look", "glitch_explode", "glitch_scramble", "glitch_jitter", "glitch_snap", "glitch_smear_x", "glitch_smear_y", "glitch_smear_z", "glitch_seed", "cloth_frame", "screen_power", "pass", "inst"],
        "panel" => &["x", "y", "z", "q_x", "q_y", "q_z", "q_w", "scale_x", "scale_y", "scale_z", "visible", "screen_power", "screen_bright", "pass", "sheet_frame", "sheet_cols", "sheet_rows", "src"],
        "decal" => &["x", "y", "z", "q_x", "q_y", "q_z", "q_w", "scale_x", "scale_y", "scale_z", "visible", "col_r", "col_g", "col_b", "opacity", "rough", "metal"],
        _ => &[],
    }
}

/// Whether a column that a frame's row once gave and no longer gives is taken away from the engine's row (V::unset), so the row reads
/// as a cold load's would, the column not given. The columns a frame changes and that have no rule of their own saying what absent means:
/// not the placement, `visible`, `opacity`, scale, colour and emissive ones (which send an explicit value), nor a panel's `src` (kept), nor `pass`, `inst` and the glitch columns (a spawn-time value the fast path never gives).
pub(crate) fn live_resettable(kind: &str, k: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match kind {
        "mesh" => matches!(k, "rough" | "metal" | "sh_r" | "sh_g" | "sh_b" | "rim_k" | "spec_k" | "outline_w"),
        "decal" => matches!(k, "rough" | "metal"),
        "panel" => matches!(k, "screen_power" | "screen_bright" | "sheet_frame" | "sheet_cols" | "sheet_rows"),
        "light" => matches!(k, "inner" | "outer"),
        "model" => {
            matches!(k, "anim_t" | "look" | "cloth_frame" | "screen_power")
                || k.strip_prefix("morph").is_some_and(digits)
                || k.strip_prefix("mix").and_then(|r| r.strip_suffix("_t").or_else(|| r.strip_suffix("_w"))).is_some_and(digits)
                || k.strip_prefix('g').and_then(|r| r.strip_suffix("_t").or_else(|| r.strip_suffix("_w"))).is_some_and(digits)
                // the posed nodes' names and the surfaces' and toon specs' values (a node{i}_* pose column is cleared with NaN below)
                || (node_column(k) && !is_node_key(k))
        }
        _ => false,
    }
}

/// A camera column a render keys when it changes (raea-runtime-look camera.rs), which a live frame sends when it does:
/// its place and look, lens, roll (up_*), view window, ambient, sky and environment, aberration, depth of field, motion
/// blur, the paint look and its parts' rotations (*_qx..qw). The rest is the first frame's, as a render's is.
pub(crate) fn cam_keyed(k: &str) -> bool {
    ["lens_", "mb_", "up_", "view_"].iter().any(|p| k.starts_with(p))
        || ["_qx", "_qy", "_qz", "_qw"].iter().any(|q| k.ends_with(q))
        || matches!(k, "x" | "y" | "z" | "look_x" | "look_y" | "look_z" | "fov" | "near" | "far" | "focus" | "ortho" | "ambient" | "amb_r" | "amb_g" | "amb_b" | "envmap_k" | "skybox_k" | "env_srcs" | "env_i" | "env_k" | "env_rot" | "sky_k" | "aberration" | "dof_aperture" | "paint_bands" | "paint_grain" | "paint_rag" | "paint_seed")
}

/// A model's posed-node column (models.rs node_columns): node{i}_x, _q_w, _s_z...; its surfaces' (sf{i}_*) and toon
/// specs' colours (tc{i}_col_*)
pub(crate) fn node_column(k: &str) -> bool {
    // node{i}, the name the i-th override is for: it follows the frame's own order of the nodes object, so it's keyed too
    if k.strip_prefix("node").is_some_and(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit())) {
        return true;
    }
    ["node", "sf", "tc"].iter().any(|p| k.strip_prefix(p).and_then(|r| r.split_once('_')).is_some_and(|(i, _)| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit())))
}

impl LiveScene {
    /// Start again (the engine was dropped: a new size).
    pub fn reset(&mut self) {
        *self = LiveScene::default();
    }

    /// A LiveScene whose new rows are numbered from `n` (`mesh{n}`, `model{n}`...): a live layer set into an engine that
    /// holds another Program's rows (`raea play --shots DIR --cast CAST.tsx`: live characters over a baked shot), clear
    /// of that Program's own ids, which count from 0.
    pub fn numbered_from(n: usize) -> LiveScene {
        LiveScene { made: [n; 5], ..Default::default() }
    }

    /// Every row this layer has set (kind, id): what to remove from the engine when the layer is replaced
    pub fn row_ids(&self) -> Vec<(String, String)> {
        self.rows.iter().map(|(id, r)| (r.kind.clone(), id.clone())).collect()
    }

    /// The frame's camera row, as a render's program holds it at this frame (camera.rs), its spawns into `p`: a frame
    /// without a camera holds the one before.
    pub(crate) fn camera_row(&self, all: &[Vec<Item>], clear: Option<&str>, p: &mut Program) -> BTreeMap<String, V> {
        let mut cam = BTreeMap::new();
        cam.insert("id".into(), V::S("cam".into()));
        // the holder's background as the clear colour; with none, Bevy's ClearColor resource (srgb 43, 44, 47 unless a
        // <BevyResource type="bevy_camera::clear_color::ClearColor"> sets it), not black (docs/control conventions C17)
        if let Some(bg) = clear.and_then(hex_of) {
            // and keyed frame by frame (bg_r..bg_a, sRGB), as a render keys a holder's background that changes: each
            // frame's own, where play held the first frame's (RR1: render = play)
            if let Some(c) = rgba_of(&bg) {
                for (k, name) in ["bg_r", "bg_g", "bg_b", "bg_a"].into_iter().enumerate() {
                    cam.insert(name.into(), V::N(r6(c[k])));
                }
            }
            cam.insert("bg".into(), V::s(bg));
        }
        camera(all, p, &mut cam);
        // its post-processing as a table, so a frame's sky, fog, grade or depth of field replaces the last whole
        // (as_table; depth of field's aperture and focus stay keyed columns, so a pull doesn't change the set)
        let set = frame_post(&all[0]);
        as_table(&mut cam, |k| set.contains_key(k));
        // an <Environment>'s panoramas: every one shown so far, as a render's row lists them all (#38)
        env_shown(self.cam.get("env_srcs"), &mut cam);
        if !all[0].iter().any(|i| i.kind == "camera") {
            // no camera this frame: a render holds the one before (filled)
            for k in ["x", "y", "z", "look_x", "look_y", "look_z", "fov", "focus"] {
                if let Some(v) = self.cam.get(k) {
                    cam.insert(k.into(), v.clone());
                }
            }
        }
        cam
    }

    /// What the camera row changes, of the columns a render keys (cam_keyed): the camera's tuple, or None.
    pub(crate) fn camera_diff(sent: &mut BTreeMap<String, V>, cam: &BTreeMap<String, V>) -> Option<raea_core_program::eval::Tup> {
        let mut vals = BTreeMap::new();
        // and each frame's post-processing table and page background (RR1: render = play), and its shot (RR2)
        let keyed = |k: &str| cam_keyed(k) || matches!(k, "frame_sets" | "frame_set_i" | "bg_r" | "bg_g" | "bg_b" | "bg_a" | "bg" | "shot");
        // the ambient and the shot back to 0 when the row stops holding them (no light; the first camera's shot again)
        for k in cam.keys().map(String::as_str).filter(|k| keyed(k)).chain(["ambient", "shot", "ortho"]).filter(|k| *k != "ortho" || std::env::var_os("RAEA_KEEP_ORTHO").is_none()) {
            // (lane a) `ortho` too: a perspective frame after an orthographic one gives no ortho column, and the live row keeps the last
            // one sent (rows merge), so the camera stayed orthographic and ignored the cut's fov (organism-engine f135/f405/f1080)
            let v = cam.get(k).cloned().or_else(|| (matches!(k, "ambient" | "shot" | "ortho") && sent.contains_key(k)).then_some(V::N(0.0)));
            if let Some(v) = v {
                if sent.get(k) != Some(&v) {
                    sent.insert(k.into(), v.clone());
                    vals.insert(k.to_string(), v);
                }
            }
        }
        // a lens or view column an earlier frame sent that this camera no longer gives: taken away (V::unset), so a cut to a camera
        // without a focus, view window or lens reads as the bake's (a cold row's) camera, not the last one's
        let stale: Vec<String> = sent.keys().filter(|k| (matches!(k.as_str(), "fov" | "focus" | "dof_aperture") || ["lens_", "mb_", "up_", "view_"].iter().any(|p| k.starts_with(p))) && !cam.contains_key(k.as_str())).cloned().collect();
        for k in stale {
            sent.remove(&k);
            vals.insert(k, V::unset());
        }
        (!vals.is_empty()).then(|| raea_core_program::eval::Tup { kind: "camera".into(), id: "cam".into(), vals })
    }

    /// The frame's rows as a render's program would hold them at this frame: the camera row and each part's full row,
    /// by identity, with the row ids this scene keeps.
    pub(crate) fn current(&mut self, f: Shot) -> (BTreeMap<String, V>, Vec<(String, String, BTreeMap<String, V>)>) {
        let all = vec![items_of(f.scene)];
        self.light_sig = light_sig(&all[0]);
        // the camera's own spawns (its fog, sky...) in the frame's program with the rest
        let mut p = Program::default();
        let cam = self.camera_row(&all, f.clear, &mut p);
        let tr = Tracks::of(&all);
        rows_into_of(&all, &tr, &mut p);
        for (key, src) in tr.panels.iter().filter_map(|(k, t)| Some((k, t[0].as_ref()?.props.get("src")?.as_str()?))) {
            self.panel_srcs.insert(key.clone(), src.into());
        }
        for (key, at) in tr.meshes.iter().chain(&tr.models).filter_map(|(k, t)| Some((k, t[0].as_ref()?.at.clone()?))) {
            self.panel_srcs.insert(key.clone(), at);
        }
        // each local row (this frame's tracks, numbered as rows_into numbers them) by its identity
        let mut local: std::collections::HashMap<String, &String> = std::collections::HashMap::new();
        for (li, (key, track)) in tr.lights.iter().enumerate() {
            let kind = track[0].as_ref().map(|i| i.kind).unwrap_or("directional");
            local.insert(if kind == "directional" { format!("sun{li}") } else { format!("{kind}{li}") }, key);
        }
        for (prefix, group) in [("mesh", &tr.meshes), ("model", &tr.models), ("plane", &tr.panels), ("decal", &tr.decals)] {
            for (k, (key, _)) in group.iter().enumerate() {
                local.insert(format!("{prefix}{k}"), key);
            }
        }
        let mut out = Vec::new();
        // the other kinds (bare entities, Bevy components and resources, fires, fog volumes, splats, plates...): by
        // the ids a render gives them, a component's target as the live rows name it (G15)
        let mut others: Vec<(String, BTreeMap<String, V>)> = Vec::new();
        let mut live_id: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for (kind, rows) in p.spawns {
            let group = match kind.as_str() {
                "light" => 0,
                "mesh" => 1,
                "model" => 2,
                "panel" => 3,
                "decal" => 4,
                "camera" => continue,
                _ => {
                    others.extend(rows.into_iter().map(|r| (kind.clone(), r)));
                    continue;
                }
            };
            for mut row in rows {
                let Some(V::S(lid)) = row.get("id").cloned() else { continue };
                let Some(key) = local.get(&*lid) else { continue };
                let id = match self.ids.get(key.as_str()) {
                    Some(id) => id.clone(),
                    None => {
                        let prefix: String = lid.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
                        let id = format!("{prefix}{}", self.made[group]);
                        self.made[group] += 1;
                        self.ids.insert((*key).clone(), id.clone());
                        id
                    }
                };
                live_id.insert(lid.to_string(), id.clone());
                row.insert("id".into(), V::s(id.clone()));
                // a light's colour, shadows and shafts as a table, so a frame's replaces the last whole (as_table)
                if kind == "light" {
                    as_table(&mut row, light_set_col);
                }
                out.push((kind.clone(), id, row));
            }
        }
        // a model's references to other models (attach_to, bone_rows: a <Character>'s skin follows its joints) name
        // this frame's local ids; they become this scene's ids, or a skin mounted after the first (a keyed <Character>,
        // person after person) follows rows that are someone else's, or none
        for (_, _, row) in out.iter_mut() {
            for k in ["attach_to", "bone_rows"] {
                if let Some(V::S(refs)) = row.get(k) {
                    let ids: Vec<&str> = refs.split(',').map(|r| live_id.get(r).map_or(r, String::as_str)).collect();
                    row.insert(k.into(), V::s(ids.join(",")));
                }
            }
        }
        // a target of a kind that keeps its render id (a sprite, a 2D shape) is that row's
        let kept: std::collections::HashSet<String> = others.iter().filter_map(|(_, r)| match r.get("id") { Some(V::S(i)) => Some(i.to_string()), _ => None }).collect();
        for (kind, mut row) in others {
            let Some(V::S(id)) = row.get("id").cloned() else { continue };
            let mut id = id.to_string();
            if let Some(V::S(t)) = row.get("target").cloned() {
                let t = t.to_string();
                let Some(to) = (if t.starts_with("ent") || t.starts_with("text") || t == "cam" || kept.contains(&t) { Some(t.clone()) } else { live_id.get(&t).cloned() }) else { continue };
                id = id.replacen(&t, &to, 1);
                row.insert("id".into(), V::s(id.clone()));
                row.insert("target".into(), V::s(to));
            }
            out.push((kind, id.to_string(), row));
        }
        (cam, out)
    }

    /// The program the live engine opens with: this frame's camera and parts (a render's rows at this frame).
    pub fn open(&mut self, f: Shot, w: u32, h: u32, fps: f64) -> Program {
        self.reset();
        let (cam, rows) = self.current(f);
        let mut p = Program { fps, width: w, height: h, frames: 1, ..Default::default() };
        self.cam = cam.clone();
        // the cameras after the first (two_passes' second pass), as this frame places them: they hold that place in play
        let more = camera(&[items_of(f.scene)], &mut Program::default(), &mut cam.clone());
        p.spawns.push(("camera".into(), std::iter::once(cam).chain(more).collect()));
        for (kind, id, row) in rows {
            let first = row.clone();
            self.rows.insert(id, LiveRow { kind: kind.clone(), first, sent: row.clone(), recoloured: false, missing: 0, seen: false });
            p.spawns.push((kind, vec![row]));
        }
        p
    }

    /// What this frame changes: the rows to set (a new part's whole row; for one seen before, only the columns whose
    /// values changed) and the rows to drop (missing LIVE_FORGET frames).
    pub fn frame(&mut self, f: Shot) -> (Vec<raea_core_program::eval::Tup>, Vec<(String, String)>) {
        // RAEA_LIVE3D_CHECK=1: each frame also diffed from a render's full rows on a copy, and the two must agree
        let check = std::env::var_os("RAEA_LIVE3D_CHECK").is_some();
        let before = check.then(|| self.clone());
        let fast = std::env::var("RAEA_LIVE3D_FAST").as_deref() != Ok("0");
        let (out, used_fast) = match fast.then(|| self.frame_fast(f)).flatten() {
            Some(out) => (out, true),
            None => {
                let (cam, rows) = self.current(f);
                (self.diff(cam, rows), false)
            }
        };
        if let (Some(mut slow), true) = (before, used_fast) {
            let (cam, rows) = slow.current(f);
            let want = slow.diff(cam, rows);
            assert!(want == out, "RAEA_LIVE3D_CHECK: fast rows {:?} != full rows {:?}", out, want);
            assert!(slow.cam == self.cam, "RAEA_LIVE3D_CHECK: camera {:?} != {:?}", self.cam, slow.cam);
            assert!(slow.rows.len() == self.rows.len(), "RAEA_LIVE3D_CHECK: {} rows kept, {} on the full path", self.rows.len(), slow.rows.len());
            for (id, r) in &slow.rows {
                assert!(self.rows.get(id).is_some_and(|m| m.sent == r.sent && m.recoloured == r.recoloured && m.missing == r.missing), "RAEA_LIVE3D_CHECK: row {id}");
            }
        }
        out
    }

    /// What this frame changes, from its camera row and parts' rows (`current`'s)
    pub(crate) fn diff(&mut self, cam: BTreeMap<String, V>, rows: Vec<(String, String, BTreeMap<String, V>)>) -> (Vec<raea_core_program::eval::Tup>, Vec<(String, String)>) {
        let mut out: Vec<raea_core_program::eval::Tup> = Vec::new();
        // the camera: whatever of it a render keys, and the ambient light (0 once there's none)
        out.extend(Self::camera_diff(&mut self.cam, &cam));
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (kind, id, row) in rows {
            seen.insert(id.clone());
            let Some(r) = self.rows.get_mut(&id) else {
                // first seen: its whole row, spawned with these values
                self.rows.insert(id.clone(), LiveRow { kind: kind.clone(), first: row.clone(), sent: row.clone(), recoloured: false, missing: 0, seen: false });
                out.push(raea_core_program::eval::Tup { kind, id, vals: row.into_iter().filter(|(k, _)| k != "id").collect() });
                continue;
            };
            r.missing = 0;
            let mut want: BTreeMap<String, V> = BTreeMap::new();
            if !LIVE_GROUPS.contains(&kind.as_str()) {
                // a kind the groups don't key column by column: every column it has, sent when it changes
                for (k, v) in row.iter().filter(|(k, _)| k.as_str() != "id") {
                    want.insert(k.clone(), v.clone());
                }
            }
            for k in live_dynamic(&kind) {
                if let Some(v) = row.get(*k) {
                    want.insert(k.to_string(), v.clone());
                }
            }
            // a model's posed nodes (<Model nodes>, node{i}_x.._s_z: a rig's IK, a foot planted) and its surfaces' values (sf{i}_*), which a render keys
            // every frame: sent when they change. They went at open only, so a live render held a batch's first pose
            if kind == "model" {
                for (k, v) in row.iter().filter(|(k, _)| node_column(k)) {
                    want.insert(k.clone(), v.clone());
                }
                // a node column an earlier frame sent that this one doesn't give (the nodes object's order or fields changed: node{i} is
                // another bone now): NaN, which means not given, so the old bone's pose isn't left on the new one
                for (k, v) in r.sent.iter() {
                    if is_node_key(k) && matches!(v, V::N(n) if !n.is_nan()) && !row.contains_key(k) {
                        want.insert(k.clone(), V::N(f64::NAN));
                    }
                }
            }
            if kind == "mesh" {
                // a colour other than its first: keyed from now on, as a render keys it once a part's colour changes
                if row.get("color") != r.first.get("color") {
                    r.recoloured = true;
                }
                if r.recoloured {
                    if let Some(V::S(c)) = row.get("color") {
                        let c = rgb(c);
                        for (k, name) in ["col_r", "col_g", "col_b"].iter().enumerate() {
                            want.insert(name.to_string(), V::N(c[k]));
                        }
                    }
                }
                // the emissive colour the frame it differs from what was sent (none is black), with its strength (0 once black:
                // #106, a video kept the first frame's); else the strength only where the sent colour glows (a render's column)
                let black = || V::S("#000000".into());
                let (em, was) = (row.get("emissive").cloned().unwrap_or_else(black), r.sent.get("emissive").cloned().unwrap_or_else(black));
                match em {
                    _ if em != was => drop((want.insert("emissive".into(), em), want.entry("emissive_k".into()).or_insert(V::N(0.0)))),
                    _ if em == black() => drop(want.remove("emissive_k")),
                    _ => drop(want.entry("emissive_k".into()).or_insert(V::N(1.0))),
                }
            }
            if matches!(kind.as_str(), "mesh" | "glyph") && r.sent.contains_key("opacity") {
                want.entry("opacity".into()).or_insert(V::N(1.0));
            }
            if (r.sent.contains_key("visible") || kind != "light") && !matches!(kind.as_str(), "component" | "resource") {
                want.entry("visible".into()).or_insert(V::N(1.0));
            }
            for k in ["scale_x", "scale_y", "scale_z"] {
                if r.sent.contains_key(k) {
                    want.entry(k.into()).or_insert(V::N(1.0));
                }
            }
            if kind == "light" {
                want.retain(|k, _| k != "visible");
            }
            // a column an earlier frame sent that this row no longer has: taken away (V::unset), as a cold row lacking it
            let gone_cols: Vec<String> = r.sent.keys().filter(|k| live_resettable(&kind, k) && !row.contains_key(k.as_str()) && !want.contains_key(k.as_str())).cloned().collect();
            let mut changed: BTreeMap<String, V> = want.into_iter().filter(|(k, v)| r.sent.get(k) != Some(v)).collect();
            for (k, v) in &changed {
                r.sent.insert(k.clone(), v.clone());
            }
            for k in gone_cols {
                r.sent.remove(&k);
                changed.insert(k, V::unset());
            }
            if !changed.is_empty() {
                out.push(raea_core_program::eval::Tup { kind, id, vals: changed });
            }
        }
        // missing this frame: hidden (a light dark); dropped once it's been gone long enough
        let mut gone = Vec::new();
        for (id, r) in self.rows.iter_mut() {
            if seen.contains(id) {
                continue;
            }
            r.missing += 1;
            if r.missing > LIVE_FORGET {
                gone.push((r.kind.clone(), id.clone()));
                continue;
            }
            let off: Vec<(&str, V)> = match r.kind.as_str() {
                "light" => vec![(if r.first.contains_key("lux") { "lux" } else { "lumens" }, V::N(0.0))],
                // a component or resource row stays as last set (its part's own visibility hides it)
                "component" | "resource" => vec![],
                _ => vec![("visible", V::N(0.0))],
            };
            let mut vals = BTreeMap::new();
            for (k, v) in off {
                if r.sent.get(k) != Some(&v) {
                    r.sent.insert(k.to_string(), v.clone());
                    vals.insert(k.to_string(), v);
                }
            }
            if !vals.is_empty() {
                out.push(raea_core_program::eval::Tup { kind: r.kind.clone(), id: id.clone(), vals });
            }
        }
        for (_, id) in &gone {
            self.rows.remove(id);
            self.ids.retain(|_, v| v != id);
            self.panel_srcs.retain(|k, _| self.ids.contains_key(k));
        }
        (out, gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn model(props: Value) -> Node3 {
        Node3 { kind: "Model".into(), props: std::sync::Arc::new(props.as_object().unwrap().clone()), shape: None, at: None, kids: Vec::new().into() }
    }

    fn person(who: &str) -> Vec<Node3> {
        vec![model(json!({"name": format!("{who}-head"), "src": format!("/media/{who}/joint.glb")})), model(json!({"name": format!("{who}-body"), "src": format!("/media/{who}/body.glb"), "bones": {"head": format!("{who}-head")}}))]
    }

    /// A keyed <Character> swapping people: the second person's skin follows its own joints by this scene's ids, not
    /// the first frame's local ids (which are the first person's rows: "joint head follows model0", 10-27).
    #[test]
    fn a_later_skin_follows_its_own_joints() {
        let mut ls = LiveScene::default();
        let a = person("a");
        ls.open(Shot { scene: &a, clear: None }, 64, 64, 30.0);
        let b = person("b");
        let (set, _) = ls.frame(Shot { scene: &b, clear: None });
        let id_of = |name: &str| set.iter().find(|t| t.vals.get("name") == Some(&V::S(name.into()))).map(|t| t.id.clone()).unwrap();
        let body = set.iter().find(|t| t.vals.get("name") == Some(&V::S("b-body".into()))).unwrap();
        assert_eq!(body.vals.get("bone_rows"), Some(&V::s(id_of("b-head"))));
    }

    /// A live layer's rows numbered clear of a baked Program's (mesh0.., model0..), its references following
    #[test]
    fn a_numbered_layer_keeps_clear_of_a_programs_ids() {
        let mut ls = LiveScene::numbered_from(1_000_000);
        let (set, _) = ls.frame(Shot { scene: &person("a"), clear: None });
        let models: Vec<&str> = set.iter().filter(|t| t.kind == "model").map(|t| t.id.as_str()).collect();
        assert_eq!(models.len(), 2);
        assert!(models.iter().all(|id| id.strip_prefix("model").and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n >= 1_000_000)), "{models:?}");
        let body = set.iter().find(|t| t.vals.get("name") == Some(&V::S("a-body".into()))).unwrap();
        let head = set.iter().find(|t| t.vals.get("name") == Some(&V::S("a-head".into()))).unwrap();
        assert_eq!(body.vals.get("bone_rows"), Some(&V::S(head.id.as_str().into())));
    }

    /// A glyph faded in (`reveal`: 0, 0.5, 1) is opaque once done, not left at its last fade (#38: bevy/text3d's tag).
    #[test]
    fn a_faded_glyph_is_opaque_once_done() {
        let text = |o: f64| vec![Node3 { kind: "RichText".into(), props: std::sync::Arc::new(json!({"spans": [{"t": "a"}], "glyphs": [{"at": 0, "span": 0, "ch": "a", "o": o}]}).as_object().unwrap().clone()), shape: None, at: None, kids: Vec::new().into() }];
        let mut ls = LiveScene::default();
        ls.open(Shot { scene: &text(0.5), clear: None }, 64, 64, 30.0);
        let (set, _) = ls.frame(Shot { scene: &text(1.0), clear: None });
        assert_eq!(set.iter().find(|t| t.kind == "glyph").and_then(|t| t.vals.get("opacity")), Some(&V::N(1.0)));
    }

    /// Every one of a graph's 64 nodes has its columns, named for its place, and a live frame may change each of them.
    #[test]
    fn a_graph_has_64_nodes_each_keyed() {
        for (i, [w, t]) in GRAPH_COLS.iter().enumerate() {
            assert_eq!((*w, *t), (format!("g{i}_w").as_str(), format!("g{i}_t").as_str()));
            assert!(live_dynamic("model").contains(w) && live_dynamic("model").contains(t), "node {i}'s columns aren't live");
        }
    }

    /// A 40-node <Model graph> (past the old 16): its last node's weight changed live reaches the engine as g39_w.
    #[test]
    fn a_40_node_graph_keys_its_last_node() {
        let graph = |w: f64| -> Vec<Node3> {
            let mut nodes = vec![json!({"kind": "blend", "parent": -1, "mask": [], "weight": 1, "time": 0})];
            nodes.extend((1..40).map(|i| json!({"kind": "clip", "clip": "idle", "parent": 0, "mask": [], "weight": if i == 39 { w } else { 1.0 }, "time": 0})));
            vec![model(json!({"name": "body", "src": "/media/a/body.glb", "graph": nodes}))]
        };
        let mut ls = LiveScene::default();
        ls.open(Shot { scene: &graph(1.0), clear: None }, 64, 64, 30.0);
        let (set, _) = ls.frame(Shot { scene: &graph(0.25), clear: None });
        let m = set.iter().find(|t| t.kind == "model").expect("the model's row");
        assert_eq!(m.vals.get("g39_w"), Some(&V::N(0.25)));
    }

    /// Two cameras cut between (<Camera3d is_active>): the camera row's shot is sent the frame it changes, and 0 when
    /// the first camera is back, so a live engine draws both frames as cuts (RR2, Engine::set_rows).
    #[test]
    fn a_cut_back_sends_the_first_shot() {
        let cams = |on: usize| -> Vec<Node3> { (0..2).map(|i| Node3 { kind: "PerspectiveCamera".into(), props: std::sync::Arc::new(json!({"position": [i, 1, 5], "active": i == on}).as_object().unwrap().clone()), shape: None, at: None, kids: Vec::new().into() }).collect() };
        let shot = |set: &[raea_core_program::eval::Tup]| set.iter().find(|t| t.kind == "camera").and_then(|t| t.vals.get("shot").cloned());
        let mut ls = LiveScene::default();
        ls.open(Shot { scene: &cams(0), clear: None }, 64, 64, 30.0);
        assert_eq!(shot(&ls.frame(Shot { scene: &cams(1), clear: None }).0), Some(V::N(1.0)));
        assert_eq!(shot(&ls.frame(Shot { scene: &cams(1), clear: None }).0), None);
        assert_eq!(shot(&ls.frame(Shot { scene: &cams(0), clear: None }).0), Some(V::N(0.0)));
    }
}

/// `node{i}_*` alone (not sf{i}_* or tc{i}_*, which node_column also matches and whose readers don't filter NaN).
fn is_node_key(k: &str) -> bool {
    k.strip_prefix("node").and_then(|r| r.split_once('_')).is_some_and(|(d, _)| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}
