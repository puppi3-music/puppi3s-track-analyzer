//! A small ONNX model written by hand (onnx.proto's ModelProto, protobuf's wire format), for tests and the CI smoke
//! check: real models are 40-175 MB and downloaded, a stand-in with the same inputs and outputs is a few hundred
//! bytes. Float tensors with fixed shapes only; opset 17.
//!
//! ```
//! let mut g = accel::onnx::Graph::default();
//! g.input("x", &[1, 4]).constant("half", &[1], &[0.5]).node("Mul", &["x", "half"], &["y"]).output("y", &[1, 4]);
//! let bytes = g.model();
//! ```

/// One graph: its inputs and outputs (float32), constants and nodes, in the order given.
#[derive(Default)]
pub struct Graph {
    nodes: Vec<Vec<u8>>,
    constants: Vec<Vec<u8>>,
    inputs: Vec<Vec<u8>>,
    outputs: Vec<Vec<u8>>,
}

const FLOAT: u64 = 1;
const INT64: u64 = 7;

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// A varint field.
fn int(out: &mut Vec<u8>, field: u64, v: u64) {
    varint(out, field << 3);
    varint(out, v);
}

/// A length-delimited field (a string, bytes or a message).
fn bytes(out: &mut Vec<u8>, field: u64, b: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

/// ValueInfoProto: a float32 tensor of fixed shape.
fn value_info(name: &str, dims: &[usize]) -> Vec<u8> {
    let mut shape = vec![];
    for &d in dims {
        let mut dim = vec![];
        int(&mut dim, 1, d as u64); // dim_value
        bytes(&mut shape, 1, &dim);
    }
    let mut tensor = vec![];
    int(&mut tensor, 1, FLOAT); // elem_type
    bytes(&mut tensor, 2, &shape);
    let mut ty = vec![];
    bytes(&mut ty, 1, &tensor); // tensor_type
    let mut v = vec![];
    bytes(&mut v, 1, name.as_bytes());
    bytes(&mut v, 2, &ty);
    v
}

/// TensorProto with its values as raw little-endian bytes.
fn tensor(name: &str, dims: &[usize], data_type: u64, raw: Vec<u8>) -> Vec<u8> {
    let mut t = vec![];
    for &d in dims {
        int(&mut t, 1, d as u64);
    }
    int(&mut t, 2, data_type);
    bytes(&mut t, 8, name.as_bytes());
    bytes(&mut t, 9, &raw);
    t
}

impl Graph {
    pub fn input(&mut self, name: &str, dims: &[usize]) -> &mut Graph {
        self.inputs.push(value_info(name, dims));
        self
    }

    pub fn output(&mut self, name: &str, dims: &[usize]) -> &mut Graph {
        self.outputs.push(value_info(name, dims));
        self
    }

    /// A float32 constant (an initializer).
    pub fn constant(&mut self, name: &str, dims: &[usize], values: &[f32]) -> &mut Graph {
        assert_eq!(dims.iter().product::<usize>(), values.len(), "{name}: shape and values");
        self.constants.push(tensor(name, dims, FLOAT, values.iter().flat_map(|v| v.to_le_bytes()).collect()));
        self
    }

    /// An int64 constant, e.g. Unsqueeze's axes.
    pub fn constant_i64(&mut self, name: &str, values: &[i64]) -> &mut Graph {
        self.constants.push(tensor(name, &[values.len()], INT64, values.iter().flat_map(|v| v.to_le_bytes()).collect()));
        self
    }

    /// A node of the default domain, without attributes.
    pub fn node(&mut self, op: &str, inputs: &[&str], outputs: &[&str]) -> &mut Graph {
        let mut n = vec![];
        for i in inputs {
            bytes(&mut n, 1, i.as_bytes());
        }
        for o in outputs {
            bytes(&mut n, 2, o.as_bytes());
        }
        bytes(&mut n, 3, format!("n{}", self.nodes.len()).as_bytes());
        bytes(&mut n, 4, op.as_bytes());
        self.nodes.push(n);
        self
    }

    /// The graph alone (a GraphProto), its constants last: one more constant only adds bytes at the end.
    pub fn graph(&self) -> Vec<u8> {
        let mut g = vec![];
        for n in &self.nodes {
            bytes(&mut g, 1, n);
        }
        bytes(&mut g, 2, b"stand-in");
        for i in &self.inputs {
            bytes(&mut g, 11, i);
        }
        for o in &self.outputs {
            bytes(&mut g, 12, o);
        }
        for c in &self.constants {
            bytes(&mut g, 5, c);
        }
        g
    }

    /// The model's bytes (IR version 8, opset 17), ready for a session; they end with `graph`'s.
    pub fn model(&self) -> Vec<u8> {
        let mut opset = vec![];
        bytes(&mut opset, 1, b"");
        int(&mut opset, 2, 17);
        let mut m = vec![];
        int(&mut m, 1, 8); // ir_version
        bytes(&mut m, 2, b"track-analyzer stand-in");
        bytes(&mut m, 8, &opset);
        bytes(&mut m, 7, &self.graph());
        m
    }
}
