use slint::{Color, Global, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use crate::{App, Data, Palette, Skin, Theme};

type C = [f32; 3];
const WHITE: C = [255.; 3];
const BLACK: C = [0.; 3];

struct Look {
    name: &'static str,
    night: (u32, u32),
    day: (u32, u32),
}

const fn look(name: &'static str, night: (u32, u32), day: (u32, u32)) -> Look {
    Look { name, night, day }
}

// New ones go at the end: the place in this list is what gets saved.
const LOOKS: [Look; 8] = [
    look("Rivoli", (0x000000, 0x5b5cff), (0xffffff, 0x3b36ff)),
    look("Your accent", (0x000000, 0x5b5cff), (0xffffff, 0x3b36ff)),
    look("Midnight", (0x050a18, 0x3f7df0), (0xf5f9ff, 0x1f62d6)),
    look("Forest", (0x050e09, 0x1d9558), (0xf5faf6, 0x147a48)),
    look("Ember", (0x120806, 0xdc5427), (0xfffaf6, 0xc6441a)),
    look("Rose", (0x12070d, 0xdb3f7c), (0xfff7fa, 0xc72a67)),
    look("Paper", (0x14110d, 0xa87430), (0xfaf6ee, 0x8a5a16)),
    look("Graphite", (0x101113, 0x71747d), (0xf7f7f8, 0x4b4d55)),
];
const RIVOLI: usize = 0;
const ACCENT: usize = 1;

fn rgb(c: u32) -> C {
    [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]
}

fn mix(a: C, b: C, t: f32) -> C {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn slint(c: C) -> Color {
    let [r, g, b] = c.map(|v| v.round().clamp(0., 255.) as u8);
    Color::from_rgb_u8(r, g, b)
}

fn light(c: C) -> f32 {
    let [r, g, b] = c.map(|v| {
        let v = v / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: C, b: C) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

// White text and icons sit on the accent, and the accent sits on the background.
fn readable(mut c: C, bg: C) -> C {
    for _ in 0..30 {
        if contrast(c, WHITE) >= 3.3 {
            break;
        }
        c = mix(c, BLACK, 0.06);
    }
    for _ in 0..30 {
        if contrast(c, bg) >= 2.6 || contrast(c, WHITE) < 3.5 {
            break;
        }
        c = mix(c, WHITE, 0.06);
    }
    c
}

fn palette(bg: C, accent: C, dark: bool) -> Palette {
    let [rim, tray, card, lift, pill, hover, line, text, soft, wash] = if dark {
        let step = |k: f32| mix(mix(bg, WHITE, k), accent, k * 0.35);
        let soft = mix(mix(bg, WHITE, 0.64), accent, 0.08);
        [step(0.09), step(0.085), step(0.035), step(0.105), step(0.145), step(0.205), step(0.155), WHITE, soft, mix(bg, accent, 0.24)]
    } else {
        let ink = mix(accent, BLACK, 0.6);
        let step = |k: f32| mix(bg, ink, k);
        let text = mix(ink, BLACK, 0.7);
        [step(0.055), step(0.05), mix(bg, WHITE, 0.75), step(0.05), step(0.08), step(0.135), step(0.1), text, mix(text, bg, 0.36), mix(bg, accent, 0.1)]
    };
    let c = slint;
    Palette {
        bg: c(bg),
        rim: c(rim),
        tray: c(tray),
        card: c(card),
        lift: c(lift),
        pill: c(pill),
        pill_hover: c(hover),
        line: c(line),
        text: c(text),
        soft: c(soft),
        blue: c(accent),
        blue_wash: c(wash),
    }
}

fn rivoli(dark: bool) -> Palette {
    let c = |n: u32, d: u32| slint(rgb(if dark { n } else { d }));
    Palette {
        bg: c(0x000000, 0xffffff),
        rim: c(0x1b1b1e, 0xf0f1f3),
        tray: c(0x18181b, 0xf3f4f6),
        card: c(0x0c0c0e, 0xffffff),
        lift: c(0x1c1c20, 0xf3f4f6),
        pill: c(0x27272b, 0xeceef1),
        pill_hover: c(0x36363b, 0xdfe2e7),
        line: c(0x2a2a2e, 0xe5e7eb),
        text: c(0xffffff, 0x000000),
        soft: c(0x9a9fab, 0x646b79),
        blue: c(0x5b5cff, 0x3b36ff),
        blue_wash: c(0x17183a, 0xecebff),
    }
}

fn accent_of(i: usize, dark: bool, own: Option<u32>) -> (C, C) {
    let l = &LOOKS[i];
    let (bg, accent) = if dark { l.night } else { l.day };
    let accent = if i == ACCENT { own.unwrap_or(accent) } else { accent };
    (rgb(bg), if i == ACCENT { readable(rgb(accent), rgb(bg)) } else { rgb(accent) })
}

fn colors(i: usize, dark: bool, own: Option<u32>) -> Palette {
    let (bg, accent) = accent_of(i, dark, own);
    match i {
        RIVOLI => rivoli(dark),
        ACCENT => Palette { blue: slint(accent), blue_wash: slint(mix(bg, accent, if dark { 0.24 } else { 0.1 })), ..rivoli(dark) },
        _ => palette(bg, accent, dark),
    }
}

// The glow on Home keeps its shape and takes the color of the look.
fn glow(plain: &Image, accent: C) -> Option<Image> {
    let from = plain.to_rgba8()?;
    let mut to = SharedPixelBuffer::<Rgba8Pixel>::new(from.width(), from.height());
    let strong = accent.iter().cloned().fold(1., f32::max);
    let full = accent.map(|v| v / strong * 255.);
    // As bright as the blue one, so the words on top stay readable.
    let calm = (light(rgb(0x3b36ff)) / light(full)).powf(1. / 2.4).min(1.);
    let full = full.map(|v| v * calm);
    for (p, out) in from.as_slice().iter().zip(to.make_mut_slice()) {
        let (high, low) = (p.r.max(p.g).max(p.b) as f32 / 255., p.r.min(p.g).min(p.b) as f32 / 255.);
        let c = mix(full.map(|v| v * high), WHITE, low * calm);
        *out = Rgba8Pixel { r: c[0] as u8, g: c[1] as u8, b: c[2] as u8, a: p.a };
    }
    Some(Image::from_rgba8(to))
}

fn mirrored(image: &Image) -> Option<Image> {
    let mut to = image.to_rgba8()?;
    let width = to.width() as usize;
    to.make_mut_slice().chunks_mut(width).for_each(<[_]>::reverse);
    Some(Image::from_rgba8(to))
}

pub fn wear(ui: &App, look: u8, own: Option<u32>) {
    let i = if (look as usize) < LOOKS.len() { look as usize } else { RIVOLI };
    let (theme, data) = (Theme::get(ui), Data::get(ui));
    theme.set_night(colors(i, true, own));
    theme.set_day(colors(i, false, own));
    let light = if i == RIVOLI { Some(data.get_beam()) } else { glow(&data.get_beam(), accent_of(i, true, own).1) };
    let light = if crate::lines::flips(crate::words::tag()) { light.and_then(|l| mirrored(&l)) } else { light };
    if let Some(l) = light {
        data.set_glow(l);
    }
    data.set_skin(i as i32);
    let all = LOOKS.iter().enumerate().map(|(i, l)| Skin { name: crate::words::tr(l.name), night: colors(i, true, own), day: colors(i, false, own) });
    data.set_skins(ModelRc::new(VecModel::from_iter(all)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn back(c: Color) -> C {
        [c.red() as f32, c.green() as f32, c.blue() as f32]
    }

    #[test]
    fn every_look_is_easy_to_read() {
        let mut bad = vec![];
        for (i, l) in LOOKS.iter().enumerate() {
            for dark in [true, false] {
                for own in if i == ACCENT { vec![0xffb900, 0x000000, 0xffffff, 0x0078d4, 0x202040] } else { vec![0] } {
                    let p = colors(i, dark, Some(own));
                    for (what, a, b, least) in [
                        ("text", p.text, p.card, 9.),
                        ("text on tray", p.text, p.pill_hover, 7.),
                        ("soft", p.soft, p.bg, 4.5),
                        ("soft on tray", p.soft, p.tray, 4.5),
                        ("white on accent", Color::from_rgb_u8(255, 255, 255), p.blue, 3.2),
                        ("accent", p.blue, p.bg, 2.5),
                    ] {
                        let is = contrast(back(a), back(b));
                        if is < least {
                            bad.push(format!("{} dark={dark} {own:06x}: {what} {is:.2}", l.name));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
