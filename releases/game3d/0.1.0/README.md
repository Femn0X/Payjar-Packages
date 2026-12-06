# game3d 0.1.0

A native Rust 3D game-development foundation for Payjar. CPU-rendered RGB
frames, perspective camera, near-plane clipping, depth-buffered triangles,
flat lighting, vector math and axis-aligned box collision. No GPU or windowing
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
