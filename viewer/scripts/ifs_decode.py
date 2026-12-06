"""Read AVS binary property trees, compressed images and AFP names from IFS archives."""

import hashlib
import os
import struct

MAGIC = 0x6CAD8F89
PROP_TAG = 0xA04200FF

NAME_ALPHABET = "0123456789:ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz"

# value size per node type (-1 = length-prefixed string, 0 = no value)
TYPE_SIZE = {
    0x00: 0, 0x01: 0, 0x02: 1, 0x03: 1, 0x04: 2, 0x05: 2, 0x06: 4, 0x07: 4,
    0x08: 8, 0x09: 8, 0x0A: -1, 0x0B: -1, 0x0C: 4, 0x0D: 4, 0x0E: 4, 0x0F: 8,
    0x10: 2, 0x11: 2, 0x12: 4, 0x13: 4, 0x14: 8, 0x15: 8, 0x16: 16, 0x17: 16,
    0x18: 8, 0x19: 16, 0x1A: 3, 0x1B: 3, 0x1C: 6, 0x1D: 6, 0x1E: 12, 0x1F: 12,
    0x20: 24, 0x21: 24, 0x22: 12, 0x23: 24, 0x24: 4, 0x25: 4, 0x26: 8,
    0x27: 8, 0x28: 16, 0x29: 16, 0x2A: 32, 0x2B: 32, 0x2C: 16, 0x2D: 32,
    0x2E: -1, 0x2F: 0, 0x30: 16, 0x31: 16, 0x32: 16, 0x33: 16, 0x34: 1,
    0x35: 2, 0x36: 3, 0x37: 4, 0x38: 16,
}


def decode_name(raw, nchars):
    """Decode the 6-bit packed node name.

    The reader (libavs 0x10009A10) walks the stored 32-bit words MSB-first.
    The stored bytes are the big-endian representation of those words.
    """
    words = [int.from_bytes(raw[k:k + 4].ljust(4, b"\0"), "big")
             for k in range(0, len(raw), 4)]
    bits = "".join(f"{w:032b}" for w in words)
    return "".join(NAME_ALPHABET[int(bits[i * 6:(i + 1) * 6], 2)]
                   for i in range(nchars))


class Node:
    __slots__ = ("type", "name", "children", "attrs", "value", "offset", "elem_type")

    def __init__(self, typ, name, offset):
        self.type = typ
        self.name = name
        self.children = []
        self.attrs = []
        self.value = None
        self.offset = offset
        self.elem_type = None

    def attr(self, name):
        for a in self.attrs:
            if a.name == name:
                return a.value.rstrip(b"\0") if isinstance(a.value, (bytes, bytearray)) else a.value
        return None

    def child(self, name):
        for c in self.children:
            if c.name == name:
                return c
        return None

    def __repr__(self):
        return f"<Node {self.name!r} type={self.type:#04x} value={self.value!r}>"


class BinaryXML:
    """Decoder for the AVS/Konami binary property tree used inside .ifs."""

    def __init__(self, data):
        self.data = data
        self.root = None
        self.order = []
        self.heap_end = 0

    def decode(self, start):
        d = self.data
        if struct.unpack_from(">I", d, start)[0] != PROP_TAG:
            raise ValueError("bad metadata tag at %#x" % start)
        tree_size = struct.unpack_from(">I", d, start + 4)[0]
        p = start + 8
        end = p + tree_size
        stack = []
        root = None

        def read_node():
            nonlocal p
            typ = d[p]
            p += 1
            if typ >= 0xFE:
                return typ, None
            n = d[p]
            p += 1
            nbytes = (n * 6 + 7) // 8
            name = decode_name(d[p:p + nbytes], n)
            p += nbytes
            return typ, name

        while p < end:
            typ, name = read_node()
            if typ == 0xFF:
                p += (-(p - (start + 8))) & 3
                break
            if typ == 0xFE:
                if not stack:
                    raise ValueError("unbalanced element tree")
                stack.pop()
                continue
            node = Node(typ, name, p)
            self.order.append(node)
            if typ == 0x2E:            # string attribute
                if not stack:
                    raise ValueError("attribute outside element")
                stack[-1].attrs.append(node)
            else:                       # element / value node
                if stack:
                    stack[-1].children.append(node)
                else:
                    if root is not None:
                        raise ValueError("multiple root nodes")
                    root = node
                stack.append(node)
        if p != end:
            raise ValueError("tree size mismatch: consumed %#x, expected %#x" % (p, end))
        if stack:
            raise ValueError("unclosed elements")
        self.root = root

        # value heap
        heap_size = struct.unpack_from(">I", d, p)[0]
        hp = p + 4
        hend = hp + heap_size
        for node in self.order:
            if node.type >= 0x40 and node.type != 0x2E:
                # array node: low 6 bits are the element type, value is
                # a u32 byte count followed by the raw element bytes.
                node.elem_type = node.type & 0x3F
                ln = struct.unpack_from(">I", d, hp)[0]
                hp += 4
                node.value = d[hp:hp + ln]
                hp += ln
                hp = (hp + 3) & ~3
                continue
            size = TYPE_SIZE.get(node.type)
            if size is None:
                raise ValueError("unknown node type %#x" % node.type)
            if size == 0:
                continue
            if size == -1:
                ln = struct.unpack_from(">I", d, hp)[0]
                hp += 4
                node.value = d[hp:hp + ln]
                hp += ln
                hp = (hp + 3) & ~3          # strings are 4-byte aligned
            else:
                node.value = d[hp:hp + size]
                hp += size
        if hp > hend:
            raise ValueError("value heap overflow")
        self.heap_end = hend
        return self.root


