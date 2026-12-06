//! Small, bounded, CPU-rendered 3D core. Camera looks along positive Z.
use serde_json::{json, Value};
use std::ffi::c_void;
use std::fmt::Write as _;
use std::ops::{Add, Mul, Sub};

const NEAR: f64 = 0.1;
const MAX_VERTICES: usize = 8192;
const MAX_FACES: usize = 4096;
const MAX_OBJECTS: usize = 256;
const MAX_SAMPLES: usize = 25_000_000;
const MAX_COORD: f64 = 1_000_000.0;
const MAX_FRAME: usize = 8 * 1024 * 1024;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3(pub f64, pub f64, pub f64);

impl Add for Vec3 {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}
impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl Vec3 {
    pub fn dot(self, b: Self) -> f64 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    pub fn cross(self, b: Self) -> Self {
        Self(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    pub fn length(self) -> f64 {
        self.0.hypot(self.1).hypot(self.2)
    }
    pub fn normalized(self) -> Self {
        let n = self.length();
        if n == 0.0 { Self(0.0, 0.0, 0.0) } else { self * (1.0 / n) }
    }
    pub fn rotate_x(self, angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        Self(self.0, c * self.1 - s * self.2, s * self.1 + c * self.2)
    }
    pub fn rotate_y(self, angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        Self(c * self.0 + s * self.2, self.1, -s * self.0 + c * self.2)
    }
    pub fn rotate_z(self, angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        Self(c * self.0 - s * self.1, s * self.0 + c * self.1, self.2)
    }
    fn array(self) -> [f64; 3] { [self.0, self.1, self.2] }
}

#[derive(Clone, Copy)]
pub struct Camera {
    pub position: Vec3,
    pub yaw: f64,
    pub pitch: f64,
    pub fov_degrees: f64,
}
impl Camera {
    fn valid(self) -> bool {
        valid_vec(self.position) && self.yaw.is_finite() && self.pitch.is_finite()
            && (10.0..=150.0).contains(&self.fov_degrees)
    }
    pub fn forward(self) -> Vec3 {
        Vec3(0., 0., 1.).rotate_x(self.pitch).rotate_y(self.yaw)
    }
    fn view(self, p: Vec3) -> Vec3 {
        (p - self.position).rotate_y(-self.yaw).rotate_x(-self.pitch)
    }
}

#[derive(Clone, Copy)]
pub struct Face {
    pub indices: [usize; 3],
    pub color: [u8; 3],
}

#[derive(Clone, Copy)]
struct Point { x: f64, y: f64, inv_z: f64 }

fn valid_resolution(width: usize, height: usize) -> bool {
    width > 0 && height > 0 && width <= 640 && height <= 480
}

pub fn project(width: usize, height: usize, p: Vec3, camera: Camera) -> Result<Option<[f64; 3]>> {
    if !valid_resolution(width, height) || !camera.valid() || !valid_vec(p) {
        return Err("invalid projection dimensions, camera or coordinates".into());
    }
    let view = camera.view(p);
    if view.2 < NEAR { return Ok(None); }
    let focal = height as f64 * 0.5 / (camera.fov_degrees.to_radians() * 0.5).tan();
    let pixel = screen(view, width, height, focal);
    Ok(Some([pixel.x, pixel.y, view.2]))
}

fn screen(p: Vec3, w: usize, h: usize, focal: f64) -> Point {
    Point {
        x: w as f64 * 0.5 + p.0 * focal / p.2,
        y: h as f64 * 0.5 - p.1 * focal / p.2,
        inv_z: 1.0 / p.2,
    }
}

// Sutherland-Hodgman clipping against the near plane; at most 4 vertices.
fn clip_near(input: [Vec3; 3]) -> Vec<Vec3> {
    let mut output = Vec::with_capacity(4);
    for i in 0..3 {
        let a = input[i];
        let b = input[(i + 1) % 3];
        let ai = a.2 >= NEAR;
        let bi = b.2 >= NEAR;
        if ai { output.push(a); }
        if ai != bi {
            let t = (NEAR - a.2) / (b.2 - a.2);
            let mut p = a + (b - a) * t;
            p.2 = NEAR;
            output.push(p);
        }
    }
    output
}

fn edge(a: Point, b: Point, x: f64, y: f64) -> f64 {
    (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
}

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
    depth: Vec<f64>,
    samples: usize,
}
impl Frame {
    pub fn new(width: usize, height: usize, background: [u8; 3]) -> Result<Self> {
        if !valid_resolution(width, height) {
            return Err("resolution must be 1..640 by 1..480".into());
        }
        let count = width * height;
        let mut rgb = vec![0; count * 3];
        for p in rgb.chunks_exact_mut(3) { p.copy_from_slice(&background); }
        Ok(Self { width, height, rgb, depth: vec![0.0; count], samples: 0 })
    }
    fn triangle(&mut self, p: [Point; 3], color: [u8; 3]) -> Result<()> {
        let [a, b, c] = p;
        let area = edge(a, b, c.x, c.y);
        if area.abs() < 1e-10 { return Ok(()); }
        let x0 = a.x.min(b.x).min(c.x).floor().clamp(0.0, self.width as f64) as usize;
        let x1 = a.x.max(b.x).max(c.x).ceil().clamp(0.0, self.width as f64) as usize;
        let y0 = a.y.min(b.y).min(c.y).floor().clamp(0.0, self.height as f64) as usize;
        let y1 = a.y.max(b.y).max(c.y).ceil().clamp(0.0, self.height as f64) as usize;
        self.samples += (x1 - x0) * (y1 - y0);
        if self.samples > MAX_SAMPLES { return Err("scene exceeds raster work limit".into()); }
        for y in y0..y1 {
            for x in x0..x1 {
                let px = x as f64 + 0.5;
                let py = y as f64 + 0.5;
                let u = edge(b, c, px, py) / area;
                let v = edge(c, a, px, py) / area;
                let w = edge(a, b, px, py) / area;
                if u >= -1e-10 && v >= -1e-10 && w >= -1e-10 {
                    // Reciprocal depth is linear in screen space.
                    let d = u * a.inv_z + v * b.inv_z + w * c.inv_z;
                    let index = y * self.width + x;
                    if d > self.depth[index] {
                        self.depth[index] = d;
                        self.rgb[index * 3..index * 3 + 3].copy_from_slice(&color);
                    }
                }
            }
        }
        Ok(())
    }
    pub fn hex(&self) -> String {
        let mut result = String::with_capacity(self.rgb.len() * 2);
        for b in &self.rgb { write!(&mut result, "{b:02x}").expect("String write"); }
        result
    }
}

fn valid_vec(v: Vec3) -> bool {
    v.array().iter().all(|n| n.is_finite() && n.abs() <= MAX_COORD)
}

pub fn render(
    width: usize, height: usize, vertices: &[Vec3], faces: &[Face],
    camera: Camera, background: [u8; 3],
) -> Result<Frame> {
    if vertices.len() > MAX_VERTICES || faces.len() > MAX_FACES {
        return Err("mesh exceeds vertex or face limit".into());
    }
    if !camera.valid() || vertices.iter().any(|v| !valid_vec(*v)) {
        return Err("invalid camera or mesh coordinates".into());
    }
    let mut frame = Frame::new(width, height, background)?;
    let focal = height as f64 * 0.5 / (camera.fov_degrees.to_radians() * 0.5).tan();
    let view: Vec<Vec3> = vertices.iter().map(|p| camera.view(*p)).collect();
    for face in faces {
        let mut tri = [Vec3(0.0, 0.0, 0.0); 3];
        for (i, index) in face.indices.iter().enumerate() {
            tri[i] = *view.get(*index).ok_or("face index outside vertex array")?;
        }
        let clipped = clip_near(tri);
        if clipped.len() < 3 { continue; }
        // Two-sided flat shading with a fixed view-space light.
        let normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalized();
        let light = Vec3(-0.4, 0.7, -1.0).normalized();
        let shade = 0.35 + 0.65 * normal.dot(light).abs().min(1.0);
        let color = face.color.map(|n| (n as f64 * shade).round() as u8);
        for i in 1..clipped.len() - 1 {
            let p = [clipped[0], clipped[i], clipped[i + 1]]
                .map(|v| screen(v, width, height, focal));
            frame.triangle(p, color)?;
        }
    }
    Ok(frame)
}

pub fn cube(x: f64, y: f64, distance: f64) -> (Vec<Vec3>, Vec<Face>) {
    let points = [
        Vec3(-1., -1., -1.), Vec3(1., -1., -1.),
        Vec3(1., 1., -1.), Vec3(-1., 1., -1.),
        Vec3(-1., -1., 1.), Vec3(1., -1., 1.),
        Vec3(1., 1., 1.), Vec3(-1., 1., 1.),
    ];
    let sides = [
        ([0, 1, 2, 3], [65, 180, 255]), ([4, 5, 6, 7], [245, 100, 100]),
        ([0, 4, 7, 3], [255, 180, 70]), ([1, 5, 6, 2], [110, 230, 160]),
        ([3, 2, 6, 7], [190, 130, 255]), ([0, 1, 5, 4], [245, 220, 100]),
    ];
    let vertices = points.iter().map(|p| p.rotate_x(x).rotate_y(y) + Vec3(0., 0., distance)).collect();
    let faces = sides.iter().flat_map(|(q, color)| [
        Face { indices: [q[0], q[1], q[2]], color: *color },
        Face { indices: [q[0], q[2], q[3]], color: *color },
    ]).collect();
    (vertices, faces)
}

#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
}
impl Transform {
    pub fn apply(self, p: Vec3) -> Vec3 {
        Vec3(p.0 * self.scale.0, p.1 * self.scale.1, p.2 * self.scale.2)
            .rotate_x(self.rotation.0).rotate_y(self.rotation.1).rotate_z(self.rotation.2)
            + self.position
    }
    fn valid(self) -> bool {
        valid_vec(self.position) && valid_vec(self.rotation) && valid_vec(self.scale)
            && self.scale.0 > 0.0 && self.scale.1 > 0.0 && self.scale.2 > 0.0
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Primitive { Cube, Pyramid, Plane, Sphere }

#[derive(Clone, Copy, Debug)]
pub struct SceneObject {
    pub primitive: Primitive,
    pub transform: Transform,
    pub color: [u8; 3],
}

fn mesh(primitive: Primitive, color: [u8; 3]) -> (Vec<Vec3>, Vec<Face>) {
    let (vertices, indices): (Vec<Vec3>, Vec<[usize; 3]>) = match primitive {
        Primitive::Cube => {
            let (v, f) = cube(0., 0., 0.);
            (v, f.into_iter().map(|face| face.indices).collect())
        }
        Primitive::Pyramid => (
            vec![Vec3(-1., -1., -1.), Vec3(1., -1., -1.),
                 Vec3(1., -1., 1.), Vec3(-1., -1., 1.), Vec3(0., 1., 0.)],
            vec![[0, 1, 2], [0, 2, 3], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]],
        ),
        Primitive::Plane => (
            vec![Vec3(-1., 0., -1.), Vec3(1., 0., -1.),
                 Vec3(1., 0., 1.), Vec3(-1., 0., 1.)],
            vec![[0, 1, 2], [0, 2, 3]],
        ),
        Primitive::Sphere => {
            // Fixed-resolution UV sphere, with a single vertex at each pole.
            const RINGS: usize = 8;
            const SEGMENTS: usize = 12;
            let mut v = vec![Vec3(0., 1., 0.)];
            for ring in 1..RINGS {
                let theta = std::f64::consts::PI * ring as f64 / RINGS as f64;
                for segment in 0..SEGMENTS {
                    let phi = std::f64::consts::TAU * segment as f64 / SEGMENTS as f64;
                    v.push(Vec3(theta.sin() * phi.cos(), theta.cos(), theta.sin() * phi.sin()));
                }
            }
            let bottom = v.len();
            v.push(Vec3(0., -1., 0.));
            let mut f = Vec::new();
            for s in 0..SEGMENTS {
                let next = (s + 1) % SEGMENTS;
                f.push([0, 1 + s, 1 + next]);
                for ring in 0..RINGS - 2 {
                    let a = 1 + ring * SEGMENTS;
                    let b = a + SEGMENTS;
                    f.push([a + s, b + s, b + next]);
                    f.push([a + s, b + next, a + next]);
                }
                let last = 1 + (RINGS - 2) * SEGMENTS;
                f.push([last + s, bottom, last + next]);
            }
            (v, f)
        }
    };
    (vertices, indices.into_iter().map(|indices| Face { indices, color }).collect())
}

pub fn scene_mesh(objects: &[SceneObject]) -> Result<(Vec<Vec3>, Vec<Face>)> {
    if objects.len() > MAX_OBJECTS { return Err("too many scene objects".into()); }
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for object in objects {
        if !object.transform.valid() { return Err("invalid object transform".into()); }
        let (v, f) = mesh(object.primitive, object.color);
        if vertices.len() + v.len() > MAX_VERTICES || faces.len() + f.len() > MAX_FACES {
            return Err("scene exceeds vertex or face limit".into());
        }
        let offset = vertices.len();
        for p in v {
            let p = object.transform.apply(p);
            if !valid_vec(p) { return Err("transformed vertex outside coordinate limit".into()); }
            vertices.push(p);
        }
        faces.extend(f.into_iter().map(|face| Face {
            indices: face.indices.map(|i| i + offset), color: face.color,
        }));
    }
    Ok((vertices, faces))
}

pub fn render_scene(width: usize, height: usize, objects: &[SceneObject],
                    camera: Camera, background: [u8; 3]) -> Result<Frame> {
    let (vertices, faces) = scene_mesh(objects)?;
    render(width, height, &vertices, &faces, camera, background)
}

pub fn object_bounds(object: SceneObject) -> Result<[Vec3; 2]> {
    let (v, _) = scene_mesh(&[object])?;
    let mut lo = v[0];
    let mut hi = v[0];
    for p in v {
        lo = Vec3(lo.0.min(p.0), lo.1.min(p.1), lo.2.min(p.2));
        hi = Vec3(hi.0.max(p.0), hi.1.max(p.1), hi.2.max(p.2));
    }
    Ok([lo, hi])
}

pub fn aabb_overlap(a: Vec3, ae: Vec3, b: Vec3, be: Vec3) -> bool {
    ae.0 >= 0.0 && ae.1 >= 0.0 && ae.2 >= 0.0 &&
    be.0 >= 0.0 && be.1 >= 0.0 && be.2 >= 0.0 &&
    (a.0 - b.0).abs() <= ae.0 + be.0 &&
    (a.1 - b.1).abs() <= ae.1 + be.1 &&
    (a.2 - b.2).abs() <= ae.2 + be.2
}

fn number(v: &Value) -> Result<f64> {
    v.as_f64().filter(|n| n.is_finite() && n.abs() <= MAX_COORD)
        .ok_or_else(|| "expected finite bounded number".into())
}
fn integer(v: &Value) -> Result<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| "expected nonnegative integer".into())
}
fn list(v: &Value) -> Result<&[Value]> {
    v.as_array().map(Vec::as_slice).ok_or_else(|| "expected array".into())
}
fn exact(v: &Value, n: usize) -> Result<&[Value]> {
    let a = list(v)?;
    if a.len() != n { return Err(format!("expected {n} array elements")); }
    Ok(a)
}
fn vec3(v: &Value) -> Result<Vec3> {
    let a = exact(v, 3)?;
    Ok(Vec3(number(&a[0])?, number(&a[1])?, number(&a[2])?))
}
fn color(v: &[Value]) -> Result<[u8; 3]> {
    let component = |i: usize| -> Result<u8> {
        u8::try_from(integer(&v[i])?).map_err(|_| "color must be 0..255".into())
    };
    Ok([component(0)?, component(1)?, component(2)?])
}
fn camera() -> Camera {
    Camera { position: Vec3(0., 0., 0.), yaw: 0., pitch: 0., fov_degrees: 60. }
}

