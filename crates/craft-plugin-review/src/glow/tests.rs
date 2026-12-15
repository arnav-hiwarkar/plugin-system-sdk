use super::*;

const PIN: &str = "1111111111111111111111111111111111111111";

fn reference() -> Package {
    Package::encode("a.a", [0, 1, 0], PIN, &FINISHES).unwrap()
}

fn member() -> Vec<u8> {
    reference().bytes()[38..205].to_vec()
}

fn wrap(data: &[u8]) -> Vec<u8> {
    let (mut file, tail) = wrapper(data);
    file.extend(data);
    file.extend(tail);
    file
}

fn refusal(data: &[u8]) -> String {
    Package::read(&wrap(data), PIN).unwrap_err().to_string()
}

/// LD1 fixtures from START section 5, using the private test identity and revision.
#[test]
fn canonical_reference_files() {
    let all = reference();
    assert_eq!(all.bytes().len(), 281);
    assert_eq!(all.digest(), "cc4b72c9aa3ecf5af71432bbe1034b1a5abef06d808bda81d84f460bea4101da");
    let one = Package::encode("a.a", [0, 1, 0], PIN, &["exact"]).unwrap();
    assert_eq!(one.bytes().len(), 279);
    assert_eq!(one.digest(), "31e2721053deb879a03207e810ba64433fecfc01c612d8d2070c65e3aebb22e3");
}

#[test]
fn test_line_identifies_one_retained_package_without_trimming() {
    use ReceiptComparison::{Invalid, Match, Mismatch};
    let a = reference();
    let b = Package::encode(a.id(), a.version(), PIN, &["exact"]).unwrap();
    let line = format!("{} {SCHEMA_ID}", a.digest());
    assert_eq!(a.compare_test_line(&line), Match);
    assert_eq!(a.compare_test_line(&format!("{line}\n")), Match);
    assert_eq!(b.compare_test_line(&line), Mismatch);
    for suffix in ["2", "4294967295"] {
        assert_eq!(a.compare_test_line(&format!("{} craft.glow.strength.{suffix}", a.digest())), Mismatch);
    }
    for suffix in ["", "+1", "0", "01", "-1", "4294967296"] {
        assert_eq!(a.compare_test_line(&format!("{} craft.glow.strength.{suffix}", a.digest())), Invalid);
    }
    for invalid in [
        String::new(),
        a.digest().to_owned(),
        format!("{} {SCHEMA_ID}", a.digest().to_uppercase()),
        format!(" {line}"),
        format!("{line} "),
        line.replace(' ', "  "),
        line.replace(' ', "\t"),
        format!("{line}\r\n"),
        format!("{line}\n\n"),
        format!("{line}\n{line}"),
    ] {
        assert_eq!(a.compare_test_line(&invalid), Invalid);
    }
}

#[test]
fn all_subsets_round_trip_and_retain_their_own_bytes() {
    let id = format!("a.{}", "b".repeat(62));
    let pin = "abcdef01".repeat(5);
    let version = [u32::MAX, 256, 7];
    for mask in 1..8 {
        let finishes: Vec<_> = FINISHES.into_iter().enumerate().filter_map(|(i, f)| (mask & (1 << i) != 0).then_some(f)).collect();
        let package = Package::encode(&id, version, &pin, &finishes).unwrap();
        let mut input = package.bytes().to_vec();
        let read = Package::read(&input, &pin).unwrap();
        input.fill(0);
        assert_eq!(read.id(), id);
        assert_eq!(read.version(), version);
        assert_eq!(read.sdk_pin(), pin);
        assert_eq!(read.finishes(), finishes);
        assert_eq!(read.bytes(), package.bytes());
        let replay = Package::encode(read.id(), read.version(), read.sdk_pin(), read.finishes()).unwrap();
        assert_eq!(replay.bytes(), read.bytes());
    }
}

#[test]
fn identity_binds_every_variable_field() {
    let a = reference();
    for b in [
        Package::encode("a.b", a.version(), PIN, &FINISHES),
        Package::encode("a.a", [0, 1, 1], PIN, &FINISHES),
        Package::encode("a.a", a.version(), &"2".repeat(40), &FINISHES),
        Package::encode("a.a", a.version(), PIN, &FINISHES[..2]),
    ] {
        let b = b.unwrap();
        assert_ne!(a.digest(), b.digest());
        assert_ne!(a.bytes(), b.bytes());
    }
    assert!(Package::read(a.bytes(), &"2".repeat(40)).is_err());
    for id in ["org.storytold.test", "A.a", "abc", "a..b", &format!("a.{}", "x".repeat(63))] {
        assert!(Package::encode(id, a.version(), PIN, &FINISHES).is_err());
    }
    for pin in ["a".repeat(39), "a".repeat(41), "A".repeat(40), "g".repeat(40)] {
        assert!(Package::encode("a.a", a.version(), &pin, &FINISHES).is_err());
    }
    for finishes in [&[][..], &["exact", "exact"], &["PC255", "exact"], &["unknown"], &["exact"; 4]] {
        assert!(Package::encode("a.a", a.version(), PIN, finishes).is_err());
    }
}

