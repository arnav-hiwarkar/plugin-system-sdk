//! Main 10 video-range input. The renderer supplies planar Rec.2020 Y'CbCr codes.
//! Shift into CoreVideo's upper ten bits while interleaving chroma, without a frame temporary.
use super::*;
use objc2_core_video::{
    kCVImageBufferColorPrimaries_ITU_R_2020, kCVImageBufferTransferFunction_ITU_R_2100_HLG, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ,
    kCVImageBufferYCbCrMatrix_ITU_R_2020, kCVImageBufferYCbCrMatrixKey,
};

#[derive(Clone, Copy)]
pub(super) enum Transfer {
    Pq,
    Hlg,
}

impl Transfer {
    fn tag(self) -> &'static CFString {
        // SAFETY: Immutable framework constants.
        unsafe {
            match self {
                Self::Pq => kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ,
                Self::Hlg => kCVImageBufferTransferFunction_ITU_R_2100_HLG,
            }
        }
    }

    pub(super) fn configure(self, session: &VTCompressionSession) -> Result<(), String> {
        // SAFETY: Immutable framework constants.
        let [(pk, p), (tk, t), (mk, m)] = unsafe {
            [
                (kVTCompressionPropertyKey_ColorPrimaries, kCVImageBufferColorPrimaries_ITU_R_2020),
                (kVTCompressionPropertyKey_TransferFunction, self.tag()),
                (kVTCompressionPropertyKey_YCbCrMatrix, kCVImageBufferYCbCrMatrix_ITU_R_2020),
            ]
        };
        require(set_value(session, pk, p.as_ref()), "Rec.2020 primaries")?;
        require(set_value(session, tk, t.as_ref()), "HDR transfer")?;
        require(set_value(session, mk, m.as_ref()), "Rec.2020 matrix")
    }

    pub(super) fn tag_buffer(self, buffer: &CVImageBuffer) {
        // SAFETY: The caller retains the buffer. The framework defines these immutable CFString
        // values for the primaries, transfer and matrix attachment keys.
        unsafe {
            for (key, value) in [
                (kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_2020),
                (kCVImageBufferTransferFunctionKey, self.tag()),
                (kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_2020),
            ] {
                buffer.set_attachment(key, value.as_ref(), CVAttachmentMode::ShouldPropagate);
            }
        }
    }
}

impl VtEncoder {
    /// Start an HEVC Main 10 hardware session. Use transfer 16 for PQ or 18 for HLG.
    pub fn with_p010_input(config: VtConfig, transfer: u8) -> Result<Self, String> {
        let hdr = match transfer {
            16 => Transfer::Pq,
            18 => Transfer::Hlg,
            _ => return Err("Rec.2020 HDR requires PQ (16) or HLG (18)".into()),
        };
        Self::with_input(config, VtInput::P010, Some(hdr))
    }

    /// Submit the next picture. Inputs are tightly packed, low-aligned 10-bit samples
    /// with one U and one V sample per two-by-two square. Do not pass shifted P010 words.
    pub fn encode_p010(&mut self, y: &[u16], u: &[u16], v: &[u16]) -> Result<Vec<VtPacket>, String> {
        let hdr = self.hdr.ok_or("this session requires 8-bit input")?;
        let (w, h) = (self.config.width as usize, self.config.height as usize);
        if y.len() != w * h || u.len() != w * h / 4 || v.len() != u.len() {
            return Err("expected exactly one frame of 10-bit 4:2:0 planes".into());
        }
        let pb = self.new_buffer()?;
        // SAFETY: We retain this CoreVideo pixel buffer until after submission.
        if unsafe { CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags(0)) } != 0 {
            return Err("cannot lock the 10-bit input buffer".into());
        }
        let mut lock = Locked(&pb);
        let (luma, stride, width, height) = plane_mut(&pb, &mut lock, 0)?;
        if width < w || height < h || stride < 2 * w {
            return Err("short P010 luma plane".into());
        }
        for (row, src) in luma.chunks_exact_mut(stride).zip(y.chunks_exact(w)) {
            pack_row(&mut row[..2 * w], src, None)?;
        }
        let (chroma, stride, width, height) = plane_mut(&pb, &mut lock, 1)?;
        if width < w / 2 || height < h / 2 || stride < 2 * w {
            return Err("short P010 chroma plane".into());
        }
        for ((row, cb), cr) in chroma.chunks_exact_mut(stride).zip(u.chunks_exact(w / 2)).zip(v.chunks_exact(w / 2)) {
            pack_row(&mut row[..2 * w], cb, Some(cr))?;
        }
        drop(lock);
        hdr.tag_buffer(&pb);
        self.encode_picture(self.submitted, &pb)
    }

    // Both IOSurface and host submissions share the first-frame profile check.
    pub(super) fn validate_main10(&self) -> Result<(), String> {
        if self.hdr.is_some() && self.submitted == 1 {
            let params = self.parameter_sets().ok_or("missing Main 10 parameter sets")?;
            let record = params.hvcc.as_deref().ok_or("missing Main 10 video configuration")?;
            // ISO/IEC 14496-15 HEVCDecoderConfigurationRecord, through bitDepthChromaMinus8.
            if record.len() < 19 || record[0] != 1 || record[1] & 31 != 2 || record[16] & 3 != 1 || record[17] & 7 != 2 || record[18] & 7 != 2 {
                return Err("hardware output is not HEVC Main 10 4:2:0".into());
            }
        }
        Ok(())
    }
}

fn pack_row(row: &mut [u8], first: &[u16], second: Option<&[u16]>) -> Result<(), String> {
    // Fold range validation into the conversion, with a single branch per row.
    let mut bits = 0u16;
    if let Some(second) = second {
        for ((pair, &u), &v) in row.as_chunks_mut::<4>().0.iter_mut().zip(first).zip(second) {
            bits |= u | v;
            let [a, b] = (u << 6).to_le_bytes();
            let [c, d] = (v << 6).to_le_bytes();
            *pair = [a, b, c, d];
        }
    } else {
        for (dst, &sample) in row.as_chunks_mut::<2>().0.iter_mut().zip(first) {
            bits |= sample;
            *dst = (sample << 6).to_le_bytes();
        }
    }
    if bits > 1023 {
        return Err("expected 10-bit samples in the range 0..=1023".into());
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn p010_packing_preserves_low_bits_and_uv_order() {
    let mut bytes = [0; 8];
    pack_row(&mut bytes, &[64, 65, 939, 940], None).unwrap();
    assert_eq!(bytes, [0, 16, 64, 16, 192, 234, 0, 235]);
    pack_row(&mut bytes, &[512, 513], Some(&[510, 511])).unwrap();
    assert_eq!(bytes, [0, 128, 128, 127, 64, 128, 192, 127]);
    assert!(pack_row(&mut bytes, &[1024, 64, 0, 0], None).is_err());
}
