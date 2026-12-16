use super::*;

fn config(profile: VtProfile) -> VtConfig {
    VtConfig { width: 320, height: 180, timescale: 30000, frame_duration: 1001, keyframe_interval: 12, profile, rate: VtRate::Quality { percent: 78 } }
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
