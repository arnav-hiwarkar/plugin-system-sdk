const HEADER_BYTES: usize = 38;
const TRAILER_BYTES: usize = 76;
pub(crate) const OVERHEAD: usize = HEADER_BYTES + TRAILER_BYTES;
const NAME: &[u8; 8] = b"craft.v1";

const CRC32: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < table.len() {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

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
    let mut bytes = start(data.len());
    bytes.extend_from_slice(data);
    finish(bytes)
}

pub(crate) fn recipe(value: &crate::recipe::Recipe) -> Result<Vec<u8>, String> {
    let max = crate::glow::MAX_DECLARATION;
    let mut bytes = start(if value.lut.is_some() { max } else { 1024 });
    serde_json::to_writer(&mut bytes, value).map_err(|e| e.to_string())?;
    if bytes.len() - HEADER_BYTES > max {
        return Err("Recipe exceeds 64 KiB.".into());
    }
    Ok(finish(bytes))
}

fn start(capacity: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(capacity + OVERHEAD);
    bytes.resize(HEADER_BYTES, 0);
    bytes
}

fn finish(mut bytes: Vec<u8>) -> Vec<u8> {
    let (header, end) = wrapper(&bytes[HEADER_BYTES..]);
    bytes[..HEADER_BYTES].copy_from_slice(&header);
    bytes.extend_from_slice(&end);
    bytes
}

fn wrapper(data: &[u8]) -> ([u8; HEADER_BYTES], [u8; TRAILER_BYTES]) {
    let n = data.len() as u32;
    let mut crc = u32::MAX;
    for &byte in data {
        crc = (crc >> 8) ^ CRC32[usize::from((crc as u8) ^ byte)];
    }
    let mut local = [0; HEADER_BYTES];
    local[..4].copy_from_slice(b"PK\x03\x04");
    local[4] = 10;
    local[12] = 0x21;
    local[14..18].copy_from_slice(&(!crc).to_le_bytes());
    local[18..22].copy_from_slice(&n.to_le_bytes());
    local[22..26].copy_from_slice(&n.to_le_bytes());
    local[26] = NAME.len() as u8;
    local[30..].copy_from_slice(NAME);

    let mut end = [0; TRAILER_BYTES];
    end[..6].copy_from_slice(b"PK\x01\x02\x0a\x00");
    end[6..32].copy_from_slice(&local[4..30]);
    end[46..54].copy_from_slice(NAME);
    end[54..58].copy_from_slice(b"PK\x05\x06");
    end[62] = 1;
    end[64] = 1;
    end[66] = 54;
    end[70..74].copy_from_slice(&(HEADER_BYTES as u32 + n).to_le_bytes());
    (local, end)
}
