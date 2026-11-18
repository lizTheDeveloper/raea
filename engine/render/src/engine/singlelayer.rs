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
pub(crate) struct Made(HashMap<CachedRenderPipelineId, CachedRenderPipelineId>);

pub(crate) fn prepass(groups: Res<Groups>, cache: Res<PipelineCache>, mut made: Local<Made>, mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>) {
    if groups.0.is_empty() {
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
        for (k, it) in phase.items.iter() {
            if !member.contains_key(k) {
                continue;
            }
            let id = match made.0.get(&it.pipeline) {
                Some(id) => *id,
                None => {
                    let Some(d) = cache.try_get_render_pipeline_descriptor(it.pipeline) else { continue };
                    let mut d = d.clone();
                    if let Some(ds) = d.depth_stencil.as_mut() {
                        ds.depth_write_enabled = Some(true);
                    }
                    if let Some(f) = d.fragment.as_mut() {
                        for t in f.targets.iter_mut().flatten() {
                            t.write_mask = ColorWrites::empty();
                        }
                    }
                    d.label = Some("single-layer depth".into());
                    let id = cache.queue_render_pipeline(d);
                    made.0.insert(it.pipeline, id);
                    id
                }
            };
            adds.push(Transparent3d { pipeline: id, batch_range: 0..1, extra_index: bevy::render::render_phase::PhaseItemExtraIndex::None, sorting_info: it.sorting_info, distance: it.distance, entity: it.entity, draw_function: it.draw_function, indexed: it.indexed });
        }
        // a transient item is keyed apart from its mesh's own (the placeholder render entity, the mesh's main entity)
        let mut pre: HashMap<K, (usize, usize)> = HashMap::default();
        for a in adds {
            let k = (Entity::PLACEHOLDER, a.entity.1);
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
        phase.items.sort_by(|k1, _, k2, _| rank[k1].cmp(&rank[k2]));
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
        .add_systems(bevy::render::Render, prepass.after(bevy::render::RenderSystems::PhaseSort).after(super::tsort::stable_transparent_order).before(bevy::render::RenderSystems::Prepare));
}