#[test]
fn every_wrapper_byte_and_member_integrity_are_checked() {
    let a = reference();
    for offset in 0..a.bytes().len() {
        let mut input = a.bytes().to_vec();
        input[offset] ^= 1;
        assert!(Package::read(&input, PIN).is_err(), "{offset}");
        assert!(Package::read(&input[..offset], PIN).is_err());
    }
    let mut alternate = a.bytes().to_vec();
    for offset in [30, 251] {
        alternate[offset..offset + 8].copy_from_slice(b"other.v1");
    }
    assert!(Package::read(&alternate, PIN).is_err());
    for suffix in [&[0][..], a.bytes()] {
        assert!(Package::read(&[a.bytes(), suffix].concat(), PIN).is_err());
    }
}

#[test]
fn inner_lengths_and_names_are_bounded_before_identity() {
    let mut data = member();
    data[5] = b'2';
    let framing = GlowValidationError::Framing.to_string();
    for end in 0..data.len() {
        assert_eq!(refusal(&data[..end]), framing);
    }
    for (offset, value) in [(44, 0), (44, 65), (45, 0xff), (140, 255), (144, 33), (185, 0), (186, b'/'), (198, 1)] {
        let mut bad = data.clone();
        bad[offset - 38] = value;
        assert_eq!(refusal(&bad), framing);
    }
    data.push(0);
    assert_eq!(refusal(&data), framing);
    data.resize(MAX_DECLARATION, 0);
    data[195 - 38..199 - 38].copy_from_slice(&((MAX_DECLARATION - (199 - 38)) as u32).to_le_bytes());
    assert_eq!(refusal(&data), GlowValidationError::Shape("Glow2").to_string());
    data.push(0);
    assert_eq!(refusal(&data), framing);
}

#[test]
fn simultaneous_failures_obey_core_precedence() {
    use GlowValidationError::*;
    let mut data = member();
    data[162 - 38..166 - 38].copy_from_slice(&0.9f32.to_le_bytes());
    data[199 - 38] = 1;
    data[171 - 38] = 0;
    assert_eq!(refusal(&data[..data.len() - 1]), Framing.to_string());
    assert_eq!(refusal(&data), Unsupported { name: "blur", version: 0 }.to_string());
    data[171 - 38] = 1;
    assert_eq!(refusal(&data), Structure.to_string());
    data[199 - 38] = 0;
    assert_eq!(refusal(&data), "Expected bright threshold 0.8.");
    data[162 - 38..166 - 38].copy_from_slice(&0.8f32.to_le_bytes());
    assert_eq!(Package::read(&wrap(&data), PIN).unwrap().bytes(), reference().bytes());
}

#[test]
fn extras_are_framed_before_header_and_structure_checks() {
    use GlowValidationError::*;
    let mut data = member();
    data[144 - 38] = 4;
    data.extend(b"\x05smear\x02\0\0\0\0\0\0\0");
    assert_eq!(refusal(&data), Unknown { name: "smear", version: 2 }.to_string());
    data[45 - 38] = b'A';
    assert_eq!(refusal(&data), Identity.to_string());
    let mut data = member();
    data[195 - 38] = 7;
    data.push(0);
    assert_eq!(refusal(&data), Structure.to_string());
    let mut data = member();
    data[145 - 38..185 - 38].rotate_left(21);
    assert_eq!(refusal(&data), Structure.to_string());
}

#[test]
fn repaired_crc_does_not_hide_alternate_semantics() {
    use GlowValidationError::*;
    for (offset, byte, error) in [
        (101, b'G', Structure),
        (127, 2, Structure),
        (161, 2, Structure),
        (179, 0, Structure),
        (201, 4, Structure),
        (203, 3, Structure),
        (126, b'2', Schema),
        (131, 128, Schema),
        (135, 0, Schema),
        (139, 0, Schema),
        (184, 0, Sigma),
        (202, 1, Light),
        (204, 2, Light),
        (141, 0, Finishes),
        (143, 2, Finishes),
    ] {
        let mut data = member();
        data[offset - 38] = byte;
        assert_eq!(refusal(&data), error.to_string(), "{offset}");
    }
}
