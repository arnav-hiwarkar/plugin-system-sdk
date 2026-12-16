//! Map logical nodes to scratch registers after validation and control binding.
//! Admission always uses the original declaration, including unused and repeated work.

use super::{Field, MAX_NODES, Node};

#[derive(Clone, Copy)]
pub(super) struct Layout {
    slots: [u8; MAX_NODES],
    pub count: usize,
    pub active: u128,
    pub varying: u128,
    pub per_lane: u128,
}

impl Layout {
    pub fn new(nodes: &[Node], live: u128, independent: u128) -> Self {
        let mut plan = Self { slots: [0; MAX_NODES], count: 0, active: 0, varying: 0, per_lane: 0 };
        let mut keys = [None; MAX_NODES];
        for (i, &node) in nodes.iter().enumerate() {
            if live & (1 << i) == 0 {
                continue;
            }
            let (args, len) = node.inputs();
            let mut parents = 0u128;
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
        let mut pinned = 0u128;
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

/// Static upper bounds for a CPU evaluation. Rebindable plans keep constants independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanCost {
    pub registers: usize,
    pub scratch_bytes: usize,
    pub invariant: usize,
    pub per_lane: usize,
    pub unused: usize,
    pub shared: usize,
}

impl Field {
    fn editable_layout(&self, info: super::FieldInfo) -> Layout {
        let constants =
            self.nodes.iter().enumerate().fold(0u128, |mask, (i, n)| if matches!(n, Node::Constant(_)) { mask | (1u128 << i) } else { mask });
        Layout::new(&self.nodes, info.live, constants)
    }

    /// Computes the register footprint without allocating a row or reading media.
    pub fn plan_cost(&self) -> Result<PlanCost, &'static str> {
        let info = self.info()?;
        let plan = if self.uses_time() || self.uses_meter() || self.has_outputs() {
            Layout::new(&self.nodes, info.live, 0)
        } else {
            self.editable_layout(info)
        };
        let live = info.live.count_ones() as usize;
        Ok(PlanCost {
            registers: plan.count,
            scratch_bytes: plan.count * size_of::<super::Block>(),
            invariant: (plan.active & !plan.varying).count_ones() as usize,
            per_lane: (plan.active & plan.per_lane).count_ones() as usize,
            unused: self.nodes.len() - live - usize::from(self.has_outputs()),
            shared: live - plan.count,
        })
    }

    pub(super) fn matches_graph(&self, graph: &[Node]) -> bool {
        graph.len() == self.nodes.len()
            && graph.iter().zip(&self.nodes).all(|(a, b)| matches!((a, b), (Node::Constant(_), Node::Constant(_))) || a == b)
    }
}

/// A single topology and scratch arena for a held selection. Values are rebound on every call.
#[derive(Default)]
pub struct PortraitPlan {
    graph: Vec<Node>,
    layout: Option<Layout>,
    registers: Vec<super::Block>,
}

impl PortraitPlan {
    pub fn bind<'a>(&mut self, field: &'a Field, width: usize, height: usize) -> Result<super::Kernel<'a>, &'static str> {
        if field.uses_time() || field.uses_meter() || field.has_outputs() {
            return Err("Portrait requires one RGB output without time or frame signals.");
        }
        let info = field.admitted(width, height)?;
        let layout = match self.layout {
            Some(layout) if field.matches_graph(&self.graph) => layout,
            _ => {
                let layout = field.editable_layout(info);
                self.layout = Some(layout);
                self.graph.clone_from(&field.nodes);
                layout
            }
        };
        let mut registers = std::mem::take(&mut self.registers);
        registers.try_reserve_exact(layout.count.saturating_sub(registers.len())).map_err(|_| "Could not reserve field registers.")?;
        registers.resize(layout.count, [[0.0; 3]; super::LANES]);
        Ok(field.bind_layout([width, height], info, &field.nodes, layout, registers))
    }

    /// All live registers are overwritten before any read on the next bind.
    pub fn recycle(&mut self, kernel: super::Kernel<'_>) {
        self.registers = kernel.registers;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_constants_can_diverge_on_a_reused_plan() {
        let mut plan = PortraitPlan::default();
        let mut f =
            Field { version: 1, nodes: vec![Node::Source, Node::Constant([0.5; 3]), Node::Constant([0.5; 3]), Node::Sub(1, 2), Node::Add(0, 3)] };
        assert_eq!(f.plan_cost().unwrap().registers, 5);
        let mut row = [[0.125; 3]; 3];
        let mut k = plan.bind(&f, 3, 1).unwrap();
        k.row(0, &mut row).unwrap();
        plan.recycle(k);
        f.nodes[1] = Node::Constant([0.75; 3]);
        let mut k = plan.bind(&f, 3, 1).unwrap();
        k.row(0, &mut row).unwrap();
        assert_eq!(row, [[0.375; 3]; 3]);
        plan.recycle(k);
        f.nodes[3] = Node::Sub(2, 1);
        let mut k = plan.bind(&f, 3, 1).unwrap();
        k.row(0, &mut row).unwrap();
        assert_eq!(row, [[0.125; 3]; 3]);
    }
}