fn parse_camera(v: &Value) -> Result<Camera> {
    let c = exact(v, 6)?;
    let result = Camera {
        position: Vec3(number(&c[0])?, number(&c[1])?, number(&c[2])?),
        yaw: number(&c[3])?, pitch: number(&c[4])?, fov_degrees: number(&c[5])?,
    };
    if !result.valid() { return Err("invalid camera".into()); }
    Ok(result)
}
fn parse_transform(position: &Value, rotation: &Value, scale: &Value) -> Result<Transform> {
    let transform = Transform { position: vec3(position)?, rotation: vec3(rotation)?, scale: vec3(scale)? };
    if !transform.valid() { return Err("invalid object transform (scale must be positive)".into()); }
    Ok(transform)
}
fn parse_object(v: &Value) -> Result<SceneObject> {
    let a = exact(v, 5)?;
    let primitive = match a[0].as_str() {
        Some("cube") => Primitive::Cube,
        Some("pyramid") => Primitive::Pyramid,
        Some("plane") => Primitive::Plane,
        Some("sphere") => Primitive::Sphere,
        _ => return Err("unknown scene primitive".into()),
    };
    Ok(SceneObject {
        primitive,
        transform: parse_transform(&a[1], &a[2], &a[3])?,
        color: color(exact(&a[4], 3)?)?,
    })
}

