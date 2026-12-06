"""Decode AFP/AP2 timelines and GE2D shapes for the animation exporter.

The file layouts follow the public-domain bemaniutils swf.py and geo.py readers.
The tag numbers and field encodings below were checked against this game.
"""

import struct

# Tag ids observed in graphics_rb6 gameplay packages (derived from payloads).
TAG_DEFINE_SPRITE = 0x79
TAG_DO_ACTION = 0x7A
TAG_PLACE_OBJECT = 0x7F
TAG_REMOVE_OBJECT = 0x80
TAG_SHAPE = 0x84
TAG_PLACE_CAMERA = 0x88

TAG_NAMES = {
    TAG_DEFINE_SPRITE: "define_sprite",
    TAG_DO_ACTION: "do_action",
    TAG_PLACE_OBJECT: "place_object",
    TAG_REMOVE_OBJECT: "remove_object",
    TAG_SHAPE: "shape",
    TAG_PLACE_CAMERA: "place_camera",
}

BLEND_NAMES = {
    0: "normal",
    1: "normal1?",
    2: "normal2?",
    3: "multiply",
    8: "addition",
    9: "subtraction",
    13: "overlay",
    70: "subtraction70",
}


def tag_name(tid):
    return TAG_NAMES.get(tid, "unknown_%#x" % tid)


# --------------------------------------------------------------------------
# BSI descrambling (bemaniutils swf.py __descramble, public domain reference)
# --------------------------------------------------------------------------
def descramble(data, info):
    swap_len = {1: 2, 2: 4, 3: 8}
    d = bytearray(data)
    off = 0
    for i in range(0, len(info), 2):
        w = struct.unpack_from("<H", info, i)[0]
        if w == 0:
            break
        off += (w & 0x7F) * 2
        st = (w >> 13) & 7
        loops = (w >> 7) & 0x3F
        if st == 0:
            off += 256 * loops
            continue
        if st not in swap_len:
            raise ValueError("unknown swap type %d" % st)
        n = swap_len[st]
        for _ in range(loops + 1):
            d[off:off + n] = d[off:off + n][::-1]
            off += n
    return bytes(d)


def descramble_stringtable(d, stringtable_offset, stringtable_size):
    """bemaniutils __descramble_stringtable: subtract a rolling counter."""
    data = bytearray(d)
    addition = 128
    strings = {}
    curloc = stringtable_offset
    cur = []
    for i in range(stringtable_size):
        b = (data[stringtable_offset + i] - addition) & 0xFF
        data[stringtable_offset + i] = b
        addition += 1
        if b == 0:
            if cur:
                strings[curloc - stringtable_offset] = bytes(cur).decode("utf8", "replace")
                curloc = stringtable_offset + i + 1
                cur = []
            curloc = stringtable_offset + i + 1
        else:
            cur.append(b)
    return bytes(data), strings