class LZ77:
    """AVS codec 0 sliding dictionary (libavs 0x1003fef0, init 0x100402f0)."""

    RING = 0x1000
    INIT_POS = 0x0FEE

    @staticmethod
    def decompress(data, out_size=None):
        ring = bytearray(LZ77.RING)
        wpos = LZ77.INIT_POS
        out = bytearray()
        pos = 0
        n = len(data)
        flags = 0
        while pos < n:
            if out_size is not None and len(out) >= out_size:
                break
            flags >>= 1
            if not (flags & 0x100):
                flags = (data[pos] | 0xFF00) & 0xFFFF  # 16-bit flag register
                pos += 1
            if flags & 1:
                if pos >= n:
                    break
                b = data[pos]
                pos += 1
                out.append(b)
                ring[wpos] = b
                wpos = (wpos + 1) & (LZ77.RING - 1)
            else:
                if pos + 1 >= n:
                    break
                word = (data[pos] << 8) | data[pos + 1]
                pos += 2
                off = word >> 4
                length = (word & 0xF) + 3
                if off == 0:
                    if out_size is None or len(out) >= out_size:
                        break
                    off = LZ77.RING
                src = (wpos - off) & (LZ77.RING - 1)
                for _ in range(length):
                    b = ring[src]
                    src = (src + 1) & (LZ77.RING - 1)
                    out.append(b)
                    ring[wpos] = b
                    wpos = (wpos + 1) & (LZ77.RING - 1)
        if out_size is not None:
            return bytes(out[:out_size])
        return bytes(out)


def fix_name(name):
    """Undo the .ifs filename mangling (_<digit> prefix, _E, __ escapes)."""
    if len(name) >= 2 and name[0] == "_" and name[1].isdigit():
        name = name[1:]
    name = name.replace("_E", ".")
    name = name.replace("__", "_")
    return name