pub fn dispatch(req: Value) -> Result<Value> {
    let method = req["method"].as_str().ok_or("expected method name")?;
    let a = list(&req["args"])?;
    let arity = |n: usize| -> Result<()> {
        if a.len() == n { Ok(()) } else { Err(format!("{method} expects {n} arguments")) }
    };
    match method {
        "version" => { arity(0)?; Ok(json!(env!("CARGO_PKG_VERSION"))) }
        "vec_length" => { arity(1)?; Ok(json!(vec3(&a[0])?.length())) }
        "vec_normalized" => { arity(1)?; Ok(json!(vec3(&a[0])?.normalized().array())) }
        "vec_dot" => { arity(2)?; Ok(json!(vec3(&a[0])?.dot(vec3(&a[1])?))) }
        "vec_cross" => { arity(2)?; Ok(json!(vec3(&a[0])?.cross(vec3(&a[1])?).array())) }
        "aabb_overlap" => {
            arity(4)?;
            Ok(json!(aabb_overlap(vec3(&a[0])?, vec3(&a[1])?, vec3(&a[2])?, vec3(&a[3])?)))
        }
        "transform_point" => {
            arity(4)?;
            let transform = parse_transform(&a[1], &a[2], &a[3])?;
            let point = transform.apply(vec3(&a[0])?);
            if !valid_vec(point) { return Err("transformed point outside coordinate limit".into()); }
            Ok(json!(point.array()))
        }
        "camera_forward" => {
            arity(1)?;
            Ok(json!(parse_camera(&a[0])?.forward().array()))
        }
        "project" => {
            arity(4)?;
            Ok(json!(project(integer(&a[0])?, integer(&a[1])?, vec3(&a[2])?, parse_camera(&a[3])?)?))
        }
        "object_bounds" => {
            arity(1)?;
            Ok(json!(object_bounds(parse_object(&a[0])?)?.map(Vec3::array)))
        }
        "render_scene" => {
            arity(5)?;
            let objects = list(&a[2])?;
            if objects.len() > MAX_OBJECTS { return Err("too many scene objects".into()); }
            let objects = objects.iter().map(parse_object).collect::<Result<Vec<_>>>()?;
            Ok(json!(render_scene(integer(&a[0])?, integer(&a[1])?, &objects,
                parse_camera(&a[3])?, color(exact(&a[4], 3)?)?)?.hex()))
        }
        "render_cube" => {
            arity(5)?;
            let (v, f) = cube(number(&a[2])?, number(&a[3])?, number(&a[4])?);
            Ok(json!(render(integer(&a[0])?, integer(&a[1])?, &v, &f, camera(), [12, 17, 29])?.hex()))
        }
        "render" => {
            arity(6)?;
            let vertices = list(&a[2])?;
            let faces = list(&a[3])?;
            if vertices.len() > MAX_VERTICES || faces.len() > MAX_FACES {
                return Err("mesh exceeds vertex or face limit".into());
            }
            let v = vertices.iter().map(vec3).collect::<Result<Vec<_>>>()?;
            let f = faces.iter().map(|v| {
                let p = exact(v, 6)?;
                Ok(Face { indices: [integer(&p[0])?, integer(&p[1])?, integer(&p[2])?], color: color(&p[3..])? })
            }).collect::<Result<Vec<_>>>()?;
            let cam = parse_camera(&a[4])?;
            Ok(json!(render(integer(&a[0])?, integer(&a[1])?, &v, &f, cam, color(exact(&a[5], 3)?)?)?.hex()))
        }
        _ => Err(format!("unknown game3d method: {method}")),
    }
}

