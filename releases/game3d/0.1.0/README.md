# game3d 0.1.0

A native Rust 3D game-development foundation for Payjar. CPU-rendered RGB
frames, perspective camera, near-plane clipping, depth-buffered triangles,
flat lighting, multi-object primitive scenes, per-object transforms, camera
projection, vector math and axis-aligned box collision. No GPU or windowing
dependencies. This is a software renderer, not a full scene/physics engine.

## Install

Requires current Payjar with native ABI support, Python 3 for the bridge,
and stable Rust/Cargo. From a Payjar project:

```sh
pjpm add game3d@0.1.0 --approve-build
```

```text
import "rust:game3d" as g3;
public class main(@self) {
    println(g3.version());
    println(g3.vec_length([3, 4, 12]));
}
```

## API

All vectors are three-element numeric arrays; angles are radians unless stated.
A camera looks toward positive Z, positive Y is up, and screen Y points down.

| Method | Return |
|---|---|
| version() | Version string |
| vec_length(v) | Length |
| vec_normalized(v) | Vector (zero maps to zero) |
| vec_dot(a,b) | Dot product |
| vec_cross(a,b) | Cross product |
| aabb_overlap(centerA,halfExtentsA,centerB,halfExtentsB) | Boolean; touching counts, negative half-extents return false |
| render_cube(width,height,rotationX,rotationY,distance) | RGB frame encoded as lowercase hex |
| render(width,height,vertices,faces,camera,background) | RGB frame encoded as lowercase hex |
| render_scene(width,height,objects,camera,background) | Render a multi-object primitive scene into one depth-buffered RGB frame |
| transform_point(point,position,rotation,scale) | World-space point |
| camera_forward(camera) | World-space unit forward vector |
| project(width,height,point,camera) | [screenX,screenY,viewDepth], or null behind near plane |
| object_bounds(object) | [minXYZ,maxXYZ] world-space vertex bounds |

For render, vertices are world-space [x,y,z] arrays, faces are
[a,b,c,r,g,b] with zero-based vertex indices and byte colors, camera is
[x,y,z,yaw,pitch,verticalFovDegrees], and background is [r,g,b].
The output is exactly width * height * 6 ASCII characters, row-major from
top left, RGB without padding. Each pair of hex digits is one color byte.
Use only Payjar-owned arrays for arguments; foreign handles cannot cross
worker boundaries. Numbers must be finite and bounded. Maximum frame is
640x480, maximum 8192 vertices and 4096 faces; overly expensive raster work
returns an error. Both triangle sides are rendered; shading is view-space.
No transparency, textures, animation system, GPU acceleration or input API.

## Multi-object scenes and transforms

An object is a five-element array `[kind, position, rotation, scale, color]`.
The supported kind strings are `cube`, `pyramid`, `sphere`, and `plane`.
Position, rotation and scale are three-element arrays. All scale components
must be positive. Meshes have unit half-extents (plane lies in XZ at Y=0).
Transforms apply scale, then X/Y/Z rotations in that order, then translation.
Sphere is a low-poly fixed-resolution mesh. All scene objects share a depth
buffer. The global vertex, face and raster work limits still apply; at most
256 objects may be submitted. Camera yaw rotates toward positive X and
positive pitch tilts downward. Projected points can be outside the viewport;
points closer than the 0.1 near plane return null.
`object_bounds` gives bounds of transformed mesh vertices (not an exact
analytic sphere). It can be used to construct broad-phase collision boxes.

```text
import "rust:game3d" as g3;
public class main(@self) {
    let cam: Any = [0, 0, 0, 0, 0, 60];
    let scene: Any = [
        ["cube", [-1.5, 0, 6], [0.2, 0.5, 0], [1, 1, 1], [50, 180, 255]],
        ["sphere", [1.5, 0, 6], [0, 0, 0], [1, 1, 1], [255, 100, 100]]
    ];
    let frame: String = g3.render_scene(320, 240, scene, cam, [12, 17, 29]);
    println(g3.camera_forward(cam));
    println(g3.object_bounds(scene[0]));
}
```

For an interactive scene with WASD movement and arrow-key camera rotation,
copy `examples/scene.pj` to `main.pj` in a Payjar project, then install
`game3d` and `python:pygame --as py_game` as below. The demo has no physics
or camera collision and has not been run with the actual Payjar CLI.

## Display a rotating cube with Python Pygame

Install the display frontend with `pjpm add python:pygame --as py_game`.
Use the same managed Python worker for Pygame and builtins (bare builtins
import). The renderer returns a string, so no remote handle crosses workers.

```text
import "rust:game3d" as g3;
import py_game as pg;
import builtins as py;

public class main(@self) {
    pg.init();
    let window: Any = pg.display.set_mode([640, 480]);
    pg.display.set_caption("Payjar game3d");
    let clock: Any = pg.time.Clock();
    let bytesClass: Any = py.bytes;
    let angle: Float = 0.0;
    let running: Int = 1;
    while (running == 1) {
        for (let event in pg.event.get()) {
            if (event.type == pg.QUIT) {
                running = 0;
            }
        }
        let rgb: String = g3.render_cube(320, 240, angle, angle * 0.7, 5.0);
        let raw: Any = bytesClass.fromhex(rgb);
        let image: Any = pg.image.fromstring(raw, [320, 240], "RGB");
        let scaled: Any = pg.transform.scale(image, [640, 480]);
        window.blit(scaled, [0, 0]);
        pg.display.flip();
        angle = angle + 0.03;
        clock.tick(30);
    }
    pg.quit();
}
```

The example requires the graphical frontend and has not been run in the
authoring environment. Frame transfer through JSON/hex is intended for small
scenes, not high-throughput production graphics.

## Development

```sh
cargo test --all-targets
cargo build --release
python tests/abi_smoke.py
```

Native calls use the existing synchronous payjar_call_v1 ABI. Package build
and execution are trusted-code operations, not a sandbox. The CI workflow
builds and tests the native library on Linux, macOS and Windows. License: MIT.
