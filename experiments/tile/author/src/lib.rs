//! The guest sees a single rectangular, linear, premultiplied RGBA tile.

pub type Pixel = [f32; 4];

/// Location in an explicitly supplied frame and four author-defined unit controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub origin: [u32; 2],
    pub extent: [u32; 2],
    pub frame: [u32; 2],
    pub phase: f32,
    pub controls: [f32; 4],
}

impl Window {
    pub fn valid(self) -> bool {
        (0..2).all(|i| {
            (1..=64).contains(&self.extent[i])
                && (1..=16384).contains(&self.frame[i])
                && self.origin[i].checked_add(self.extent[i]).is_some_and(|end| end <= self.frame[i])
        }) && (0.0..=1.0).contains(&self.phase)
            && self.controls.iter().all(|n| (0.0..=1.0).contains(n))
    }

    /// Pixel center in the whole image, x right and y down. The first pixel is at the top left.
    pub fn position(self, index: usize) -> Option<[f32; 2]> {
        if !self.valid() || index >= (self.extent[0] * self.extent[1]) as usize {
            return None;
        }
        let i = index as u32;
        let local = [i % self.extent[0], i / self.extent[0]];
        Some(std::array::from_fn(|k| ((self.origin[k] + local[k]) as f32 + 0.5) / self.frame[k] as f32))
    }
}

/// Export one tile transform. Returning false discards the entire tile.
/// Use tile!(window, transform) for frame position, time and four named-by-convention controls.
#[macro_export]
macro_rules! tile {
    ($process:path) => {
        $crate::tile!(@abi craft_tile_run_v1(width:u32,height:u32) {
            if !(1..=64).contains(&width) || !(1..=64).contains(&height) {
                return 0;
            }
            TILE.with(|tile| {
                let mut data=tile.borrow_mut();
                u32::from($process(&mut data[..(width*height) as usize],width as usize))
            })
        });
    };
    (window, $process:path) => {
        $crate::tile!(@storage);
        $crate::tile!(@window craft_tile_run_v2, $process);
    };
    (window, $process:path, stencil, $stencil:path) => {
        $crate::tile!(window, $process);
        $crate::tile!(@window craft_tile_stencil_v2, $stencil);
    };
    (separable, $rows:path, $columns:path) => {
        $crate::tile!(@storage);
        $crate::tile!(@window craft_tile_horizontal_v2, $rows);
        $crate::tile!(@window craft_tile_vertical_v2, $columns);
    };
    (window, $process:path, stencil, $stencil:path, separable, $rows:path, $columns:path) => {
        $crate::tile!(window, $process, stencil, $stencil);
        $crate::tile!(@window craft_tile_horizontal_v2, $rows);
        $crate::tile!(@window craft_tile_vertical_v2, $columns);
    };
    (@window $entry:ident, $process:path) => {
        $crate::tile!(@entry $entry(w:u32,h:u32,x:u32,y:u32,fw:u32,fh:u32,t:f32,a:f32,b:f32,c:f32,d:f32) {
            let window=$crate::Window {origin:[x,y],extent:[w,h],frame:[fw,fh],phase:t,controls:[a,b,c,d]};
            if !window.valid(){return 0;}
            TILE.with(|tile| {
                let mut data=tile.borrow_mut();
                u32::from($process(&mut data[..(w*h) as usize],window))
            })
        });
    };
    (@abi $run:ident($($arg:ident:$ty:ty),*) $body:block) => {
        $crate::tile!(@storage);
        $crate::tile!(@entry $run($($arg:$ty),*) $body);
    };
    (@storage) => {
        std::thread_local! {
            static TILE: std::cell::RefCell<[$crate::Pixel; 4096]> =
                const { std::cell::RefCell::new([[0.0; 4]; 4096]) };
        }

        // SAFETY: This macro owns the two reserved ABI symbols in this guest.
        #[unsafe(no_mangle)]
        pub extern "C" fn craft_tile_ptr_v1() -> *mut $crate::Pixel {
            TILE.with(|tile| tile.as_ptr().cast())
        }

    };
    (@entry $run:ident($($arg:ident:$ty:ty),*) $body:block) => {
        // SAFETY: Guest storage is borrowed only during this synchronous call.
        #[unsafe(no_mangle)]
        pub extern "C" fn $run($($arg:$ty),*) -> u32 $body
    };
}
