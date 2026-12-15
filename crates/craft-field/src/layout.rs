//! Map logical nodes to scratch registers after validation and control binding.
//! Admission always uses the original declaration, including unused and repeated work.

use super::{MAX_NODES, Node};

pub(super) struct Layout {
    slots: [u8; MAX_NODES],
    pub count: usize,
    pub active: u32,
    pub varying: u32,
}

impl Layout {
    pub fn new(nodes: &[Node], live: u32) -> Self {
        let mut plan = Self { slots: [0; MAX_NODES], count: 0, active: 0, varying: 0 };
        let mut keys = [None; MAX_NODES];
        for (i, &node) in nodes.iter().enumerate() {
            if live & (1 << i) == 0 {
                continue;
            }
            let (args, len) = node.inputs();
            // Track variation by logical index even when another node does the work.
            // A rotation may depend on an aliased angle or axis.
            if matches!(node, Node::Source | Node::Position | Node::Original | Node::Mean | Node::Detail | Node::Slope | Node::Coverage)
                || args[..len].iter().any(|&r| plan.varying & (1 << r) != 0)
            {
                plan.varying |= 1 << i;
            }
            let mut values = [0_u32; 3];
            if let Node::Constant(rgb) = node {
                values = rgb.map(f32::to_bits);
            } else {
                for (out, &arg) in values.iter_mut().zip(&args[..len]) {
                    *out = u32::from(plan.slots[usize::from(arg)]);
                }
            }
            // Same operator and ordered inputs. Never reorder floating-point expressions.
            let key = Some((std::mem::discriminant(&node), values));
            let slot = keys[..plan.count].iter().position(|prior| *prior == key).unwrap_or_else(|| {
                let next = plan.count;
                keys[next] = key;
                plan.count += 1;
                plan.active |= 1 << i;
                next
            });
            plan.slots[i] = slot as u8;
        }
        plan
    }

    #[inline]
    pub fn slot(&self, index: u8) -> usize {
        usize::from(self.slots[usize::from(index)])
    }
}
