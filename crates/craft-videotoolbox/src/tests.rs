use super::*;

fn config(profile: VtProfile) -> VtConfig {
    VtConfig {
        width: 320,
        height: 180,
        timescale: 30000,
        frame_duration: 1001,
        keyframe_interval: 12,
        profile,
        rate: VtRate::Quality { percent: 78 },
    }
}

#[test]
fn invalid_config_is_refused() {
    let mut cfg = config(VtProfile::High);
    cfg.width = 319;
    assert!(VtEncoder::new(cfg).is_err());
}

#[test]
#[ignore = "requires H.264 and HEVC hardware on macOS"]
fn native_packets_are_complete_and_ordered() {
    for profile in [VtProfile::High, VtProfile::HevcMain] {
        for rgb in [false, true] {
            let mut cfg = config(profile);
            if rgb {
                cfg.rate = VtRate::Vbr { target_kbps: 1500, max_kbps: 3000 };
            }
            let mut vt = if rgb { VtEncoder::with_rgba_input(cfg) } else { VtEncoder::new(cfg) }.unwrap();
            assert!(vt.uses_hardware());
            let n = 320 * 180;
            let mut packets = Vec::new();
            for i in 0..48 {
                packets.extend(if rgb {
                    vt.encode_rgba(i, &vec![i as u8 + 60; 4 * n]).unwrap().0
                } else {
                    vt.encode(i, &vec![i as u8 + 60; n], &vec![128; n / 4], &vec![128; n / 4]).unwrap()
                });
            }
            packets.extend(vt.flush().unwrap());
            assert_eq!(packets.len(), 48);
            let sets = vt.parameter_sets().unwrap();
            assert!(!sets.sps.is_empty() && !sets.pps.is_empty());
            assert_eq!(sets.hvcc.is_some(), profile == VtProfile::HevcMain);
            assert!(packets[0].key);
            assert!(packets.iter().filter(|p| p.key).count() >= 4);
            for (i, p) in packets.iter().enumerate() {
                assert!(!p.data.is_empty());
                assert_eq!(p.pts, i as i64 * 1001);
                assert_eq!(p.dts, p.pts);
            }
        }
    }
}

#[test]
fn hdr_requires_matching_profile_and_transfer() {
    assert!(VtEncoder::new(config(VtProfile::HevcMain10)).is_err());
    assert!(VtEncoder::with_rgba_input(config(VtProfile::HevcMain10)).is_err());
    assert!(VtEncoder::with_p010_input(config(VtProfile::High), 16).is_err());
    assert!(VtEncoder::with_p010_input(config(VtProfile::HevcMain10), 1).is_err());
}

#[test]
#[ignore = "requires HEVC Main 10 hardware on macOS"]
fn native_p010_requires_ten_bit_parameter_sets() {
    for transfer in [16, 18] {
        let mut cfg = config(VtProfile::HevcMain10);
        cfg.width = 322;
        let n = 322 * 180;
        let mut vt = VtEncoder::with_p010_input(cfg, transfer).unwrap();
        assert!(vt.uses_hardware());
        let c = vec![512; n / 4];
        let mut y = vec![64; n];
        assert!(vt.encode_p010(&y[..n - 1], &c, &c).is_err());
        y[0] = 1024;
        assert!(vt.encode_p010(&y, &c, &c).is_err());
        assert_eq!(vt.submitted(), 0);
        let mut packets = Vec::new();
        for i in 0..32 {
            y.fill(512 + i);
            packets.extend(vt.encode_p010(&y, &c, &c).unwrap());
        }
        packets.extend(vt.flush().unwrap());
        assert_eq!(packets.len(), 32);
        let hvcc = vt.parameter_sets().unwrap().hvcc.unwrap();
        assert_eq!(hvcc[1] & 31, 2);
        assert_eq!(hvcc[17] & 7, 2);
        assert_eq!(hvcc[18] & 7, 2);
    }
}
