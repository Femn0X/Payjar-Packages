use game3d::{dispatch, object_bounds, project, render_scene, scene_mesh, Camera,
             Primitive, SceneObject, Transform, Vec3};
use serde_json::json;

fn camera() -> Camera {
    Camera { position: Vec3(0., 0., 0.), yaw: 0., pitch: 0., fov_degrees: 60. }
}
fn object(primitive: Primitive, position: Vec3, color: [u8; 3]) -> SceneObject {
    SceneObject { primitive, color, transform: Transform {
        position, rotation: Vec3(0., 0., 0.), scale: Vec3(1., 1., 1.),
    }}
}
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-8, "{a} != {b}"); }

#[test]
fn transform_order_and_bounds() {
    let transform = Transform {
        position: Vec3(3., 4., 5.),
        rotation: Vec3(0., 0., std::f64::consts::FRAC_PI_2),
        scale: Vec3(2., 1., 1.),
    };
    let p = transform.apply(Vec3(1., 0., 0.));
    near(p.0, 3.); near(p.1, 6.); near(p.2, 5.);
    let bounds = object_bounds(SceneObject { primitive: Primitive::Cube, transform, color: [0; 3] }).unwrap();
    near(bounds[0].0, 2.); near(bounds[0].1, 2.); near(bounds[0].2, 4.);
    near(bounds[1].0, 4.); near(bounds[1].1, 6.); near(bounds[1].2, 6.);
}

#[test]
fn camera_forward_projects_to_center() {
    let mut c = camera();
    c.position = Vec3(4., 3., 2.);
    c.yaw = 0.7;
    c.pitch = -0.3;
    let p = project(320, 240, c.position + c.forward() * 5., c).unwrap().unwrap();
    near(p[0], 160.); near(p[1], 120.); near(p[2], 5.);
    assert!(project(320, 240, c.position - c.forward(), c).unwrap().is_none());
    assert!(project(0, 240, c.position, c).is_err());
}

#[test]
fn all_primitives_have_valid_indices_and_render() {
    let objects = [
        object(Primitive::Cube, Vec3(-2., 0., 7.), [255, 0, 0]),
        object(Primitive::Pyramid, Vec3(2., 0., 7.), [0, 255, 0]),
        object(Primitive::Sphere, Vec3(0., 0., 7.), [0, 0, 255]),
        object(Primitive::Plane, Vec3(0., -1.5, 6.), [70, 70, 70]),
    ];
    let (vertices, faces) = scene_mesh(&objects).unwrap();
    assert_eq!(vertices.len(), 8 + 5 + 86 + 4);
    assert_eq!(faces.len(), 12 + 6 + 168 + 2);
    assert!(faces.iter().all(|face| face.indices.iter().all(|i| *i < vertices.len())));
    let frame = render_scene(160, 120, &objects, camera(), [0; 3]).unwrap();
    for channel in 0..3 {
        assert!(frame.rgb.chunks_exact(3).any(|p| p[channel] > 0
            && p[(channel + 1) % 3] == 0 && p[(channel + 2) % 3] == 0));
    }
}

#[test]
fn scene_shares_depth_buffer_across_objects() {
    let a = object(Primitive::Cube, Vec3(0., 0., 4.), [255, 0, 0]);
    let b = object(Primitive::Cube, Vec3(0., 0., 8.), [0, 255, 0]);
    let front = render_scene(80, 60, &[a,b], camera(), [0; 3]).unwrap();
    let reversed = render_scene(80, 60, &[b,a], camera(), [0; 3]).unwrap();
    assert_eq!(front.rgb, reversed.rgb);
    let center = (30 * 80 + 40) * 3;
    assert!(front.rgb[center] > 0);
    assert_eq!(front.rgb[center + 1], 0);
}

#[test]
fn invalid_objects_and_scene_limits() {
    let mut o = object(Primitive::Cube, Vec3(0., 0., 4.), [255; 3]);
    o.transform.scale.0 = 0.;
    assert!(scene_mesh(&[o]).is_err());
    o.transform.scale.0 = 1.;
    assert!(scene_mesh(&[o; 257]).is_err());
    let sphere = object(Primitive::Sphere, Vec3(0., 0., 4.), [255; 3]);
    assert!(scene_mesh(&[sphere; 25]).is_err());
    assert!(dispatch(json!({"method":"object_bounds","args":[["bad",[0,0,0],[0,0,0],[1,1,1],[0,0,0]]]})).is_err());
    assert!(dispatch(json!({"method":"render_scene","args":[80,60,[],[0,0,0,0,0,0],[0,0,0]]})).is_err());
}

#[test]
fn scene_dispatch_api() {
    let camera = json!([0,0,0,0,0,60]);
    let cube = json!(["cube",[0,0,5],[0,0,0],[1,1,1],[255,0,0]]);
    let bounds = dispatch(json!({"method":"object_bounds","args":[cube.clone()]})).unwrap();
    assert_eq!(bounds, json!([[-1.0,-1.0,4.0],[1.0,1.0,6.0]]));
    let frame = dispatch(json!({"method":"render_scene","args":[80,60,[cube],camera.clone(),[0,0,0]]})).unwrap();
    assert_eq!(frame.as_str().unwrap().len(), 80 * 60 * 6);
    let behind = dispatch(json!({"method":"project","args":[80,60,[0,0,-1],camera]})).unwrap();
    assert!(behind.is_null());
}
