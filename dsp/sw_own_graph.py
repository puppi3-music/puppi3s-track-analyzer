"""SW's weightless graph and tensor map (2.1 stems, stage 2-6: the own file). SW (BS-RoFormer, BS-Rofo-SW-Fixed.ckpt)
has no licence, so we never host or download its weights: the app ships its graph without them, and builds the full
model from the user's own copy of the checkpoint (crates/library/src/own_model.rs).

    python -I dsp/sw_own_graph.py SW.onnx SW.ckpt [OUT]     (OUT defaults to resources/stems/sw-own-1)

SW.onnx is dsp/roformer_export.py's export of SW (with its .json sidecar beside it); SW.ckpt the checkpoint it was made
from. Writes into OUT:
  sw.graph.onnx  the ONNX model without its initializers, its graph field written last (a valid ONNX file on its own)
  sw.json        the export's sidecar
  sw.map.tsv     one line per initializer, in the graph's order: name, dims, the byte offset of its float32 data in
                 the checkpoint file, and "T" when the checkpoint holds it transposed (2-D, [dims[1], dims[0]])
The map's header pins the checkpoint (size, sha256) and the finished model's sha256.

Checked 2026-12-17: each of SW's 1916 initializers is a checkpoint tensor's bytes, or a plain 2-D transpose of them
(torch.onnx folds Linear weights' transposes); none is computed from the weights. The checkpoint is a PyTorch zip
with every entry stored (not deflated), so each tensor's float32 bytes sit in the file as they are: the app reads
them at fixed offsets once the file's sha256 matches, and never unpickles anything.

The graph's time attention is split by band (split_time_attention) before it is written: ONNX Runtime's CPU run
then peaks at 7.9 GB instead of 9.7 (15 s of a track, --both; logs/stems21/phase2-plan.md "SW CPU memory probe"),
with byte-identical stems and the same speed. The export itself stays as it is.

The finished model the app writes (and this script, to pin its sha256):
  sw.graph.onnx[:graph_at - header] + field 7 header with the new length + graph bytes + one initializer field
  (GraphProto field 5) per map line: TensorProto {dims (1, one varint each: proto2, unpacked), data_type (2) = 1
  (FLOAT), name (8), raw_data (9)}, the field order protobuf's own serializer uses.
Needs onnx and onnxruntime (the stems venv, logs/stems21/venv).
"""

import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

import numpy as np
import onnx
from onnx import helper, numpy_helper, shape_inference

# Bands per time-attention group. 1, 2 and 8 all gave the same bytes; 2 kept the speed with ONNX Runtime's arena
# (7.9 GB, 445 s per minute of audio vs 9.7 GB, 441-466 as exported).
ATTN_GROUP = 2


