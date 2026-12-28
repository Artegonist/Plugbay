"""Run with Blender in background mode, after loading the original Plugbay scene.

blender -b --disable-autoexec file.blend -P tools/models/export.py
No .blend is written. Output: zlib(<u32 vertex_count>, vertex_count packed
16-byte vertices, u32 triangle indices). Coordinates are local to rigid parts,
in 1/256 mm, Z up. The UI owns the animation, lights and camera.
"""
import pathlib
import struct
import zlib

import bpy
import numpy as np

DEST = pathlib.Path(__file__).resolve().parents[2] / 'crates/plugbay-ui/assets/devices'


class Model:
    def __init__(self):
        self.points = []

    def mesh(self, ob, transform, part, material):
        mesh = ob.data
        mesh.calc_loop_triangles()
        n = len(mesh.loop_triangles)
        if not n:
            return

        def attr(items, prop, size, dtype=np.float32):
            values = np.empty(len(items) * size, dtype=dtype)
            items.foreach_get(prop, values)
            return values.reshape(-1, size)

        indices = attr(mesh.loop_triangles, 'vertices', 3, np.int32).ravel()
        loops = attr(mesh.loop_triangles, 'loops', 3, np.int32).ravel()
        pos = attr(mesh.vertices, 'co', 3)[indices]
        normals = attr(mesh.corner_normals, 'vector', 3)[loops]
        rot = np.array(transform.to_3x3())
        normals = normals @ np.linalg.inv(rot)
        normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-7)
        points = np.zeros((n * 3, 8), dtype='<i2')
        coord = np.round((pos @ rot.T + np.array(transform.translation)) * 256000)
        assert np.max(np.abs(coord)) < 32768, ob.name
        points[:, :3] = coord
        points[:, 3] = part
        tags = points.view('i1')
        tags[:, 8:11] = np.round(normals * 127)
        slots = [material(slot.name) for slot in ob.material_slots] or [material('')]
        ids = attr(mesh.loop_triangles, 'material_index', 1, np.int32).ravel()
        tags[:, 11] = np.repeat(np.array(slots)[ids], 3)
        if 13 in slots or 14 in slots:
            uv = attr(mesh.uv_layers.active.data, 'uv', 2)[loops]
            uv[:, 1] = 1 - uv[:, 1]
            points.view('<u2')[:, 6:] = np.round(uv.clip(0, 1) * 65535)
        self.points.append(points)

    def save(self, name):
        data = np.concatenate(self.points).view('V16').ravel()
        _, first, index = np.unique(data, return_index=True, return_inverse=True)
        order = np.argsort(first)
        vertices = data[first[order]]
        indices = np.argsort(order)[index].astype('<u4')
        blob = struct.pack('<I', len(vertices)) + vertices.tobytes() + indices.tobytes()
        (DEST / (name + '.mesh')).write_bytes(zlib.compress(blob, 9))
        print(name, len(vertices), 'vertices,', indices.size // 3, 'triangles')


def freebuds(scene):
    tags = {'Mineral ink': 0, 'Liner': 1, 'Optical PC': 2, 'Wordmark': 3,
            'Transfer': 3, 'Rhodium': 4, 'Rim': 4, 'Gold': 5, 'Status': 6,
            'LSR': 7, 'IR glass': 8}
    scene.frame_set(1)
    parts = ['Case', 'Lid', 'Bud_L', 'Bud_R']
    model = Model()
    for ob in scene.objects:
        if ob.type != 'MESH' or ob.hide_render or not ob.parent:
            continue
        part = ob.parent.name.split(' • ')[-1]
        if part not in parts:
            continue
        for mod in ob.modifiers:
            if mod.type == 'SUBSURF':
                mod.levels = int(len(ob.data.vertices) > 450)
        # The lid's thin liner and recessed pockets share a tight rim. Collapse
        # decimation changes their silhouette and interpolated corner normals,
        # producing creases inside the open lid. Keep that mesh at source detail.
        if ob.name.startswith('Case_Base'):
            ob.modifiers.new('LOD', 'DECIMATE').ratio = 0.24
    dg = bpy.context.evaluated_depsgraph_get()
    for ob in scene.objects:
        if ob.type != 'MESH' or ob.hide_render or not ob.parent:
            continue
        part = ob.parent.name.split(' • ')[-1]
        if part in parts:
            model.mesh(ob.evaluated_get(dg), ob.parent.matrix_world.inverted() @ ob.matrix_world,
                       parts.index(part), lambda s: next((v for k, v in tags.items() if k in s), 9))
    model.save('freebuds')


def watch(scene):
    tags = {'Case •': 10, 'Knurl': 11, 'Liquid silicone': 12, 'Emboss': 12,
            'OLED': 13, 'Bezel': 14, 'Enamel': 15, 'Contacts': 5, 'Rim': 4,
            'Green': 6, 'Gun': 4, 'Optical': 8}
    model = Model()
    inv = next(o for o in scene.objects if o.instance_collection).matrix_world.inverted()
    for inst in bpy.context.evaluated_depsgraph_get().object_instances:
        ob = inst.object
        if not inst.is_instance or ob.type != 'MESH' or ob.hide_render:
            continue
        if ob.name.startswith(('Display_Glass', 'Optics • Fresnel')):
            continue
        model.mesh(ob, inv @ inst.matrix_world, 0,
                   lambda s: next((v for k, v in tags.items() if k in s), 9))
    model.save('watch')


if __name__ == '__main__':
    scene = bpy.context.scene
    if scene.name.startswith('01_Case'):
        freebuds(scene)
    elif scene.name == '01_watch_hero_dark_grey':
        watch(scene)
    else:
        raise ValueError('Expected a Plugbay FreeBuds or Watch source scene')
