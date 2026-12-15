//! The guest sees a single rectangular, linear, premultiplied RGBA tile.

pub type Pixel = [f32; 4];

/// Export one tile transform. Returning false discards the entire tile.
#[macro_export]
macro_rules! tile {
    ($process:path) => {
        std::thread_local! {
            static TILE: std::cell::RefCell<[$crate::Pixel; 4096]> =
                const { std::cell::RefCell::new([[0.0; 4]; 4096]) };
        }

        // SAFETY: This macro owns the two reserved ABI symbols in this guest.
        #[unsafe(no_mangle)]
        pub extern "C" fn craft_tile_ptr_v1() -> *mut $crate::Pixel {
            TILE.with(|tile| tile.as_ptr().cast())
        }

        // SAFETY: Guest storage is borrowed only during this synchronous call.
        #[unsafe(no_mangle)]
        pub extern "C" fn craft_tile_run_v1(width: u32, height: u32) -> u32 {
            if !(1..=64).contains(&width) || !(1..=64).contains(&height) {
                return 0;
            }
            TILE.with(|tile| {
                let mut data = tile.borrow_mut();
                u32::from($process(&mut data[..(width * height) as usize], width as usize))
            })
        }
    };
}
