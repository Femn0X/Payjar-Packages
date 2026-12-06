"""Exercise the actual shared library through the stable native ABI."""
import ctypes
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
NAME = "game3d.dll" if sys.platform == "win32" else (
    "libgame3d.dylib" if sys.platform == "darwin" else "libgame3d.so")
REPLY = ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t)


class NativeAbi(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.library = ctypes.CDLL(str(ROOT / "target" / "release" / NAME))
        cls.call = cls.library.payjar_call_v1
        cls.call.argtypes = [ctypes.c_void_p, ctypes.c_size_t, REPLY, ctypes.c_void_p]
        cls.call.restype = ctypes.c_int

    def request(self, method, args):
        data = json.dumps({"method": method, "args": args}).encode()
        buffer = ctypes.create_string_buffer(data)
        replies = []

        @REPLY
        def receive(ctx, ptr, size):
            replies.append(ctypes.string_at(ptr, size))

        status = self.call(buffer, len(data), receive, None)
        self.assertEqual(len(replies), 1)
        return status, json.loads(replies[0])

    def test_vectors_and_cube(self):
        self.assertEqual(self.request("version", []), (0, "0.1.0"))
        self.assertEqual(self.request("vec_length", [[3, 4, 12]]), (0, 13))
        status, frame = self.request("render_cube", [80, 60, 0.4, 0.7, 5])
        self.assertEqual(status, 0)
        rgb = bytes.fromhex(frame)
        self.assertEqual(len(rgb), 80 * 60 * 3)
        self.assertNotEqual(rgb, bytes([12, 17, 29]) * (80 * 60))

    def test_scene_and_camera(self):
        camera = [0, 0, 0, 0, 0, 60]
        cube = ["cube", [0, 0, 5], [0, 0, 0], [1, 1, 1], [255, 0, 0]]
        sphere = ["sphere", [2, 0, 6], [0, 0, 0], [1, 1, 1], [0, 0, 255]]
        self.assertEqual(self.request("camera_forward", [camera]), (0, [0, 0, 1]))
        self.assertEqual(self.request("project", [80, 60, [0, 0, 5], camera]),
                         (0, [40, 30, 5]))
        self.assertEqual(self.request("project", [80, 60, [0, 0, -1], camera]), (0, None))
        self.assertEqual(self.request("object_bounds", [cube]),
                         (0, [[-1, -1, 4], [1, 1, 6]]))
        status, frame = self.request("render_scene", [80, 60, [cube, sphere], camera, [0, 0, 0]])
        self.assertEqual(status, 0)
        rgb = bytes.fromhex(frame)
        self.assertEqual(len(rgb), 80 * 60 * 3)
        self.assertTrue(any(rgb[0::3]))
        self.assertTrue(any(rgb[2::3]))
        cube[3][0] = 0
        self.assertNotEqual(self.request("render_scene", [80, 60, [cube], camera, [0, 0, 0]])[0], 0)

    def test_errors(self):
        for method, args in [("unknown", []), ("render_cube", [999, 60, 0, 0, 5]),
                             ("vec_dot", [[1, 2, 3]])]:
            status, error = self.request(method, args)
            self.assertNotEqual(status, 0)
            self.assertIsInstance(error, str)


if __name__ == "__main__":
    unittest.main()
