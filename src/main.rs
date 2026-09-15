use avian3d::prelude::*;
use bevy::{
    camera::primitives::MeshAabb,
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    gltf::{Gltf, GltfMesh},
    math::bounding::{Aabb3d, BoundingVolume},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use bevy_framepace::*;
use std::time::Duration;

const FPS_CAP: f64 = 30.0;
const CHARACTER_MODEL_PATH: &str = "models/player.glb";

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            PhysicsPlugins::default(),
            FramepacePlugin,
            FrameTimeDiagnosticsPlugin::default(),
        ))
        .add_systems(
            Startup,
            (setup_framepace, setup_world, setup_ui, load_character_model),
        )
        .add_systems(
            Update,
            (
                spawn_characters.run_if(not(resource_exists::<CharacterAnimations>)),
                move_player,
                (handle_shove_animation_end, update_animation)
                    .chain()
                    .run_if(resource_exists::<CharacterAnimations>),
                update_fps_text,
            ),
        )
        .run();
}

fn setup_framepace(mut settings: ResMut<FramepaceSettings>) {
    settings.limiter = Limiter::from_framerate(FPS_CAP);
}

fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Floor
    commands.spawn((
        RigidBody::Static,
        Collider::cylinder(4.0, 0.1),
        Mesh3d(meshes.add(Cylinder::new(4.0, 0.1))),
        MeshMaterial3d(materials.add(Color::WHITE)),
    ));

    // Light
    commands.spawn((
        PointLight {
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(4.0, 8.0, 4.0),
    ));

    // Camera
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Transform::from_xyz(0.0, 4.5, 9.0).looking_at(Vec3::ZERO, Dir3::Y),
    ));
}

fn setup_ui(mut commands: Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: px(50.0),
            left: px(50.0),
            flex_direction: FlexDirection::Column,
            row_gap: px(5.0),
            ..default()
        })
        .with_children(|parent| {
            parent
                .spawn(Text::new("FPS: "))
                .with_child((TextSpan::default(), FPSText));

            parent.spawn(Text::new("Press W, A, S, or D to move"));
        });
}

#[derive(Component)]
struct FPSText;

#[derive(Component)]
struct MainCamera;

#[derive(Component)]
struct Character;

#[derive(Component)]
struct PlayerControlled;

#[derive(Component)]
struct MovementSpeed(f32);

#[derive(Component)]
struct RotationSpeed(f32);

#[derive(Component, PartialEq)]
enum MovementState {
    Tpose,
    Idle,
    Walk,
    Shove,
}

#[derive(Component)]
struct AnimationChild(Entity);

#[derive(Component)]
struct AnimationToPlay {
    graph_handle: Handle<AnimationGraph>,
    index: AnimationNodeIndex,
}

#[derive(Resource)]
struct CharacterGltf(Handle<Gltf>);

#[derive(Resource)]
struct CharacterAnimations {
    graph_handle: Handle<AnimationGraph>,
    tpose: AnimationNodeIndex,
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    shove: AnimationNodeIndex,
}

fn load_character_model(mut commands: Commands, asset_server: Res<AssetServer>) {
    // Start loading character model and get a glTF handle which we can keep in a CharacterGltf and insert into Bevy as a resource.
    commands.insert_resource(CharacterGltf(asset_server.load(CHARACTER_MODEL_PATH)));
}

