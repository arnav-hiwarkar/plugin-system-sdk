//! Map logical nodes to scratch registers after validation and control binding.
//! Admission always uses the original declaration, including unused and repeated work.

use super::{Field, MAX_NODES, Node};

pub(super) struct Layout {
    slots: [u8; MAX_NODES],
    pub count: usize,
    pub active: u32,
    pub varying: u32,
    pub per_lane: u32,
}

impl Layout {
    pub fn new(nodes: &[Node], live: u32, independent: u32) -> Self {
        let mut plan = Self { slots: [0; MAX_NODES], count: 0, active: 0, varying: 0, per_lane: 0 };
        let mut keys = [None; MAX_NODES];
        for (i, &node) in nodes.iter().enumerate() {
            if live & (1 << i) == 0 {
                continue;
            }
            let (args, len) = node.inputs();
            let mut parents = 0u32;
            for &r in &args[..len] {
                parents |= 1 << r;
            }
            let per_lane = matches!(node, Node::Source | Node::Position) || node.reads_raster() || node.reads_meter() || plan.per_lane & parents != 0;
            if per_lane {
                plan.per_lane |= 1 << i;
            }
            if per_lane || node == Node::Time || plan.varying & parents != 0 {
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
            let key = Some((std::mem::discriminant(&node), values));
            let keep = independent & (1 << i) != 0;
            let prior = if keep { None } else { keys[..plan.count].iter().position(|prior| *prior == key) };
            let slot = prior.unwrap_or_else(|| {
                let next = plan.count;
                if !keep {
                    keys[next] = key;
                }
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

impl Field {
    /// Give each live expression a compact index in first-use order, leaving unused nodes as None.
    /// Keep independently editable constants distinct even when their current values happen to match.
    /// A terminal Outputs node keeps its own index in the source, outside the scratch registers.
    pub fn compact_indices(&self, independent: impl IntoIterator<Item = u8>) -> Result<[Option<u8>; MAX_NODES], &'static str> {
        let info = self.info()?;
        let mut pinned = 0u32;
        for i in independent {
            if !matches!(self.nodes.get(usize::from(i)), Some(Node::Constant(_))) {
                return Err("Only a constant can hold an editable value.");
            }
            pinned |= 1 << i;
        }
        let plan = Layout::new(&self.nodes, info.live, pinned);
        let mut indices = std::array::from_fn(|i| (info.live & (1 << i) != 0).then_some(plan.slots[i]));
        if self.has_outputs() {
            indices[self.nodes.len() - 1] = Some(plan.count as u8);
        }
        Ok(indices)
    }
}