# --------------------------------------------------------------------------
# GEO shape parser (bemaniutils geo.py, public domain reference)
# --------------------------------------------------------------------------
def parse_geo(data):
    if data[:4] == b"D2EG":
        endian = "<"
    elif data[:4] == b"GE2D":
        endian = ">"
    else:
        raise ValueError("bad GE2D magic")

    filesize, fileflags = struct.unpack_from(endian + "II", data, 12)
    if filesize != len(data):
        raise ValueError("geo size mismatch")

    vc, tc, cc, lc, rc, _ = struct.unpack_from(endian + "HHHHHH", data, 20)
    vo, to, co, lo, ro = struct.unpack_from(endian + "IIIII", data, 32)

    verts = []
    if vo:
        for i in range(vc):
            verts.append(struct.unpack_from(endian + "ff", data, vo + 8 * i))
    texs = []
    if to:
        for i in range(tc):
            texs.append(struct.unpack_from(endian + "ff", data, to + 8 * i))
    labels = []
    if lo:
        for i in range(lc):
            ptr = struct.unpack_from(endian + "I", data, lo + 4 * i)[0]
            end = data.index(0, ptr)
            raw = data[ptr:end]
            if raw and (raw[0] - 0x20) > 0x7F:
                raw = bytes((x + 0x80) & 0xFF for x in raw)
            labels.append(raw.decode("ascii", "replace"))

    bounds = None
    if fileflags & 0x4:
        bounds = struct.unpack_from(endian + "ffff", data, 52)
    elif fileflags & 0x8 and len(verts) >= 3:
        bounds = (verts[0][0], verts[1][0], verts[0][1], verts[2][1])
    elif verts:
        xs = [v[0] for v in verts]
        ys = [v[1] for v in verts]
        bounds = (min(xs), max(xs), min(ys), max(ys))

    render = []
    if ro:
        for i in range(rc):
            mode, flags, tex1, tex2, tricount, unk2, rgba, trioff = struct.unpack_from(
                endian + "BBBBHHII", data, ro + 16 * i)
            render.append({
                "mode": mode,
                "flags": flags,
                "tex_index": tex1,
                "tex2_index": tex2,
                "tri_count": tricount,
                "rgba": "%08x" % rgba,
                "texture": labels[tex1] if (flags & 0x2 and tex1 < len(labels)) else None,
                "blend_color": (
                    [((rgba >> 24) & 0xFF) / 255.0, ((rgba >> 16) & 0xFF) / 255.0,
                     ((rgba >> 8) & 0xFF) / 255.0, (rgba & 0xFF) / 255.0]
                    if (flags & 0x8) else None
                ),
            })

    return {
        "file_flags": fileflags,
        "bounds": bounds,
        "vertex_points": verts,
        "tex_points": texs,
        "labels": labels,
        "render_params": render,
    }


# --------------------------------------------------------------------------
# AFP structures
# --------------------------------------------------------------------------
class Matrix:
    __slots__ = ("a", "b", "c", "d", "tx", "ty", "tz", "a13", "a23", "a31", "a32", "a33")

    def __init__(self):
        self.a = self.d = 1.0
        self.b = self.c = 0.0
        self.tx = self.ty = self.tz = 0.0
        self.a13 = self.a23 = self.a31 = self.a32 = 0.0
        self.a33 = 1.0

    def as_dict(self):
        return {"a": self.a, "b": self.b, "c": self.c, "d": self.d,
                "tx": self.tx, "ty": self.ty, "tz": self.tz}


class Tag:
    __slots__ = ("tag_id", "size", "payload", "kind", "extra")

    def __init__(self, tag_id, size, payload):
        self.tag_id = tag_id
        self.size = size
        self.payload = payload
        self.kind = tag_name(tag_id)
        self.extra = {}


