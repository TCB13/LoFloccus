//! Renders every icon the app needs, each size straight from the vector drawing.
//!
//! Run from the project folder:
//! `cargo run --release --manifest-path tools/icons/Cargo.toml`

use std::error::Error;
use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::{ImageFormat, RgbaImage};
use resvg::{tiny_skia, usvg};

/// The blue of the drawing, also given to fully transparent pixels.
const BLUE: [u8; 3] = [0x00, 0x88, 0xdd];

const WINDOWS_SIZES: [u32; 10] = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
const LINUX_SIZES: [u32; 9] = [16, 22, 24, 32, 48, 64, 128, 256, 512];
/// Icon types in an `.icns` file, with their size in pixels.
const MAC_ENTRIES: [(&[u8; 4], u32); 10] = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"ic11", 32),   // 16 pt at 2x
    (b"ic12", 64),   // 32 pt at 2x
    (b"ic07", 128),  // 128 pt
    (b"ic13", 256),  // 128 pt at 2x
    (b"ic08", 256),  // 256 pt
    (b"ic14", 512),  // 256 pt at 2x
    (b"ic09", 512),  // 512 pt
    (b"ic10", 1024), // 512 pt at 2x
];
/// macOS icons keep a margin, so as not to look larger than their neighbours.
const MAC_SCALE: f32 = 0.88;

fn main() -> Result<(), Box<dyn Error>> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let assets = project.join("assets");
    let svg = fs::read(assets.join("icon.svg"))?;
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default(), &usvg::Resolvers::default())?;

    fs::write(assets.join("icon.ico"), ico(&tree)?)?;
    fs::write(assets.join("icon.icns"), icns(&tree)?)?;
    // The window, its logo and the tray scale these down as needed.
    fs::write(assets.join("icon-256.png"), png(&render(&tree, 256, 1.0)?)?)?;
    fs::write(
        assets.join("icon-macos.png"),
        png(&render(&tree, 512, MAC_SCALE)?)?,
    )?;

    let hicolor = project.join("packaging/linux/icons/hicolor");
    for size in LINUX_SIZES {
        let folder = hicolor.join(format!("{size}x{size}/apps"));
        fs::create_dir_all(&folder)?;
        fs::write(
            folder.join("lofloccus.png"),
            png(&render(&tree, size, 1.0)?)?,
        )?;
    }
    let scalable = hicolor.join("scalable/apps");
    fs::create_dir_all(&scalable)?;
    fs::write(scalable.join("lofloccus.svg"), &svg)?;

    println!("Icons written to {}", assets.display());
    Ok(())
}

/// The drawing on a transparent square of `size` pixels, filling `scale` of it.
fn render(tree: &usvg::Tree, size: u32, scale: f32) -> Result<RgbaImage, Box<dyn Error>> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).ok_or("bad size")?;
    let drawing = tree.size();
    let zoom = size as f32 * scale / drawing.width().max(drawing.height());
    let transform = tiny_skia::Transform::from_row(
        zoom,
        0.0,
        0.0,
        zoom,
        (size as f32 - drawing.width() * zoom) / 2.0,
        (size as f32 - drawing.height() * zoom) / 2.0,
    );
    resvg::render(tree, transform, &mut pixmap.as_mut());

    let pixels = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let pixel = pixel.demultiply();
            // Scaling later averages colours regardless of transparency, so
            // black here would leave a dark rim around the icon.
            let [r, g, b] = if pixel.alpha() == 0 {
                BLUE
            } else {
                [pixel.red(), pixel.green(), pixel.blue()]
            };
            [r, g, b, pixel.alpha()]
        })
        .collect();
    Ok(RgbaImage::from_raw(size, size, pixels).ok_or("bad size")?)
}

fn png(image: &RgbaImage) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

/// A Windows icon: bitmaps, except for the 256 pixel size, which is a PNG.
fn ico(tree: &usvg::Tree) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut images = Vec::new();
    for size in WINDOWS_SIZES {
        let image = render(tree, size, 1.0)?;
        let data = if size < 256 {
            bitmap(&image)
        } else {
            png(&image)?
        };
        images.push((size, data));
    }

    let mut file = Vec::new();
    for word in [0, 1, images.len() as u16] {
        file.extend(word.to_le_bytes());
    }
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data) in &images {
        let side = if *size == 256 { 0 } else { *size as u8 };
        file.extend([side, side, 0, 0]);
        file.extend(1u16.to_le_bytes()); // planes
        file.extend(32u16.to_le_bytes()); // bits per pixel
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in images {
        file.extend(data);
    }
    Ok(file)
}

/// The bitmap form of an icon image: header, BGRA rows from the bottom up, then
/// a one-bit transparency mask.
fn bitmap(image: &RgbaImage) -> Vec<u8> {
    let (width, height) = image.dimensions();
    let mask_row = width.div_ceil(32) * 4;
    let mut data = Vec::new();
    data.extend(40u32.to_le_bytes());
    data.extend(width.to_le_bytes());
    data.extend((height * 2).to_le_bytes()); // pixels and mask
    data.extend(1u16.to_le_bytes());
    data.extend(32u16.to_le_bytes());
    data.extend(0u32.to_le_bytes()); // uncompressed
    data.extend(((width * 4 + mask_row) * height).to_le_bytes());
    data.extend([0; 16]);
    for y in (0..height).rev() {
        for x in 0..width {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            data.extend([b, g, r, a]);
        }
    }
    for y in (0..height).rev() {
        let mut row = vec![0u8; mask_row as usize];
        for x in 0..width {
            if image.get_pixel(x, y).0[3] == 0 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        data.extend(row);
    }
    data
}

fn icns(tree: &usvg::Tree) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut entries = Vec::new();
    for (kind, size) in MAC_ENTRIES {
        let data = png(&render(tree, size, MAC_SCALE)?)?;
        entries.extend(kind);
        entries.extend((data.len() as u32 + 8).to_be_bytes());
        entries.extend(data);
    }
    let mut file = b"icns".to_vec();
    file.extend((entries.len() as u32 + 8).to_be_bytes());
    file.extend(entries);
    Ok(file)
}
