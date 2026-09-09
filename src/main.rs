use bevy::{prelude::*, world_serialization::WorldInstanceReady};

const PLAYER_MODEL_PATH: &str = "models/player.glb";

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_systems(Startup, (setup_world, setup_player_mesh_and_animation))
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

#[derive(Component)]
struct AnimationToPlay {
    graph_handle: Handle<AnimationGraph>,
    index: AnimationNodeIndex,
}

fn setup_player_mesh_and_animation(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    // Load animation graph and get the index of the animation we want.
    let (graph, index) = AnimationGraph::from_clip(
        asset_server.load(GltfAssetLabel::Animation(0).from_asset(PLAYER_MODEL_PATH)),
    );

    // Add animation graph to Bevy and get a handle.
    let graph_handle = graphs.add(graph);

    // Create a new AnimationToPlay component which contains our graph handle and the animation
    // index.
    let animation_to_play = AnimationToPlay {
        graph_handle,
        index,
    };

    // Load the model (mesh and material).
    let mesh_scene =
        WorldAssetRoot(asset_server.load(GltfAssetLabel::Scene(0).from_asset(PLAYER_MODEL_PATH)));

    // Spawn our new entity (model and animation).
    // Add an observer which triggers play_animation_when_ready when loading and spawning is complete.
    commands
        .spawn((animation_to_play, mesh_scene))
        .observe(play_animation_when_ready);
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

                // Play animation from index (stored in animation_to_play).
                animation_player.play(animation_to_play.index).repeat();
            }
        }
    }
}