fn spawn_characters(
    mut commands: Commands,
    character_gltf: Res<CharacterGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    meshes: Res<Assets<Mesh>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    // Check if character model and it's depenencies are loaded, if not then leave this function here.
    if !asset_server.is_loaded_with_dependencies(&character_gltf.0) {
        return;
    }

    // Reach into Bevy's list of loaded glTFs and grab our character model.
    let gltf = gltfs
        .get(&character_gltf.0)
        .expect("loaded glTF should be in the Gltf assets collection");

    // Get an animation graph and the indicies of our animations.
    let (graph, indicies) = AnimationGraph::from_clips([
        gltf.named_animations["t-pose"].clone(),
        gltf.named_animations["idle"].clone(),
        gltf.named_animations["walk"].clone(),
        gltf.named_animations["shove"].clone(),
    ]);

    // Add the animation graph to Bevy and get an animation graph handle.
    let graph_handle = graphs.add(graph);

    // Create a CharacterAnimations Resource to hold the animation graph handle and animation indicies
    // so we can easily access going forward.
    let animations = CharacterAnimations {
        graph_handle: graph_handle.clone(),
        tpose: indicies[0],
        idle: indicies[1],
        walk: indicies[2],
        shove: indicies[3],
    };

    // Where to spawn each character. True is player character (player controlled).
    let spawn_positions = [
        (Vec3::new(0.0, 0.05, 0.0), true),
        (Vec3::new(2.0, 0.05, -2.0), false),
        (Vec3::new(-2.0, 0.05, -2.0), false),
    ];

    // For each character...
    for (position, controlled) in spawn_positions {
        // Get our model scene (mesh and material).
        let mesh_scene = WorldAssetRoot(
            gltf.default_scene
                .clone()
                .expect("a default scene exists in this file"),
        );

        // Create a new AnimationToPlay component which contains the animation graph handle and the animation we
        // want to play first.
        let animation_to_play = AnimationToPlay {
            graph_handle: graph_handle.clone(),
            index: animations.tpose,
        };

        // Get the axis-aligned bounding box for our model so we can make a collider.
        let aabb = get_glft_aabb(gltf, &gltf_meshes, &meshes)
            .expect("character mesh should have geometry");

        // Work out collider dimensions and Y offset.
        let collider_x = aabb.max.x - aabb.min.x; // width
        let collider_y = aabb.max.y - aabb.min.y; // height
        let collider_z = aabb.max.z - aabb.min.z; // depth
        let collider_radius = collider_x.min(collider_z);
        let collider_center_offset_y = (aabb.min.y + aabb.max.y) / 2.0;

        // Spawn a new entity (character component, rigid body, rotation lock, movement & postion info, animation & model).
        let mut parent_entity = commands.spawn((
            Character,
            RigidBody::Dynamic,
            LockedAxes::ROTATION_LOCKED,
            MovementSpeed(1.0),
            RotationSpeed(10.0),
            MovementState::Idle,
            Transform::from_translation(position),
            animation_to_play,
            mesh_scene,
        ));

        // Spawn the collider as a child entity offset to match the mesh's true vertical center.
        parent_entity.with_children(|parent| {
            let mut child_entity = parent.spawn((
                Collider::cylinder(collider_radius, collider_y),
                Transform::from_xyz(0.0, collider_center_offset_y, 0.0),
                CollisionEventsEnabled,
            ));

            // If this character is not player controlled then add a collision observer for shove
            // animation.
            if !controlled {
                child_entity.observe(on_character_shoved);
            }
        });

        // Get entity ID.
        let entity = parent_entity.id();

        // If this character is player controlled then insert the PlayerControlled component
        if controlled {
            commands.entity(entity).insert(PlayerControlled);
        }

        // Add an observer which triggers start_animation_when_ready when loading and spawning is complete.
        commands.entity(entity).observe(start_animation_when_ready);
    }

    // Add animations to Bevy as a resource.
    // This will also stop this whole function from running again. See call in update which checks
    // if this resouce exists.
    commands.insert_resource(animations);

    // Remove the PlayerGlft resource as no longer needed.
    commands.remove_resource::<CharacterGltf>();
}

fn start_animation_when_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    animations_to_play: Query<&AnimationToPlay>,
    mut animation_players: Query<&mut AnimationPlayer>,
) {
    // Query to see if there's an animation_to_play component on our spawned entity.
    if let Ok(animation_to_play) = animations_to_play.get(ready.entity) {
        // Query for all children belonging to our spawned entity.
        for child in children.iter_descendants(ready.entity) {
            // Query to see if there's an animation player on child.
            if let Ok(mut animation_player) = animation_players.get_mut(child) {
                // Attach a clone of the animation graph handle (stored in animation_to_play) directly to the child.
                commands
                    .entity(child)
                    .insert(AnimationGraphHandle(animation_to_play.graph_handle.clone()));

                // Create new tranitions player for smooth transitions between animations.
                let mut transitions = AnimationTransitions::new();

                // Play our animation.
                transitions
                    .play(
                        &mut animation_player,
                        animation_to_play.index,
                        Duration::from_millis(250),
                    )
                    .repeat();

                // Add transitions as a component to this child in case we need to access later.
                commands.entity(child).insert(transitions);

                // Link the child entity as an AnimationChild to the main spawned entity so we can easily access the animation elsewhere.
                commands.entity(ready.entity).insert(AnimationChild(child));
            }
        }
    }
}

