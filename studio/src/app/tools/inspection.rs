//! One display-only inspection per current tool. No live Review or grant survives a repaint.
use super::{Descriptor, Tool, inspect};

#[derive(Default)]
pub(super) struct Inspection {
    key: Vec<u8>,
    scratch: Vec<u8>,
    report: Option<Result<Descriptor, String>>,
}

impl Inspection {
    pub(super) fn current(&mut self, tool: &Tool) -> Result<&Descriptor, &str> {
        self.update(tool, inspect)
    }

    fn update(&mut self, tool: &Tool, compute: impl FnOnce(&Tool) -> Result<Descriptor, String>) -> Result<&Descriptor, &str> {
        // Tool equality treats signed zeroes as equal. Those still produce
        // different package digests. Compare the same JSON bytes as Tool::pack.
        self.scratch.clear();
        let encoded = serde_json::to_writer(&mut self.scratch, tool).is_ok() && self.scratch.len() <= super::MAX_BYTES;
        if !encoded || self.report.is_none() || self.key != self.scratch {
            self.key.clear();
            if encoded {
                std::mem::swap(&mut self.key, &mut self.scratch);
            }
            self.report = Some(compute(tool));
        }
        self.report.as_ref().expect("report initialized above").as_ref().map_err(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, starter};
    use super::*;

    #[test]
    fn painting_again_reuses_an_inert_report_and_changes_replace_it() {
        let mut tool = starter("surface", "org.example.inspection").unwrap();
        let mut view = Inspection::default();
        let original = view.current(&tool).unwrap().status.clone();
        assert!(!original.enabled);
        assert_eq!(view.update(&tool, |_| panic!("repacked unchanged tool")).unwrap().status, original);
        let id = std::mem::take(&mut tool.id);
        assert!(view.current(&tool).is_err());
        assert!(view.update(&tool, |_| panic!("rechecked unchanged error")).is_err());
        tool.id = id;
        tool.version[2] += 1;
        let changed = view.current(&tool).unwrap();
        assert_ne!(changed.status.digest, original.digest);
        assert_eq!(changed.status, inspect(&tool).unwrap().status);
        tool.command = Command::Lighting { key: 50., fill: 0., rim: 0., tint: [1.; 3], gloss: 0. };
        let positive = view.current(&tool).unwrap().status.digest.clone();
        let Command::Lighting { fill, .. } = &mut tool.command else { unreachable!() };
        *fill = -0.;
        let negative = view.current(&tool).unwrap();
        assert_ne!(positive, negative.status.digest);
        assert_eq!(negative.status, inspect(&tool).unwrap().status);
    }
}