def parse_place_object(payload, afp):
    """Parse an AP2 place-object tag body (bemaniutils swf.py layout)."""
    rp = 0
    flags = struct.unpack_from("<I", payload, rp)[0]
    rp += 4
    depth, object_id = struct.unpack_from("<HH", payload, rp)
    rp += 4
    if flags & 0x80000000:
        more = struct.unpack_from("<I", payload, rp)[0]
        rp += 4
        flags |= more << 32
    unhandled = flags & ~0x80000000

    src_tag_id = None
    label_name = None
    movie_name = None
    blend = None

    if flags & 0x2:
        unhandled &= ~0x2
        src_tag_id = struct.unpack_from("<H", payload, rp)[0]
        rp += 2
    if flags & 0x10:
        unhandled &= ~0x10
        label_name = struct.unpack_from("<H", payload, rp)[0]
        rp += 2
    if flags & 0x20:
        unhandled &= ~0x20
        movie_name = afp.get_string(struct.unpack_from("<H", payload, rp)[0])
        rp += 2
    if flags & 0x40:
        unhandled &= ~0x40
        rp += 2  # unknown short
    if flags & 0x20000:
        unhandled &= ~0x20000
        blend = payload[rp]
        rp += 1

    if rp & 3:
        rp += 4 - (rp & 3)

    transform = Matrix()
    scale_set = rotate_set = False
    matrix_parts = {
        "scale": False,
        "rotate": False,
        "translate": False,
        "scale_fine": False,
        "rotate_fine": False,
        "matrix3d": False,
    }

    if flags & 0x100:
        unhandled &= ~0x100
        a, d = struct.unpack_from("<ii", payload, rp)
        rp += 8
        transform.a = a / 1024.0
        transform.d = d / 1024.0
        scale_set = True
        matrix_parts["scale"] = True
    if flags & 0x200:
        unhandled &= ~0x200
        b, c = struct.unpack_from("<ii", payload, rp)
        rp += 8
        transform.b = b / 1024.0
        transform.c = c / 1024.0
        rotate_set = True
        matrix_parts["rotate"] = True
    if flags & 0x400:
        unhandled &= ~0x400
        tx, ty = struct.unpack_from("<ii", payload, rp)
        rp += 8
        transform.tx = tx / 20.0
        transform.ty = ty / 20.0
        matrix_parts["translate"] = True

    mult_color = [1.0, 1.0, 1.0, 1.0]
    add_color = [0.0, 0.0, 0.0, 0.0]
    color_set = bool(flags & 0x8)
    color_parts = {"mult": False, "add": False}

    def read_color16():
        r, g, b, a = struct.unpack_from("<hhhh", payload, rp)
        return [r / 255.0, g / 255.0, b / 255.0, a / 255.0], 8

    def read_color32():
        rgba = struct.unpack_from("<I", payload, rp)[0]
        return [((rgba >> 24) & 0xFF) / 255.0, ((rgba >> 16) & 0xFF) / 255.0,
                ((rgba >> 8) & 0xFF) / 255.0, (rgba & 0xFF) / 255.0], 4

    if flags & 0x800:
        unhandled &= ~0x800
        mult_color, n = read_color16()
        rp += n
        color_parts["mult"] = True
    if flags & 0x1000:
        unhandled &= ~0x1000
        add_color, n = read_color16()
        rp += n
        color_parts["add"] = True
    if flags & 0x2000:
        unhandled &= ~0x2000
        mult_color, n = read_color32()
        rp += n
        color_parts["mult"] = True
    if flags & 0x4000:
        unhandled &= ~0x4000
        add_color, n = read_color32()
        rp += n
        color_parts["add"] = True

    triggers = []
    if flags & 0x80:
        unhandled &= ~0x80
        event_flags, event_size = struct.unpack_from("<II", payload, rp)
        event_base = rp
        rp += event_size
        triggers.append({"event_flags": event_flags, "event_size": event_size,
                         "bytecode_hex": payload[event_base + 12:event_base + event_size].hex()})

    if flags & 0x10000:
        unhandled &= ~0x10000
        count, filter_size = struct.unpack_from("<HH", payload, rp)
        rp += filter_size

    rotation_origin = None
    if flags & 0x1000000:
        unhandled &= ~0x1000000
        x, y = struct.unpack_from("<ii", payload, rp)
        rp += 8
        rotation_origin = [x / 20.0, y / 20.0]
    if flags & 0x200000000:
        unhandled &= ~0x200000000
        z = struct.unpack_from("<i", payload, rp)[0]
        rp += 4
        rotation_origin = rotation_origin or [0.0, 0.0]
        rotation_origin.append(z / 20.0)
    if flags & 0x2000000:
        unhandled &= ~0x2000000
        rotation_origin = [0.0, 0.0, 0.0]

    if flags & 0x40000:
        unhandled &= ~0x40000
        if rp != len(payload):
            a, d = struct.unpack_from("<hh", payload, rp)
            rp += 4
            transform.a = a / 32768.0
            transform.d = d / 32768.0
            scale_set = True
            matrix_parts["scale_fine"] = True
    if flags & 0x80000:
        unhandled &= ~0x80000
        b, c = struct.unpack_from("<hh", payload, rp)
        rp += 4
        transform.b = b / 32768.0
        transform.c = c / 32768.0
        rotate_set = True
        matrix_parts["rotate_fine"] = True
    if flags & 0x100000:
        unhandled &= ~0x100000
        rp += 2

    if rp & 3:
        rp += 4 - (rp & 3)

    if flags & 0x8000000:
        unhandled &= ~0x8000000
        transform.tz = struct.unpack_from("<i", payload, rp)[0] / 20.0
        rp += 4
    if flags & 0x10000000:
        unhandled &= ~0x10000000
        ints = struct.unpack_from("<iiiiiiiii", payload, rp)
        rp += 36
        f = [x / 1024.0 for x in ints]
        if not scale_set:
            transform.a, transform.d = f[0], f[4]
        if not rotate_set:
            transform.b, transform.c = f[1], f[3]
        transform.a13, transform.a23 = f[2], f[5]
        transform.a31, transform.a32, transform.a33 = f[6], f[7], f[8]
        matrix_parts["matrix3d"] = True

    # skip remaining understood-but-unused option blocks conservatively
    if flags & 0x20000000:
        unhandled &= ~0x20000000
        rp += 4
    if flags & 0x800000000:
        unhandled &= ~0x800000000
        bitmask = struct.unpack_from("<I", payload, rp)[0]
        rp += 4
        for bit in range(32):
            if bitmask & (1 << bit):
                unk_flags, unk_size = struct.unpack_from("<HH", payload, rp)
                rp += 4
                chunk = ((((unk_flags & 0x10) | 0x8) >> 2) *
                         ((unk_flags & 1) + 1) * unk_size * 2)
                rp += chunk
    if flags & 0x1000000000:
        unhandled &= ~0x1000000000
        rp += 8
    if flags & 0x2000000000:
        unhandled &= ~0x2000000000
        rp += 6

    if rp & 3:
        rp += 4 - (rp & 3)

    # Bits 0x1 (update), 0x4 (transform), 0x8 (color) and 0x4000000
    # (3D projection) are consumed by the fields above; mask them like the
    # reference implementation does before reporting leftovers.
    unhandled &= ~0x400000D

    update = bool(flags & 0x1)
    projection = "affine" if (flags & 0x18000004) else "none"
    if flags & 0x4000000:
        projection = "perspective"

    return {
        "object_id": object_id,
        "depth": depth,
        "update": update,
        "source_tag_id": src_tag_id,
        "label_name": label_name,
        "movie_name": movie_name,
        "blend": blend,
        "blend_name": BLEND_NAMES.get(blend or 0, "blend_%d" % (blend or 0)),
        "transform": transform.as_dict(),
        "basis3d": f if matrix_parts["matrix3d"] else None,
        "matrix_parts": matrix_parts,
        "color_parts": color_parts,
        "rotation_origin": rotation_origin,
        "projection": projection,
        "mult_color": mult_color,
        "add_color": add_color,
        "color_present": color_set,
        "triggers": triggers,
        "has_transform": bool(flags & 0x18000004),
        "has_color": color_set,
        "has_blend": blend is not None,
        "has_rotation_origin": rotation_origin is not None,
        "unhandled_flags": unhandled,
        "consumed": rp,
        "payload_size": len(payload),
    }


