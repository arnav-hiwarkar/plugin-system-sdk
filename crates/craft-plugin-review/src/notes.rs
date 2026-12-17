//! Exchange only review text and exact sequence ticks. The host binds both ends.
use serde::{Deserialize, Serialize};

pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_NOTES: usize = 1024;
pub const SCHEMA_ID: &str = "craft.notes.1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub at: u64,
    pub duration: u64,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    schema: String,
    pub ticks_per_second: u64,
    pub notes: Vec<Note>,
}

pub fn digest(bytes: &[u8]) -> String {
    crate::package_digest(bytes)
}

impl Sheet {
    pub fn new(ticks_per_second: u64, notes: Vec<Note>) -> Result<Self, String> {
        let sheet = Self { schema: SCHEMA_ID.into(), ticks_per_second, notes };
        sheet.validate()?;
        Ok(sheet)
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("Choose a review sheet no larger than 1 MiB.".into());
        }
        if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
            return Err("Choose a JSON review sheet with named fields.".into());
        }
        let sheet: Self = serde_json::from_slice(bytes).map_err(|e| format!("Invalid review sheet. {e}"))?;
        sheet.validate()?;
        Ok(sheet)
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("Reduce the review range or comment lengths to fit 1 MiB.".into());
        }
        Ok(bytes)
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA_ID || !(1..=i64::MAX as u64).contains(&self.ticks_per_second) {
            return Err("Use craft.notes.1 with a positive signed tick rate.".into());
        }
        if !(1..=MAX_NOTES).contains(&self.notes.len()) {
            return Err(format!("Exchange 1–{MAX_NOTES} markers at a time."));
        }
        for (index, n) in self.notes.iter().enumerate() {
            if n.at.checked_add(n.duration).is_none_or(|end| end > i64::MAX as u64) {
                return Err(format!("Marker {} exceeds the sequence clock.", index + 1));
            }
            if n.title.len() > 1024
                || n.body.len() > 16_384
                || (n.title.trim().is_empty() && n.body.trim().is_empty())
                || n.title.chars().any(char::is_control)
                || n.body.chars().any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
            {
                return Err(format!("Check marker {}. Use a single-line title up to 1024 bytes and plain comments up to 16 KiB.", index + 1));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &[u8] = include_bytes!("../../../examples/notes/sequence.json");
    #[test]
    fn preserve_integer_time_and_review_text_without_author_or_link_fields() {
        let mut sheet = Sheet::read(EXAMPLE).unwrap();
        sheet.notes[0].at = (1 << 53) + 1;
        let bytes = sheet.write().unwrap();
        assert_eq!(Sheet::read(&bytes).unwrap(), sheet);
        assert_ne!(digest(EXAMPLE), digest(&bytes));
        let foreign = String::from_utf8(bytes).unwrap().replace("\"body\":", "\"url\":\"link\",\"body\":");
        assert!(Sheet::read(foreign.as_bytes()).is_err());
    }

    #[test]
    fn recheck_edited_fields_and_sizes() {
        let mut sheet = Sheet::read(EXAMPLE).unwrap();
        sheet.notes[0].at = i64::MAX as u64;
        sheet.notes[0].duration = 1;
        assert!(sheet.write().is_err());
        sheet.notes[0].at = 0;
        sheet.notes[0].title.push('\0');
        assert!(sheet.write().is_err());
        assert!(Sheet::new(0, vec![sheet.notes[1].clone()]).is_err());
        assert!(Sheet::new(1, vec![sheet.notes[1].clone(); MAX_NOTES + 1]).is_err());
        assert!(Sheet::read(&vec![b' '; MAX_BYTES + 1]).is_err());
    }
}
