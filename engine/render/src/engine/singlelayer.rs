//! Single-layer see-through bodies (a ghost): Blend never writes depth, so a see-through body drew its own back faces, limbs
//! and the face card's eyes through itself. A mesh whose Look is flagged single-layer (fx/look.ts: slot f.w = 2, read by
//! `ShaderExt::single_layer`) is marked `SingleLayer` in the main world; the meshes of one body (the topmost ancestor they
//! share, `group_of`) are one group. In the Transparent3d phase, after the distance sort, each group's members are drawn
//! twice, back to back, in the position of the group's first member: first depth-only (the member's own pipeline with colour
//! writes off and depth writes on, so the same vertex stage: skin, morphs; tested against the opaque depth, so a wall still
//! hides it), then their ordinary Blend items, whose depth test (GreaterEqual) only the nearest surface of the group passes.
//! Frame-pure: the prepass items are transient, remade each frame from the flag alone. RAEA_SINGLE_LAYER=off disables.

use super::*;
use bevy::core_pipeline::core_3d::Transparent3d;
use bevy::ecs::hierarchy::ChildOf;
use bevy::pbr::MeshMaterial3d;
use bevy::platform::collections::HashMap;
use bevy::render::render_phase::ViewSortedRenderPhases;
use bevy::render::render_resource::{CachedRenderPipelineId, ColorWrites, PipelineCache};
use bevy::render::sync_world::MainEntity;
use raea_sys_shader::ShadedMaterial;

/// On a mesh whose Look asks for one layer.
#[derive(Component)]
pub(crate) struct SingleLayer;

pub(crate) fn mark(
    mats: Res<Assets<ShadedMaterial>>,
    q: Query<(Entity, &MeshMaterial3d<ShadedMaterial>, Has<SingleLayer>), Changed<MeshMaterial3d<ShadedMaterial>>>,
    mut commands: Commands,
) {
    for (e, m, has) in &q {
        let on = mats.get(&m.0).is_some_and(|m| m.extension.single_layer());
        if std::env::var("RAEA_SINGLE_DEBUG").is_ok() {
            eprintln!("single-layer mark {e:?}: material {} on {on}", mats.get(&m.0).is_some());
        }
        if on && !has {
            commands.entity(e).insert(SingleLayer);
        } else if !on && has {
            commands.entity(e).remove::<SingleLayer>();
        }
    }
}

/// Group of each flagged mesh, by main entity (render world), remade each frame.
#[derive(Resource, Default)]
pub(crate) struct Groups(HashMap<MainEntity, Entity>);

fn group_of(e: Entity, parents: &Query<&ChildOf>) -> Entity {
    let mut g = e;
    while let Ok(p) = parents.get(g) {
        g = p.parent();
    }
    g
}

pub(crate) fn extract_groups(mut groups: ResMut<Groups>, q: bevy::render::Extract<Query<Entity, With<SingleLayer>>>, parents: bevy::render::Extract<Query<&ChildOf>>) {
    groups.0.clear();
    for e in &q {
        groups.0.insert(MainEntity::from(e), group_of(e, &parents));
    }
}

#[derive(Default)]
pub(crate) struct Made(HashMap<CachedRenderPipelineId, (CachedRenderPipelineId, CachedRenderPipelineId)>);