class AFP:
    def __init__(self, ifs, name):
        self.ifs = ifs
        self.name = name
        self.raw = ifs.read_file("afp/" + name)
        bsi_name = "afp/bsi/" + name
        self.bsi = ifs.read_file(bsi_name) if bsi_name in ifs.files else b""
        self.data = descramble(self.raw, self.bsi)
        self._parse_header()

    def get_string(self, offset):
        if offset == 0:
            return ""
        return self.strings[offset]

    def _parse_header(self):
        d = self.data
        magic, length, version, nameoff, flags, left, right, top, bottom = \
            struct.unpack_from("<4sIHHIHHHH", d, 0)
        if length != len(d):
            raise ValueError("AFP length mismatch %d != %d" % (length, len(d)))
        if version != 0x200:
            raise ValueError("unsupported AP2 version %#x" % version)
        self.data_version = magic[0]
        self.container_version = magic[0]
        self.rect = (left, right, top, bottom)
        self.flags = flags
        if flags & 0x2:
            self.fps = struct.unpack_from("<i", d, 24)[0] / 1024.0
        else:
            self.fps = struct.unpack_from("<f", d, 24)[0]
        self.background_color = None
        if flags & 0x1:
            rgba = struct.unpack_from("<I", d, 28)[0]
            self.background_color = [rgba & 0xFF, (rgba >> 8) & 0xFF,
                                     (rgba >> 16) & 0xFF, (rgba >> 24) & 0xFF]

        sto, sts = struct.unpack_from("<II", d, 48)
        self.string_table_offset, self.string_table_size = sto, sts
        self.data, self.strings = descramble_stringtable(d, sto, sts)
        self.exported_name = self.get_string(nameoff)

        self.exported_tags = {}
        n = struct.unpack_from("<H", d, 32)[0]
        ao = struct.unpack_from("<I", d, 40)[0]
        for i in range(n):
            aid, so = struct.unpack_from("<HH", d, ao + 4 * i)
            self.exported_tags[self.get_string(so)] = aid

        self.imported_tags = {}
        ic = struct.unpack_from("<h", d, 34)[0]
        io = struct.unpack_from("<I", d, 44)[0]
        ido = io + 4 * ic
        for i in range(ic):
            sw, cnt = struct.unpack_from("<HH", d, io + 4 * i)
            source = self.get_string(sw)
            for j in range(cnt):
                aid, so = struct.unpack_from("<HH", d, ido + 4 * j)
                self.imported_tags[aid] = (source, self.get_string(so))
            ido += 4 * cnt

        self.tags, self.frames, self.labels = self._parse_tags_at(
            d, struct.unpack_from("<I", d, 36)[0])

    def _parse_tags_at(self, blob, base):
        """Parse a nested sprite tag table (bemaniutils __parse_tags)."""
        (nr_flags, nr_count, frame_count, tag_count,
         nr_off, frame_off, tags_off) = struct.unpack_from("<HHIIIII", blob, base)
        nr_off += base
        frame_off += base
        tags_off += base
        frames = []
        for i in range(frame_count):
            v = struct.unpack_from("<I", blob, frame_off + 4 * i)[0]
            frames.append({"start": v & 0xFFFFF, "count": (v >> 20) & 0xFFF})
        labels = {}
        for i in range(nr_count):
            fr, so = struct.unpack_from("<HH", blob, nr_off + 4 * i)
            labels[self.get_string(so)] = fr
        tags = []
        p = tags_off
        for i in range(tag_count):
            v = struct.unpack_from("<I", blob, p)[0]
            tid = (v >> 22) & 0x3FF
            size = v & 0x3FFFFF
            payload = blob[p + 4:p + 4 + size]
            tag = Tag(tid, size, payload)
            tag.extra["index"] = i
            if tid == TAG_SHAPE:
                unk, sid = struct.unpack_from("<HH", payload, 0)
                tag.extra.update({"unknown": unk, "shape_id": sid,
                                  "reference": "%s_shape%d" % (self.exported_name, sid)})
            elif tid == TAG_DEFINE_SPRITE:
                spr_flags, sid = struct.unpack_from("<HH", payload, 0)
                sub = struct.unpack_from("<I", payload, 4)[0] if (spr_flags & 1) else 4
                st, sf, sl = self._parse_tags_at(payload, sub)
                tag.extra.update({"sprite_id": sid, "sprite_flags": spr_flags,
                                  "tags": st, "frames": sf, "labels": sl})
            elif tid == TAG_PLACE_OBJECT:
                tag.extra.update(parse_place_object(payload, self))
            elif tid == TAG_REMOVE_OBJECT:
                oid, depth = struct.unpack_from("<HH", payload, 0)
                tag.extra.update({"object_id": oid, "depth": depth})
            elif tid == TAG_DO_ACTION:
                tag.extra.update({"bytecode_hex": payload.hex()})
            elif tid == TAG_PLACE_CAMERA:
                # libafp 0x10045dc0: the two fields independently update the depth camera.
                flags, depth = struct.unpack_from("<HH", payload)
                if flags & ~3 or len(payload) != 4 + 12 * bool(flags & 1) + 4 * bool(flags & 2):
                    raise ValueError(f"unsupported camera record {flags:#x}/{len(payload)}")
                tag.extra.update({
                    "depth": depth,
                    "position": [v / 20 for v in struct.unpack_from("<3i", payload, 4)]
                    if flags & 1 else None,
                    "focal_length": struct.unpack_from("<i", payload, len(payload) - 4)[0] / 20
                    if flags & 2 else None,
                })
            else:
                tag.extra.update({"raw_hex": payload.hex()})
            tags.append(tag)
            p += ((size + 3) & ~3) + 4
        return tags, frames, labels
