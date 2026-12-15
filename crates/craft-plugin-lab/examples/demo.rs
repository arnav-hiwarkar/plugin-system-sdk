use craft_plugin_lab::{
    beacon,
    dialogue::{WINDOW, propose},
    mend,
};

fn main() -> Result<(), String> {
    let mut center = (8, 12);
    for x in [8, 14, 20] {
        let mut frame = vec![[0.0, 0.0, 0.0, 1.0]; 32 * 24];
        frame[12 * 32 + x] = [1.0; 4];
        let mask: Vec<_> = (0..frame.len()).map(|i| if i % 32 <= x + 6 { 255 } else { 0 }).collect();
        let result = beacon::follow(32, &frame, &mask, center).map_err(|e| format!("{e:?}"))?;
        center = result.center;
        println!("Beacon {:?}, red bloom at +6 {:.5}, masked +7 {:.5}", center, result.pixels[12 * 32 + x + 6][0], result.pixels[12 * 32 + x + 7][0]);
    }
    let mic = |active: bool| {
        (0..20 * WINDOW)
            .map(|i| if (4..11).contains(&(i / WINDOW)) == active { if i % 2 == 0 { 3000 } else { -3000 } } else { 0 })
            .collect::<Vec<i16>>()
    };
    let (l, r) = (mic(false), mic(true));
    let master: Vec<_> = l.iter().zip(&r).map(|(a, b)| a + b).collect();
    let plan = propose(&l, &r, &master).map_err(|e| format!("{e:?}"))?;
    println!("Dialogue {:?}, master {} samples", plan.video, plan.master.len());
    let clean: Vec<_> = (0..24 * 16).map(|i| [(i % 4 * 32) as u8, (i / 24 * 10) as u8, 90]).collect();
    let mut scan = clean.clone();
    let mut damage = vec![false; scan.len()];
    for y in 2..14 {
        damage[y * 24 + 12] = true;
        scan[y * 24 + 12] = [255; 3];
    }
    let selected: Vec<_> = (0..scan.len()).map(|i| i / 24 < 12).collect();
    let repaired = mend::repair(24, &scan, &damage, &selected).map_err(|e| format!("{e:?}"))?;
    let changed = (0..scan.len()).filter(|&i| repaired[i] != scan[i]).count();
    let remaining = (0..scan.len()).filter(|&i| repaired[i] != clean[i]).count();
    println!("Mend {changed} pixels changed, {remaining} differences from clean scan");
    println!("{}", craft_plugin_lab::scene::demo());
    println!("{}", craft_plugin_lab::swarm::demo());
    println!("{}", craft_plugin_lab::temporal::demo());
    println!("{}", craft_plugin_lab::grade::demo());
    println!("{}", craft_brush_pack::demo());
    println!("{}", craft_plugin_lab::portrait::demo());
    Ok(())
}
