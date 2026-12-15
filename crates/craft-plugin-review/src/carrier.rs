const HEADER_BYTES: usize = 38;
pub(crate) const OVERHEAD: usize = HEADER_BYTES + 76;

pub(crate) fn read(bytes: &[u8], max_member_bytes: usize) -> Option<&[u8]> {
    if !(OVERHEAD + 1..=OVERHEAD + max_member_bytes).contains(&bytes.len()) {
        return None;
    }
    let (header, rest) = bytes.split_at(HEADER_BYTES);
    let (data, trailer) = rest.split_at(bytes.len() - OVERHEAD);
    let (local, end) = wrapper(data);
    (header == local && trailer == end).then_some(data)
}

pub(crate) fn wrap(data: &[u8]) -> Vec<u8> {
    let (mut bytes, trailer) = wrapper(data);
    bytes.extend(data);
    bytes.extend(trailer);
    bytes
}

fn wrapper(data: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let n = data.len() as u32;
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
        }
    }
    let mut common = Vec::new();
    for word in [10u16, 0, 0, 0, 0x21] {
        common.extend(word.to_le_bytes());
    }
    for word in [!crc, n, n] {
        common.extend(word.to_le_bytes());
    }
    common.extend([8, 0, 0, 0]);
    let mut local = b"PK\x03\x04".to_vec();
    local.extend(&common);
    local.extend(b"craft.v1");
    let mut trailer = b"PK\x01\x02\x0a\x00".to_vec();
    trailer.extend(common);
    trailer.extend([0; 14]);
    trailer.extend(b"craft.v1PK\x05\x06");
    trailer.extend([0, 0, 0, 0, 1, 0, 1, 0]);
    trailer.extend(54u32.to_le_bytes());
    trailer.extend((HEADER_BYTES as u32 + n).to_le_bytes());
    trailer.extend([0, 0]);
    (local, trailer)
}
