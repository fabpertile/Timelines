"""Dev-time helper: serialise template.aaf (from make_template.py) into the
binary blob embedded by the Rust AAF writer (crates/timelines/assets/template.bin).

Skips the parts the Rust writer generates itself: Header properties,
IdentificationList, ContentStorage and the weak-reference table (which is
stored separately at the start of the blob so Rust can append to it).

Blob layout (little endian):
  b"O2AT" u32 version
  u16 n_paths, then per path: u16 n_pids, n_pids * u16      (weakref table)
  u32 n_entries, then per entry:
     u8 kind (0 storage, 1 stream) u16 len + utf8 path, 16 bytes clsid (bytes_le),
     u32 len + data (streams only)
"""
import sys, struct
import aaf2

src, dst = sys.argv[1], sys.argv[2]
SKIP_PREFIX = ('/Header-2/Content-3b03', '/Header-2/Identifi-ionList-3b06')
SKIP_EXACT = ('/Header-2/properties', '/referenced properties')

out = bytearray(b"O2AT") + struct.pack('<I', 1)
with aaf2.open(src, 'r') as f:
    table = f.weakref_table
    out += struct.pack('<H', len(table))
    for path in table:
        out += struct.pack('<H', len(path)) + struct.pack('<%dH' % len(path), *path)
    entries = []
    def walk(d):
        for e in sorted(f.cfb.listdir(d), key=lambda x: x.name):
            p = e.path()
            if p in SKIP_EXACT or p.startswith(SKIP_PREFIX):
                continue
            clsid = bytes(e.class_id.bytes_le) if e.class_id else bytes(16)
            if e.type == 'stream':
                data = bytes(e.open('r').read())
                entries.append((1, p, clsid, data))
            else:
                entries.append((0, p, clsid, b''))
                walk(e)
    walk(f.cfb.find('/'))
    out += struct.pack('<I', len(entries))
    for kind, p, clsid, data in entries:
        pb = p.encode('utf-8')
        out += struct.pack('<BH', kind, len(pb)) + pb + clsid
        if kind == 1:
            out += struct.pack('<I', len(data)) + data
open(dst, 'wb').write(out)
print("entries", len(entries), "bytes", len(out), "weakref paths", table)