type Reply = unsafe extern "C" fn(*mut c_void, *const u8, usize);

/// # Safety
/// Caller provides a valid readable buffer and synchronous callback for this call.
#[no_mangle]
pub unsafe extern "C" fn payjar_call_v1(
    data: *const u8, len: usize, reply: Option<Reply>, ctx: *mut c_void,
) -> i32 {
    let Some(reply) = reply else { return 1; };
    let result = std::panic::catch_unwind(|| -> Result<Value> {
        if data.is_null() || len == 0 || len > MAX_FRAME {
            return Err("invalid request buffer".into());
        }
        let req = serde_json::from_slice(std::slice::from_raw_parts(data, len))
            .map_err(|e| e.to_string())?;
        dispatch(req)
    });
    let (value, status) = match result {
        Ok(Ok(v)) => (v, 0),
        Ok(Err(e)) => (json!(e), 1),
        Err(_) => (json!("game3d internal panic"), 1),
    };
    match serde_json::to_vec(&value) {
        Ok(bytes) if bytes.len() <= MAX_FRAME => {
            reply(ctx, bytes.as_ptr(), bytes.len());
            status
        }
        _ => {
            let msg = b"\"response too large or invalid\"";
            reply(ctx, msg.as_ptr(), msg.len());
            1
        }
    }
}