fn move_player(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut query: Query<
        (
            &mut Transform,
            &MovementSpeed,
            &RotationSpeed,
            &mut MovementState,
        ),
        With<PlayerControlled>,
    >,
    time: Res<Time>,
) {
    let mut direction = Vec3::ZERO;

    if keyboard_input.pressed(KeyCode::KeyW) {
        direction.z -= 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyA) {
        direction.x -= 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyS) {
        direction.z += 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyD) {
        direction.x += 1.0;
    }

    let Ok((mut transform, movement_speed, rotation_speed, mut movement_state)) =
        query.single_mut()
    else {
        return;
    };

    if direction != Vec3::ZERO {
        let direction = direction.normalize();

        transform.translation += direction * movement_speed.0 * time.delta_secs();

        let target_rotation = Transform::default()
            .looking_to(-direction, Dir3::Y)
            .rotation;

        transform.rotation = transform
            .rotation
            .slerp(target_rotation, rotation_speed.0 * time.delta_secs());

        if *movement_state != MovementState::Walk {
            *movement_state = MovementState::Walk;
        }
    } else {
        if *movement_state != MovementState::Idle {
            *movement_state = MovementState::Idle;
        }
    }
}

fn on_character_shoved(
    event: On<CollisionStart>,
    player: Query<(), With<PlayerControlled>>,
    mut movement_states: Query<&mut MovementState>,
) {
    let (Some(body1), Some(body2)) = (event.body1, event.body2) else {
        return;
    };

    if player.contains(body2)
        && let Ok(mut movement_state) = movement_states.get_mut(body1)
    {
        *movement_state = MovementState::Shove;
    }
}

#[allow(clippy::type_complexity)]
fn update_animation(
    animations: Res<CharacterAnimations>,
    query: Query<(&MovementState, &AnimationChild), (With<Character>, Changed<MovementState>)>,
    mut animation_query: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    for (movement_state, animation_child) in &query {
        let index = match movement_state {
            MovementState::Tpose => animations.tpose,
            MovementState::Idle => animations.idle,
            MovementState::Walk => animations.walk,
            MovementState::Shove => animations.shove,
        };

        if let Ok((mut animation_player, mut transitions)) =
            animation_query.get_mut(animation_child.0)
        {
            let active_animation =
                transitions.play(&mut animation_player, index, Duration::from_millis(250));

            if *movement_state != MovementState::Shove {
                active_animation.repeat();
            }
        }
    }
}

fn handle_shove_animation_end(
    mut query: Query<(&mut MovementState, &AnimationChild), With<Character>>,
    animation_players: Query<&AnimationPlayer>,
) {
    for (mut movement_state, animation_child) in &mut query {
        if *movement_state != MovementState::Shove {
            continue;
        }

        if let Ok(animation_player) = animation_players.get(animation_child.0)
            && animation_player.all_finished()
        {
            *movement_state = MovementState::Idle;
        }
    }
}

fn get_glft_aabb(
    gltf: &Gltf,
    gltf_meshes: &Assets<GltfMesh>,
    meshes: &Assets<Mesh>,
) -> Option<Aabb3d> {
    let mut combined: Option<Aabb3d> = None;

    for mesh_handle in &gltf.meshes {
        let Some(gltf_mesh) = gltf_meshes.get(mesh_handle) else {
            continue;
        };
        for primitive in &gltf_mesh.primitives {
            let Some(mesh) = meshes.get(&primitive.mesh) else {
                continue;
            };
            let Some(aabb) = mesh.compute_aabb() else {
                continue;
            };
            let aabb3d: Aabb3d = aabb.into();

            combined = Some(match combined {
                Some(existing) => existing.merge(&aabb3d),
                None => aabb3d,
            });
        }
    }

    combined
}

fn update_fps_text(spans: Query<&mut TextSpan, With<FPSText>>, diagnostics: Res<DiagnosticsStore>) {
    for mut span in spans {
        if let Some(fps) = diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS)
            && let Some(value) = fps.smoothed()
        {
            **span = format!("{:.0}", value);
        }
    }
}