pub(crate) fn prepass(groups: Res<Groups>, cache: Res<PipelineCache>, mut made: Local<Made>, mut was: Local<bool>, mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>) {
    let active = !groups.0.is_empty();
    if !active && !*was {
        return;
    }
    // Bevy draws a batch from its first item and steps over the rest by the first's batch_range length, so a stale range on an item
    // that is no longer first (the order changes here) would step the phase off its items: every range starts empty each frame
    for phase in phases.values_mut() {
        for it in phase.items.values_mut() {
            it.batch_range = 0..0;
        }
    }
    *was = active;
    if !active {
        return;
    }
    for phase in phases.values_mut() {
        type K = (Entity, MainEntity);
        // the flagged items in sorted order, by group; the group's first position
        let mut first: HashMap<Entity, usize> = HashMap::default();
        let mut member: HashMap<K, (usize, usize)> = HashMap::default();
        for (i, (k, it)) in phase.items.iter().enumerate() {
            if let Some(g) = groups.0.get(&it.entity.1) {
                let p = *first.entry(*g).or_insert(i);
                member.insert(*k, (p, i));
            }
        }
        if member.is_empty() {
            continue;
        }
        let mut adds = vec![];
        for (k, it) in phase.items.iter_mut() {
            if !member.contains_key(k) {
                continue;
            }
            // (depth-only id, colour id): both test GreaterEqual (reverse Z), so the colour draw passes where the depth draw wrote
            let (pre, col) = match made.0.get(&it.pipeline) {
                Some(v) => *v,
                None => {
                    let Some(d) = cache.try_get_render_pipeline_descriptor(it.pipeline) else { continue };
                    let mut d = d.clone();
                    if let Some(ds) = d.depth_stencil.as_mut() {
                        ds.depth_compare = Some(bevy::render::render_resource::CompareFunction::GreaterEqual);
                        ds.depth_write_enabled = Some(false);
                    }
                    let mut dp = d.clone();
                    if let Some(ds) = dp.depth_stencil.as_mut() {
                        ds.depth_write_enabled = Some(true);
                        // pushed back a hair (reverse Z: smaller is farther), so the same surface's colour draw, a different pipeline
                        // whose depth need not match to the last bit, passes GreaterEqual against it
                        if !sl("nobias") {
                            ds.bias.constant = std::env::var("SL_BC").ok().and_then(|v| v.parse().ok()).unwrap_or(-8);
                            ds.bias.slope_scale = std::env::var("SL_BS").ok().and_then(|v| v.parse().ok()).unwrap_or(-1.0);
                        }
                    }
                    if let Some(f) = dp.fragment.as_mut() {
                        for t in f.targets.iter_mut().flatten() {
                            if !sl("precolor") {
                                t.write_mask = ColorWrites::empty();
                            }
                        }
                    }
                    dp.label = Some("single-layer depth".into());
                    if std::env::var("RAEA_SINGLE_DEBUG").is_ok() {
                        eprintln!("single-layer pipeline {:?}: compare {:?} write {:?} members {}", it.pipeline, cache.try_get_render_pipeline_descriptor(it.pipeline).and_then(|d| d.depth_stencil.as_ref().map(|x| (x.depth_compare, x.depth_write_enabled))), (), member.len());
                    }
                    let v = (cache.queue_render_pipeline(dp), cache.queue_render_pipeline(d));
                    made.0.insert(it.pipeline, v);
                    made.0.insert(v.1, v);
                    v
                }
            };
            if !sl("keepcol") {
                it.pipeline = col;
            }
            if sl("nopre") {
                continue;
            }
            adds.push(Transparent3d { pipeline: if sl("dup") { col } else { pre }, batch_range: 0..0, extra_index: bevy::render::render_phase::PhaseItemExtraIndex::None, sorting_info: it.sorting_info, distance: it.distance, entity: it.entity, draw_function: it.draw_function, indexed: it.indexed });
        }
        // a transient item is keyed apart from its mesh's own (the placeholder render entity, the mesh's main entity)
        let mut pre: HashMap<K, (usize, usize)> = HashMap::default();
        for a in adds {
            // (raea's own items are all keyed (PLACEHOLDER, main entity): this key must differ from the mesh's own)
            let k = (a.entity.1.id(), MainEntity::from(Entity::PLACEHOLDER));
            pre.insert(k, member[&(a.entity.0, a.entity.1)]);
            phase.items.insert(k, a);
            phase.transient_items.push(k);
        }
        // rank: (position, 0 = depth then 1 = colour, sorted index); an item outside every group keeps its place
        let rank: HashMap<K, (usize, u8, usize)> = phase.items.keys().enumerate().map(|(i, k)| (*k, match (pre.get(k), member.get(k)) {
            (Some((p, j)), _) => (*p, 0u8, *j),
            (_, Some((p, j))) => (*p, 1u8, *j),
            _ => (i, 0u8, i),
        })).collect();
        if !sl("norank") {
            phase.items.sort_by(|k1, _, k2, _| rank[k1].cmp(&rank[k2]));
        }
    }
}

/// RAEA_SINGLE_LAYER=a,b,c: experiment switches (nobias, precolor, keepcol, nopre)
fn sl(k: &str) -> bool {
    std::env::var("RAEA_SINGLE_LAYER").is_ok_and(|v| v.split(',').any(|x| x == k))
}

pub(crate) fn dump(groups: Res<Groups>, mut n: Local<u32>, phases: Res<ViewSortedRenderPhases<Transparent3d>>) {
    if groups.0.is_empty() || *n > 1 {
        return;
    }
    *n += 1;
    for phase in phases.values() {
        eprintln!("SL dump: {} items, {} transient", phase.items.len(), phase.transient_items.len());
        for (i, (k, it)) in phase.items.iter().enumerate() {
            eprintln!("SL  {i} key {:?} main {:?} pipe {} range {:?} extra {:?} dist {:.3} grouped {}", k.0, it.entity.1, it.pipeline.id(), it.batch_range, it.extra_index, it.distance, groups.0.contains_key(&it.entity.1));
        }
    }
}

pub(crate) fn install(app: &mut App) {
    if std::env::var("RAEA_SINGLE_LAYER").as_deref() == Ok("off") {
        return;
    }
    app.add_systems(Update, mark);
    app.sub_app_mut(bevy::render::RenderApp)
        .init_resource::<Groups>()
        .add_systems(bevy::render::ExtractSchedule, extract_groups)
        .add_systems(bevy::render::Render, dump.after(bevy::render::RenderSystems::PrepareResources).before(bevy::render::RenderSystems::Render))
        .add_systems(bevy::render::Render, prepass.after(bevy::render::RenderSystems::PhaseSort).after(super::tsort::stable_transparent_order).before(bevy::render::RenderSystems::Prepare));
}
