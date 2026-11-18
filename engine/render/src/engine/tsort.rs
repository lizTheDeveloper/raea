//! Transparent draws in one order whatever came before: Bevy sorts each view's Transparent3d phase by distance alone,
//! with a stable sort over a phase it keeps from frame to frame, so items at the same distance (layered lace rings,
//! engraved letters over their plate, glass plates sharing a centre) kept whatever order they were inserted in, which
//! changed as parts went in and out of view (Ch1 v7.7's lace: whole rings swapping light and dark about 10 times a
//! second) and with where a batch began. Here, after Bevy's sort: distance, then a key fixed per entity (its Name's hash,
//! else its row's, else the entity), so a tie is broken the same way on every frame. (Distances are compared exactly:
//! rounding them made parts a hair apart swap at every rounding boundary, tools/checks/transparent-ties.)
//! RAEA_TRANSPARENT_SORT=bevy keeps Bevy's.

use super::*;
use bevy::core_pipeline::core_3d::Transparent3d;
use bevy::render::render_phase::ViewSortedRenderPhases;
use bevy::render::sync_world::MainEntity;

/// Each mesh entity's tie-break key, by main-world entity (render world).
#[derive(Resource, Default)]
pub(crate) struct TieKeys(bevy::platform::collections::HashMap<MainEntity, u64>);

/// Each mesh's world-space AABB centre THIS frame, by main-world entity (render world). Bevy 0.20 keeps a queued Transparent3d
/// item across frames with the `mesh_center` it had when it was queued, and re-queues only when the entity or its material
/// changes, so a part that moved since (the organism walks) is sorted at a stale point and the order depends on seek history
/// (warm f405 != cold f405: frost-{i} against facet-{i}). Every frame the sort below re-derives the centre from the current
/// GlobalTransform, so draw order is a function of the frame alone.
#[derive(Resource, Default)]
pub(crate) struct Centers(bevy::platform::collections::HashMap<MainEntity, Vec3>);

pub(crate) fn extract_centers(mut centers: ResMut<Centers>, q: bevy::render::Extract<Query<(Entity, &GlobalTransform, Option<&bevy::camera::primitives::Aabb>), With<Mesh3d>>>) {
    centers.0.clear();
    for (e, g, aabb) in &q {
        let c = aabb.map(|a| Vec3::from(a.center)).unwrap_or(Vec3::ZERO);
        centers.0.insert(MainEntity::from(e), g.transform_point(c));
    }
}

fn hash(s: &str) -> u64 {
    // FNV-1a: the same on every run and machine
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Keys for meshes new or renamed this frame.
#[allow(clippy::type_complexity)]
pub(crate) fn extract_tie_keys(mut keys: ResMut<TieKeys>, q: bevy::render::Extract<Query<(Entity, Option<&Name>, Option<&raea_sys_frame::store::RowKey>), (With<Mesh3d>, Or<(Added<Mesh3d>, Changed<Name>)>)>>) {
    for (e, name, row) in &q {
        let k = match (name, row) {
            (Some(n), _) => hash(n.as_str()),
            (None, Some(r)) => hash(&format!("{}/{}", r.kind, r.id)),
            (None, None) => e.to_bits(),
        };
        keys.0.insert(MainEntity::from(e), k);
    }
}

pub(crate) fn stable_transparent_order(keys: Res<TieKeys>, centers: Res<Centers>, views: Query<&bevy::render::view::ExtractedView>, mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>) {
    for (view_key, phase) in phases.iter_mut() {
        if let Some(view) = views.iter().find(|v| v.retained_view_entity == *view_key) {
            let rf = view.rangefinder3d();
            for item in phase.items.values_mut() {
                if let (bevy::core_pipeline::core_3d::TransparentSortingInfo3d::Sorted { mesh_center, .. }, Some(c)) = (&mut item.sorting_info, centers.0.get(&item.entity.1)) {
                    *mesh_center = *c;
                }
                item.distance = item.sorting_info.sort_distance(&rf);
            }
        }
        phase.items.sort_by(|_, a, _, b| {
            a.distance.total_cmp(&b.distance)
                .then_with(|| keys.0.get(&a.entity.1).copied().unwrap_or(0).cmp(&keys.0.get(&b.entity.1).copied().unwrap_or(0)))
                .then_with(|| a.entity.1.id().to_bits().cmp(&b.entity.1.id().to_bits()))
        });
    }
}

/// On the engine's render app (unless RAEA_TRANSPARENT_SORT=bevy).
pub(crate) fn install(app: &mut App) {
    if std::env::var("RAEA_TRANSPARENT_SORT").as_deref() == Ok("bevy") {
        return;
    }
    app.sub_app_mut(bevy::render::RenderApp)
        .init_resource::<TieKeys>()
        .init_resource::<Centers>()
        .add_systems(bevy::render::ExtractSchedule, (extract_tie_keys, extract_centers))
        .add_systems(bevy::render::Render, stable_transparent_order.after(bevy::render::RenderSystems::PhaseSort).before(bevy::render::RenderSystems::Prepare));
}
