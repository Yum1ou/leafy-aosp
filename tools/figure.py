#!/usr/bin/env python3
"""Turns U²-Net-p (Apache-2.0, github.com/xuebinqin/U-2-Net; the ONNX file of
github.com/danielgatis/rembg) into what apps/host/src/figure.rs reads: a list
of steps and weights in half precision. Usage: figure.py u2netp.onnx
Needs onnx, onnxruntime, numpy."""
import struct, sys
from pathlib import Path
import numpy as np, onnx, onnxruntime as ort
from onnx import numpy_helper

model = onnx.load(sys.argv[1])
g = model.graph
sizes = [n.output[0] for n in g.node if n.op_type == "Resize"]
probe = onnx.ModelProto(); probe.CopyFrom(model)
for s in sizes:
    probe.graph.output.append(onnx.helper.make_empty_tensor_value_info(s))
s = ort.InferenceSession(probe.SerializeToString(), providers=["CPUExecutionProvider"])
got = dict(zip(sizes, (a.shape for a in s.run(sizes, {g.input[0].name: np.zeros((1, 3, 320, 320), np.float32)}))))
weights = {i.name: numpy_helper.to_array(i) for i in g.initializer}
made = {o: n for n in g.node for o in n.output}
want, order = {g.output[0].name}, []
for n in reversed(g.node):
    if n.output[0] in want and n.op_type in ("Conv", "Relu", "MaxPool", "Resize", "Concat", "Add", "Sigmoid"):
        order.append(n)
        want |= {n.input[0]} if n.op_type == "Resize" else {i for i in n.input if i not in weights}
order.reverse()
ids, steps, data = {g.input[0].name: 0}, [], []
def at(name):
    return ids.setdefault(name, len(ids))
for n in order:
    ins, a = [i for i in n.input if i not in weights], {x.name: list(x.ints) or x.i for x in n.attribute}
    if n.op_type == "Conv":
        w, b = weights[n.input[1]], weights[n.input[2]]
        assert a["dilations"][0] == a["pads"][0] or w.shape[2] == 1, a
        steps.append(["conv", at(n.output[0]), at(ins[0]), w.shape[1], w.shape[0], w.shape[2], a["dilations"][0]])
        data += [w.astype(np.float16).tobytes(), b.astype(np.float16).tobytes()]
    elif n.op_type == "MaxPool":
        steps.append(["pool", at(n.output[0]), at(ins[0])])
    elif n.op_type == "Resize":
        steps.append(["size", at(n.output[0]), at(ins[0]), got[n.output[0]][2], got[n.output[0]][3]])
    else:
        steps.append([{"Relu": "relu", "Concat": "join", "Add": "add", "Sigmoid": "sigmoid"}[n.op_type], at(n.output[0]), *(at(i) for i in ins)])
text = "\n".join(" ".join(map(str, s)) for s in steps).encode()
out = Path(__file__).resolve().parent.parent / "apps/host/assets/figure.bin"
out.parent.mkdir(exist_ok=True)
out.write_bytes(struct.pack("<I", len(text)) + text + b"".join(data))
print(len(steps), out.stat().st_size, sum(int(s[3]) * int(s[4]) * int(s[5]) ** 2 for s in steps if s[0] == "conv"))