class IFS:
    def __init__(self, data):
        self.data = data
        self.files = {}         # name -> dict(offset,size,time,data,compress)
        self.encoding = "ascii"
        self._parse()

    def _parse(self):
        d = self.data
        if len(d) < 0x24:
            raise ValueError("file too small")
        magic, version, version_crc, pack_time, hdr_size, data_index = \
            struct.unpack_from(">IHHIII", d, 0)
        if magic != MAGIC:
            raise ValueError("bad IFS magic %#x" % magic)
        if version ^ version_crc != 0xFFFF:
            raise ValueError("bad version checksum")
        self.version = version
        self.pack_time = pack_time
        self.header_hint = hdr_size
        self.header_offset = 20 if version == 1 else 36
        self.data_index = data_index
        if data_index > len(d) or data_index < self.header_offset:
            raise ValueError("data_index out of range")
        if version != 1:
            expect = d[20:36]
            actual = hashlib.md5(d[self.header_offset:data_index]).digest()
            if expect != actual:
                raise ValueError("metadata MD5 mismatch")
            self.header_md5 = expect

        bx = BinaryXML(d)
        root = bx.decode(self.header_offset)
        if root is None or root.name != "imgfs":
            raise ValueError("metadata root is not imgfs")
        self.root = root
        self.bx = bx
        self.payload_size = max(0, len(d) - data_index)

        # directory node -> list of raw file nodes, depth-first
        self._collect(root, "")

        # texturelist.xml / afplist.xml rename + compression info
        self._apply_texturelists()
        self._apply_afplists()

    def _collect(self, node, path):
        for child in node.children:
            name = fix_name(child.name)
            if child.type == 0x1E:
                off, size, ptime = struct.unpack(">III", child.value)
                if off + size > self.payload_size:
                    # tolerate a few broken archives: clamp is not silent
                    if off > self.payload_size:
                        continue
                    size = self.payload_size - off
                entry = {
                    "offset": off,
                    "size": size,
                    "time": ptime,
                    "compress": False,
                    "raw_name": child.name,
                }
                self.files[os.path.join(path, name)] = entry
            else:
                self._collect(child, os.path.join(path, name))

    def _read_region(self, entry):
        start = self.data_index + entry["offset"]
        return self.data[start:start + entry["size"]]

    def read_file(self, name):
        entry = self.files[name]
        data = self._read_region(entry)
        if entry["compress"] and len(data) >= 8:
            usize, csize = struct.unpack(">II", data[:8])
            if len(data) == csize + 8:
                data = LZ77.decompress(data[8:], usize)
            elif len(data) == csize:
                data = LZ77.decompress(data, usize)
        return data

    # ---- index files -------------------------------------------------
    def _decode_binxml_bytes(self, blob):
        try:
            bx = BinaryXML(blob)
            return bx.decode(0)
        except Exception:
            return None

    def _apply_texturelists(self):
        for name in list(self.files.keys()):
            if not name.endswith("texturelist.xml"):
                continue
            texdir = os.path.dirname(name)
            blob = self._read_region(self.files[name])
            root = self._decode_binxml_bytes(blob)
            if root is not None and root.name == "texturelist":
                compress = root.attr("compress")
                encoding = "ascii"
            else:
                # plain XML fallback
                txt = blob.split(b"\0")[0]
                if b"texturelist" not in txt:
                    continue
                compress = None
                if b'compress="avslz"' in txt:
                    compress = b"avslz"
                encoding = "ascii"
                root = None
            is_comp = (compress == b"avslz")
            if root is not None:
                for tex in root.children:
                    if tex.name != "texture":
                        continue
                    for image in tex.children:
                        if image.name != "image":
                            continue
                        iname = image.attr("name")
                        if not iname:
                            continue
                        iname = iname.decode(encoding) if isinstance(iname, bytes) else iname
                        iname = iname.split(" ")[0]
                        md5name = hashlib.md5(iname.encode(encoding)).hexdigest()
                        old = os.path.join(texdir, md5name)
                        new = os.path.join(texdir, iname)
                        if old in self.files:
                            e = self.files.pop(old)
                            e["compress"] = is_comp
                            e["real_name"] = new
                            self.files[new] = e
            else:
                import re
                for m in re.finditer(rb'<image\s+name="([^"]+)"', blob):
                    iname = m.group(1).split(b" ")[0].decode("ascii")
                    md5name = hashlib.md5(iname.encode("ascii")).hexdigest()
                    old = os.path.join(texdir, md5name)
                    new = os.path.join(texdir, iname)
                    if old in self.files:
                        e = self.files.pop(old)
                        e["compress"] = is_comp
                        e["real_name"] = new
                        self.files[new] = e

    def _apply_afplists(self):
        for name in list(self.files.keys()):
            if not name.endswith("afplist.xml"):
                continue
            afpdir = os.path.dirname(name)
            bsidir = os.path.join(afpdir, "bsi")
            geodir = os.path.join(os.path.dirname(afpdir), "geo")
            blob = self._read_region(self.files[name])
            root = self._decode_binxml_bytes(blob)
            pairs = []
            if root is not None and root.name == "afplist":
                for afp in root.children:
                    if afp.name != "afp":
                        continue
                    n = afp.attr("name")
                    if isinstance(n, bytes):
                        n = n.decode("ascii")
                    geo = afp.child("geo")
                    ids = []
                    if geo is not None and isinstance(geo.value, bytes):
                        esize = TYPE_SIZE.get(geo.elem_type, 1)
                        esize = max(1, esize)
                        for k in range(0, len(geo.value) - esize + 1, esize):
                            ids.append(int.from_bytes(geo.value[k:k + esize], "big"))
                    pairs.append((n, ids))
            else:
                import re
                for m in re.finditer(rb'<afp\s+name="([^"]+)"', blob):
                    pairs.append((m.group(1).decode("ascii"), []))
            for n, ids in pairs:
                md5name = hashlib.md5(n.encode("ascii")).hexdigest()
                for fixdir in (afpdir, bsidir):
                    old = os.path.join(fixdir, md5name)
                    new = os.path.join(fixdir, n)
                    if old in self.files:
                        self.files[new] = self.files.pop(old)
                for gid in ids:
                    gn = "%s_shape%d" % (n, gid)
                    md5g = hashlib.md5(gn.encode("ascii")).hexdigest()
                    old = os.path.join(geodir, md5g)
                    new = os.path.join(geodir, gn)
                    if old in self.files:
                        self.files[new] = self.files.pop(old)
