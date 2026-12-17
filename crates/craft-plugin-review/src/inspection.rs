//! Read-only checks on an explicitly approved, host-indexed list. No project handles.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_ITEMS: usize = 4096;
pub const MAX_LABEL_BYTES: usize = 4 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub duplicate_names: bool,
    pub empty_names: bool,
    pub hidden: bool,
    pub locked: bool,
    pub max_items: u16,
    pub max_pixels: u64,
}

impl Default for Rules {
    fn default() -> Self {
        Self { duplicate_names: true, empty_names: true, hidden: true, locked: false, max_items: 100, max_pixels: 3840 * 2160 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    pub label: &'a str,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub checked: usize,
    pub findings: Vec<Finding>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub index: Option<usize>,
    pub message: String,
}

impl Rules {
    pub fn validate(&self) -> Result<(), &'static str> {
        if usize::from(self.max_items) > MAX_ITEMS || self.max_pixels > 1_000_000_000 {
            return Err("Choose up to 4096 items and one billion pixels. Zero disables a size check.");
        }
        if !(self.duplicate_names || self.empty_names || self.hidden || self.locked || self.max_items > 0 || self.max_pixels > 0) {
            return Err("Choose at least one inspection rule.");
        }
        Ok(())
    }

    pub fn inspect(&self, size: [u32; 2], items: &[Item<'_>], mut cancelled: impl FnMut() -> bool) -> Result<Report, String> {
        self.validate()?;
        if size.contains(&0) || items.len() > MAX_ITEMS {
            return Err("Choose a nonempty canvas with at most 4096 items.".into());
        }
        let check = |cancelled: &mut dyn FnMut() -> bool| if cancelled() { Err("Inspection cancelled.") } else { Ok(()) };
        check(&mut cancelled)?;
        let mut labels = Vec::new();
        let mut remaining = MAX_LABEL_BYTES;
        let mut counts = BTreeMap::new();
        for item in items {
            check(&mut cancelled)?;
            remaining = remaining.checked_sub(item.label.len()).ok_or("Item labels exceed 4 MiB.")?;
            if self.duplicate_names {
                let key = item.label.trim().to_lowercase();
                if !key.is_empty() {
                    *counts.entry(key.clone()).or_insert(0usize) += 1;
                }
                labels.push(key);
            }
        }
        let mut findings = Vec::new();
        let pixels = u64::from(size[0]) * u64::from(size[1]);
        if self.max_pixels != 0 && pixels > self.max_pixels {
            findings.push(Finding { index: None, message: format!("Canvas has {pixels} pixels, above the {} pixel target.", self.max_pixels) });
        }
        if self.max_items != 0 && items.len() > usize::from(self.max_items) {
            findings.push(Finding { index: None, message: format!("{} items exceed the target of {}.", items.len(), self.max_items) });
        }
        for (index, item) in items.iter().enumerate() {
            check(&mut cancelled)?;
            let mut issues = Vec::with_capacity(3);
            if self.empty_names && item.label.trim().is_empty() {
                issues.push("Empty name");
            }
            if self.duplicate_names && counts.get(&labels[index]).is_some_and(|&n| n > 1) {
                issues.push("Duplicate name");
            }
            if self.hidden && !item.visible {
                issues.push("Hidden or disabled");
            }
            if self.locked && item.locked {
                issues.push("Locked");
            }
            if !issues.is_empty() {
                findings.push(Finding { index: Some(index), message: issues.join(" · ") });
            }
        }
        check(&mut cancelled)?;
        Ok(Report { checked: items.len(), findings })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Item<'static> = Item { label: " Résumé ", visible: true, locked: false };

    #[test]
    fn issues_keep_source_order_but_do_not_copy_labels() {
        let items = [A, Item { label: "  ", ..A }, Item { label: "RÉSUMÉ", visible: false, locked: true }];
        let report = Rules { max_items: 2, locked: true, ..Rules::default() }.inspect([4096, 2160], &items, || false).unwrap();
        assert_eq!(report.checked, 3);
        assert_eq!(report.findings.iter().map(|f| f.index).collect::<Vec<_>>(), [None, None, Some(0), Some(1), Some(2)]);
        assert_eq!(report.findings[4].message, "Duplicate name · Hidden or disabled · Locked");
        assert!(report.findings.iter().all(|f| !f.message.to_lowercase().contains("résumé")));
    }
    #[test]
    fn no_silent_truncation_or_partial_report() {
        let rules = Rules::default();
        let long = "x".repeat(MAX_LABEL_BYTES + 1);
        assert!(rules.inspect([1, 1], &[Item { label: &long, ..A }], || false).is_err());
        assert!(rules.inspect([1, 1], &vec![A; MAX_ITEMS + 1], || false).is_err());
        let mut polls = 0;
        assert!(
            rules
                .inspect([1, 1], &[A, A], || {
                    polls += 1;
                    polls == 5
                })
                .is_err()
        );
    }
    #[test]
    fn disabled_rules_do_not_collect_other_issues() {
        let mut rules = Rules { duplicate_names: false, empty_names: false, hidden: false, locked: true, max_items: 0, max_pixels: 0 };
        assert!(rules.inspect([u32::MAX; 2], &[A, A], || false).unwrap().findings.is_empty());
        rules.locked = false;
        assert!(rules.validate().is_err());
    }
}
