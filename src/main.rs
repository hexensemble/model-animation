use bevy::{prelude::*, world_serialization::WorldInstanceReady};
use std::time::Duration;

const PLAYER_MODEL_PATH: &str = "models/untitled.glb";

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_systems(Startup, (setup_world, start_loading_player))
        .add_systems(
            Update,
            (
                spawn_player_when_gltf_ready.run_if(not(resource_exists::<PlayerAnimations>)),
                handle_animation_input,
            ),
        )
        .run();
}

#[derive(Component)]
struct MainCamera;

fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Floor
    commands.spawn((
        //RigidBody::Static,
        //Collider::cylinder(4.0, 0.1),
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
        Transform::from_xyz(-2.5, 4.5, 9.0).looking_at(Vec3::ZERO, Dir3::Y),
    ));
}

#[derive(Resource)]
struct PlayerGltf(Handle<Gltf>);

#[derive(Resource)]
struct PlayerAnimations {
    graph_handle: Handle<AnimationGraph>,
    tpose: AnimationNodeIndex,
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
}

#[derive(Component)]
struct AnimationToPlay {
    graph_handle: Handle<AnimationGraph>,
    index: AnimationNodeIndex,
}

fn start_loading_player(mut commands: Commands, asset_server: Res<AssetServer>) {
    // Start loading the player model and get a glTF handle which we can keep in a PlayerGltf and insert into Bevy as a resource.
    commands.insert_resource(PlayerGltf(asset_server.load(PLAYER_MODEL_PATH)));
}

fn spawn_player_when_gltf_ready(
    mut commands: Commands,
    player_gltf: Res<PlayerGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    // Check if the player model and it's depenencies are loaded, if not then leave this function here.
    if !asset_server.is_loaded_with_dependencies(&player_gltf.0) {
        return;
    }

    // Reach into Bevy's list of loaded glTFs and grab our player model.
    let gltf = gltfs
        .get(&player_gltf.0)
        .expect("loaded glTF should be in the Gltf assets collection");

    // Get an animation graph and the indicies of our animations.
    let (graph, indicies) = AnimationGraph::from_clips([
        gltf.named_animations["T-pose"].clone(),
        gltf.named_animations["Idle"].clone(),
        gltf.named_animations["Walk"].clone(),
    ]);

    // Add the animation graph to Bevy and get an animation graph handle.
    let graph_handle = graphs.add(graph);

    // Create a PlayerAnimations Resource to hold the animation graph handle and animation indicies
    // so we can easily access going forward.
    let animations = PlayerAnimations {
        graph_handle: graph_handle.clone(),
        tpose: indicies[0],
        idle: indicies[1],
        walk: indicies[2],
    };

    // Create a new AnimationToPlay component which contains the animation graph handle and the animation we
    // want to play first.
    let animation_to_play = AnimationToPlay {
        graph_handle,
        index: animations.tpose,
    };

    // Get our model scene (mesh and material).
    let mesh_scene = WorldAssetRoot(
        gltf.default_scene
            .clone()
            .expect("a default scene exists in this file"),
    );

    // Spawn a new entity (model and animation).
    // Add an observer which triggers play_animation_when_ready when loading and spawning is complete.
    commands
        .spawn((animation_to_play, mesh_scene))
        .observe(play_animation_when_ready);

    // Add animations to Bevy as a resource.
    // This will also stop this whole function from running again. See call in update which checks
    // if this resouce exists.
    commands.insert_resource(animations);

    // Remove the PlayerGlft resource as no longer needed.
    commands.remove_resource::<PlayerGltf>();
}

fn play_animation_when_ready(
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
            }
        }
    }
}

fn handle_animation_input(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    animations: Option<Res<PlayerAnimations>>,
    mut query: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    // Check if animations exist (as in they've loaded).
    let Some(animations) = animations else {
        return;
    };

    // Check if a key has just been pressed.
    let Some(key) = keyboard_input.get_just_pressed().next() else {
        return;
    };

    // Get the animation index for the key that's just been pressed.
    let index = match key {
        KeyCode::Digit1 => animations.tpose,
        KeyCode::Digit2 => animations.idle,
        KeyCode::Digit3 => animations.walk,
        _ => return,
    };

    for (mut animation_player, mut transitions) in &mut query {
        // Make sure the animation at that index isn't already playing. Stops retriggers.
        if animation_player.animation(index).is_none() {
            // Play our animation
            transitions
                .play(&mut animation_player, index, Duration::from_millis(250))
                .repeat();
        }
    }
}
