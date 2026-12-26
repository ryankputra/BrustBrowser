use tao::window::Icon;

pub const BAR_HTML: &str = include_str!("../ui/bar.html");

pub fn make_icon() -> Option<Icon> {
    // 32x32 RGBA: orange rounded-rect with white "B"
    let (w, h): (u32, u32) = (32, 32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let (pad, rad) = (3.0f32, 6.0f32);
    let (x0, y0, x1, y1) = (pad, pad, w as f32 - pad, h as f32 - pad);
    let inside_rr = |px: f32, py: f32| {
        let cx = px.clamp(x0 + rad, x1 - rad);
        let cy = py.clamp(y0 + rad, y1 - rad);
        let dx = px - cx;
        let dy = py - cy;
        dx * dx + dy * dy <= rad * rad
    };
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            if inside_rr(px, py) {
                let t = ((x + y) as f32) / ((2 * w) as f32);
                let cr = (255.0 + (230.0 - 255.0) * t).round() as u8;
                let cg = (122.0 + (63.0 - 122.0) * t).round() as u8;
                let cb = (69.0 + (31.0 - 69.0) * t).round() as u8;
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx] = cr;
                rgba[idx + 1] = cg;
                rgba[idx + 2] = cb;
                rgba[idx + 3] = 255;
            }
        }
    }
    // draw white B
    let (bx0, by0, by1) = (10.5f32, 9.0f32, 23.0f32);
    let mid = (by0 + by1) / 2.0;
    let stem_w = 2.2f32;
    let top_cy = (by0 + mid) / 2.0;
    let top_r = (mid - by0) / 2.0;
    let bot_cy = (mid + by1) / 2.0;
    let bot_r = (by1 - mid) / 2.0;
    let bowl_cx = bx0 + stem_w;
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            if !inside_rr(px, py) {
                continue;
            }
            let in_stem = px >= bx0 && px <= bx0 + stem_w && py >= by0 && py <= by1;
            let dx = px - bowl_cx;
            let dy = py - top_cy;
            let in_top = px >= bx0 && (dx * dx + dy * dy) <= top_r * top_r && py <= mid - 0.4;
            let dx2 = px - bowl_cx;
            let dy2 = py - bot_cy;
            let in_bot = px >= bx0 && (dx2 * dx2 + dy2 * dy2) <= bot_r * bot_r && py >= mid + 0.4;
            let inner_r = top_r - stem_w;
            let in_hole_top = px >= bx0 + stem_w
                && (dx * dx + dy * dy) <= inner_r * inner_r
                && py >= by0 + stem_w
                && py <= mid - stem_w * 0.6;
            let inner_rb = bot_r - stem_w;
            let in_hole_bot = px >= bx0 + stem_w
                && (dx2 * dx2 + dy2 * dy2) <= inner_rb * inner_rb
                && py >= mid + stem_w * 0.6
                && py <= by1 - stem_w;
            if (in_stem || in_top || in_bot) && !(in_hole_top || in_hole_bot) {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            }
        }
    }
    Icon::from_rgba(rgba, w, h).ok()
}