def split_time_attention(m, frames, group):
    """Splits each time attention (batch = bands, sequence = the chunk's frames) into groups of `group` bands, in place.

    The export computes softmax(q*s1 @ (k^T)*s2) @ v over all bands at once: its [bands, heads, frames, frames]
    scores and their softmax (2.5 GB each for SW) are both alive. Here q, k (after RoPE) and v are split along the band
    axis before the scales, and each group gets the export's own chain Mul(q, s1), Transpose(k), Mul(kT, s2), MatMul,
    Softmax, MatMul, so ONNX Runtime fuses each group into the same FusedMatMul(transB, alpha) as the whole: same
    arithmetic, element for element. A Concat joins the groups under the original output's name. The split sizes are
    a Constant node, so every initializer stays a checkpoint tensor. Gives the number of attentions split and the
    number of groups each got (0, 0: none found)."""
    g = m.graph
    assert len({n.name for n in g.node}) == len(g.node), 'node names must be unique'
    assert not any(n.name.startswith('time_attn') for n in g.node), 'already split'
    inf = shape_inference.infer_shapes(m, data_prop=True).graph
    shp = {v.name: [x.dim_value for x in v.type.tensor_type.shape.dim] for v in inf.value_info}

    def attr(n, name, default=None):
        return next((helper.get_attribute_value(a) for a in n.attribute if a.name == name), default)

    sms = [n.name for n in g.node if n.op_type == 'Softmax' and len(shp.get(n.output[0], [])) == 4
           and shp[n.output[0]][2:] == [frames, frames]]
    if not sms:
        return 0, 0
    bands = shp[next(n for n in g.node if n.name == sms[0]).output[0]][0]
    sizes = [group] * (bands // group) + ([bands % group] if bands % group else [])
    g.node.insert(0, helper.make_node('Constant', [], ['time_attn_split'], name='time_attn_split',
                                      value=numpy_helper.from_array(np.array(sizes, np.int64))))
    for k_, sm_name in enumerate(sms):
        # fresh maps for each block: the node list is rebuilt after each one
        nodes = list(g.node)
        prod = {o: n for n in nodes for o in n.output}
        cons = {}
        for n in nodes:
            for i in n.input:
                cons.setdefault(i, []).append(n)
        sm = next(n for n in nodes if n.name == sm_name)
        qk = prod[sm.input[0]]
        (av,) = cons[sm.output[0]]
        mq, mk = prod[qk.input[0]], prod[qk.input[1]]
        tk = prod[mk.input[0]]
        assert [x.op_type for x in (qk, av, mq, mk, tk)] == ['MatMul', 'MatMul', 'Mul', 'Mul', 'Transpose'], sm.name
        axis = attr(sm, 'axis', -1)
        assert av.input[0] == sm.output[0] and axis in (-1, 3), (sm.name, axis)
        for out, user in ((qk.output[0], sm), (mq.output[0], qk), (mk.output[0], qk), (tk.output[0], mk)):
            assert [c.name for c in cons[out]] == [user.name], (out, [c.name for c in cons[out]])
        q, s1 = mq.input
        k, s2 = tk.input[0], mk.input[1]
        v = av.input[1]
        assert shp[q] == shp[k] == shp[v] and shp[q][0] == bands and shp[q][2] == frames, (shp[q], shp[k], shp[v])
        # one-value scales ([] or [1]): the same for every band
        assert all(len(shp[x]) <= 1 and int(np.prod(shp[x])) == 1 for x in (s1, s2)), (shp[s1], shp[s2])
        perm = list(attr(tk, 'perm'))
        assert perm == [0, 1, 3, 2], perm
        p = f'time_attn{k_}'
        new, parts = [], {}
        for name, x in (('q', q), ('k', k), ('v', v)):
            parts[name] = [f'{p}_{name}{i}' for i in range(len(sizes))]
            new.append(helper.make_node('Split', [x, 'time_attn_split'], parts[name], name=f'{p}_split_{name}', axis=0))
        joined = []
        for i in range(len(sizes)):
            def t(s):
                return f'{p}_{s}{i}'
            new += [helper.make_node('Mul', [parts['q'][i], s1], [t('qs')], name=t('mq')),
                    helper.make_node('Transpose', [parts['k'][i]], [t('kt')], name=t('tk'), perm=perm),
                    helper.make_node('Mul', [t('kt'), s2], [t('ks')], name=t('mk')),
                    helper.make_node('MatMul', [t('qs'), t('ks')], [t('s')], name=t('qk')),
                    helper.make_node('Softmax', [t('s')], [t('a')], name=t('sm'), axis=axis),
                    helper.make_node('MatMul', [t('a'), parts['v'][i]], [t('o')], name=t('av'))]
            joined.append(t('o'))
        new.append(helper.make_node('Concat', joined, [av.output[0]], name=f'{p}_concat', axis=0))
        gone = {n.name for n in (tk, mq, mk, qk, sm, av)}
        first = min(i for i, n in enumerate(g.node) if n.name in gone)
        kept = [n for n in g.node if n.name not in gone]
        # after the first removed node and after whatever makes q, k, v and the scales (v's may come later)
        order = {n.name: i for i, n in enumerate(kept)}
        at = max([first] + [order[prod[x].name] + 1 for x in (q, k, v, s1, s2) if x in prod])
        rebuilt = onnx.GraphProto()
        rebuilt.node.extend(kept[:at] + new + kept[at:])  # copies, while the old list is still whole
        g.ClearField('node')
        g.node.extend(rebuilt.node)
    return len(sms), len(sizes)


def varint(n):
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def field(num, payload):
    """A length-delimited field (wire type 2)."""
    return varint(num << 3 | 2) + varint(len(payload)) + payload


def tensor_proto(name, dims, raw):
    b = b''.join(varint(1 << 3) + varint(d) for d in dims)
    b += varint(2 << 3) + varint(1)
    b += field(8, name.encode())
    b += field(9, raw)
    return b


def finished(graph_file, graph_at, graph_len, lines, read):
    """The full model's bytes, built as the app builds them."""
    g = graph_file[graph_at:graph_at + graph_len]
    head = graph_file[:graph_at - len(varint(7 << 3 | 2)) - len(varint(graph_len))]
    inits = b''.join(field(5, tensor_proto(n, d, read(d, off, t))) for n, d, off, t in lines)
    body = g + inits
    return head + varint(7 << 3 | 2) + varint(len(body)) + body


def main():
    onnx_path, ckpt_path = Path(sys.argv[1]), Path(sys.argv[2])
    out = Path(sys.argv[3]) if len(sys.argv) > 3 else Path('resources/stems/sw-own-1')
    out.mkdir(parents=True, exist_ok=True)
    ck = ckpt_path.read_bytes()
    ck_sha = hashlib.sha256(ck).hexdigest()
    m = onnx.load(str(onnx_path))
    frames = json.loads(onnx_path.with_suffix('.json').read_text())['input']['shape'][1]
    blocks, groups = split_time_attention(m, frames, ATTN_GROUP)
    assert blocks, 'no time attention found'

    # Every stored zip entry's data offset, and a hash of each one's bytes: most tensors are a whole storage.
    import zipfile
    z = zipfile.ZipFile(ckpt_path)
    whole = {}
    for info in z.infolist():
        assert info.compress_type == zipfile.ZIP_STORED, info.filename
        if '/data/' not in info.filename:
            continue
        n, x = int.from_bytes(ck[info.header_offset + 26:info.header_offset + 28], 'little'), \
            int.from_bytes(ck[info.header_offset + 28:info.header_offset + 30], 'little')
        at = info.header_offset + 30 + n + x
        whole[hashlib.sha1(ck[at:at + info.file_size]).digest()] = at

    def locate(raw):
        at = whole.get(hashlib.sha1(raw).digest())
        if at is None:  # a view into a bigger storage
            at = ck.find(raw)
            assert at >= 0
        assert ck[at:at + len(raw)] == raw
        return at

    lines = []
    for t in m.graph.initializer:
        a = numpy_helper.to_array(t)
        assert a.dtype == np.float32, (t.name, a.dtype)
        raw = a.astype('<f4').tobytes()
        tr = False
        try:
            off = locate(raw)
        except AssertionError:
            assert a.ndim == 2, t.name
            off, tr = locate(np.ascontiguousarray(a.T).astype('<f4').tobytes()), True
        assert '\t' not in t.name and '\n' not in t.name
        lines.append((t.name, list(a.shape), off, tr))

    del m.graph.initializer[:]
    g = m.graph.SerializeToString()
    m.ClearField('graph')
    graph_file = m.SerializeToString() + varint(7 << 3 | 2) + varint(len(g)) + g
    graph_at = len(graph_file) - len(g)

    def read(dims, off, tr):
        n = int(np.prod(dims))
        a = np.frombuffer(ck, '<f4', n, off)
        return np.ascontiguousarray(a.reshape(dims[::-1]).T).tobytes() if tr else a.tobytes()

    full = finished(graph_file, graph_at, len(g), lines, read)
    full_sha = hashlib.sha256(full).hexdigest()

    # The finished model has to be the export, initializer for initializer, and ONNX Runtime has to load it.
    back = onnx.load_from_string(full)
    orig = onnx.load(str(onnx_path))
    assert len(back.graph.initializer) == len(orig.graph.initializer)
    for x, y in zip(back.graph.initializer, orig.graph.initializer):
        assert x.name == y.name and np.array_equal(numpy_helper.to_array(x), numpy_helper.to_array(y)), x.name
    # The nodes: the export's, in its order, less each time attention's 6, plus the split's own (all named time_attn*)
    kept = [n for n in back.graph.node if not n.name.startswith('time_attn')]
    names = {n.name for n in kept}
    assert [n for n in orig.graph.node if n.name in names] == kept
    dropped = Counter(n.op_type for n in orig.graph.node if n.name not in names)
    assert dropped == Counter(Transpose=blocks, Mul=2 * blocks, MatMul=2 * blocks, Softmax=blocks), dropped
    assert len(back.graph.node) - len(kept) == 1 + blocks * (3 + 6 * groups + 1)
    onnx.checker.check_model(back)  # nodes in topological order among others
    import onnxruntime as ort
    ort.InferenceSession(full, providers=['CPUExecutionProvider'])

    (out / 'sw.graph.onnx').write_bytes(graph_file)
    (out / 'sw.json').write_bytes(onnx_path.with_suffix('.json').read_bytes())
    with open(out / 'sw.map.tsv', 'w', newline='\n') as f:
        f.write('# SW own file: dsp/sw_own_graph.py. name, dims, offset in the checkpoint, T = stored transposed\n')
        f.write(f'#ckpt_size\t{len(ck)}\n#ckpt_sha256\t{ck_sha}\n#graph_at\t{graph_at}\n#graph_len\t{len(g)}\n')
        f.write(f'#onnx_size\t{len(full)}\n#onnx_sha256\t{full_sha}\n')
        for n, d, off, tr in lines:
            f.write(f"{n}\t{','.join(map(str, d))}\t{off}\t{'T' if tr else '-'}\n")
    print(f'time attention: {blocks} split into {groups} groups of up to {ATTN_GROUP} bands')
    print(f'{len(lines)} initializers ({sum(t for *_, t in lines)} transposed); graph {len(graph_file)} B')
    print(f'checkpoint {len(ck)} B sha256 {ck_sha}')
    print(f'finished model {len(full)} B sha256 {full_sha}')


if __name__ == '__main__':
    main()
