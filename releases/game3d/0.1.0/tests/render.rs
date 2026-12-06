use game3d::{aabb_overlap, cube, dispatch, render, Camera, Face, Frame, Vec3};
use serde_json::json;

fn camera() -> Camera {
    Camera { position: Vec3(0., 0., 0.), yaw: 0., pitch: 0., fov_degrees: 60. }
}

#[test]
fn vectors_and_collision() {
    assert_eq!(Vec3(3., 4., 12.).length(), 13.);
    assert_eq!(Vec3(1., 0., 0.).cross(Vec3(0., 1., 0.)), Vec3(0., 0., 1.));
    assert!((Vec3(3., 4., 0.).normalized().length() - 1.).abs() < 1e-12);
    assert_eq!(Vec3(0., 0., 0.).normalized(), Vec3(0., 0., 0.));
    let e = Vec3(1., 1., 1.);
    assert!(aabb_overlap(Vec3(0., 0., 0.), e, Vec3(2., 0., 0.), e));
    assert!(!aabb_overlap(Vec3(0., 0., 0.), e, Vec3(2.1, 0., 0.), e));
}

#[test]
fn depth_buffer_is_independent_of_face_order() {
    let v = [
        Vec3(-1., -1., 2.), Vec3(1., -1., 2.), Vec3(0., 1., 2.),
        Vec3(-2., -2., 4.), Vec3(2., -2., 4.), Vec3(0., 2., 4.),
    ];
    let front = Face { indices: [0, 1, 2], color: [255, 0, 0] };
    let back = Face { indices: [3, 4, 5], color: [0, 0, 255] };
    let a = render(64, 64, &v, &[front, back], camera(), [0; 3]).unwrap();
    let b = render(64, 64, &v, &[back, front], camera(), [0; 3]).unwrap();
    assert_eq!(a.rgb, b.rgb);
    let i = (32 * 64 + 32) * 3;
    assert!(a.rgb[i] > 0);
    assert_eq!(a.rgb[i + 2], 0);
}

#[test]
fn near_plane_and_offscreen_geometry() {
    let face = Face { indices: [0, 1, 2], color: [255, 255, 255] };
    let v = [Vec3(-0.2, -0.2, 0.05), Vec3(0.7, -0.5, 1.), Vec3(0., 0.5, 1.)];
    let a = render(64, 64, &v, &[face], camera(), [0; 3]).unwrap();
    assert!(a.rgb.iter().any(|b| *b != 0));
    let behind = v.map(|p| Vec3(p.0, p.1, -1.));
    let b = render(64, 64, &behind, &[face], camera(), [0; 3]).unwrap();
    assert!(b.rgb.iter().all(|b| *b == 0));
    let offscreen = v.map(|p| Vec3(p.0 + 100., p.1, p.2));
    let c = render(64, 64, &offscreen, &[face], camera(), [0; 3]).unwrap();
    assert!(c.rgb.iter().all(|b| *b == 0));
}

#[test]
fn cube_and_wire_output() {
    let (v, f) = cube(0.4, 0.7, 5.);
    let a = render(80, 60, &v, &f, camera(), [12, 17, 29]).unwrap();
    assert_eq!(a.rgb.len(), 80 * 60 * 3);
    assert!(a.rgb.chunks_exact(3).any(|p| p != [12, 17, 29]));
    let b = dispatch(json!({"method":"render_cube","args":[80,60,0.4,0.7,5]})).unwrap();
    assert_eq!(b.as_str().unwrap(), a.hex());
}

#[test]
fn invalid_requests_are_errors() {
    assert!(Frame::new(0, 64, [0; 3]).is_err());
    assert!(Frame::new(641, 64, [0; 3]).is_err());
    assert!(dispatch(json!({"method":"render_cube","args":[80,60,0,0]})).is_err());
    assert!(dispatch(json!({"method":"missing","args":[]})).is_err());
    assert!(dispatch(json!({"method":"vec_length","args":[[1,2]]})).is_err());
    let v = [Vec3(0., 0., 1.)];
    let f = Face { indices: [0, 1, 2], color: [0; 3] };
    assert!(render(64, 64, &v, &[f], camera(), [0; 3]).is_err());
    let mut invalid = camera();
    invalid.fov_degrees = 0.;
    assert!(render(64, 64, &[], &[], invalid, [0; 3]).is_err());
}

#[test]
fn raster_work_budget() {
    let v = [Vec3(-100., -100., 1.), Vec3(100., -100., 1.), Vec3(0., 100., 1.)];
    let f = Face { indices: [0, 1, 2], color: [255; 3] };
    assert!(render(640, 480, &v, &[f; 100], camera(), [0; 3]).is_err());
}
