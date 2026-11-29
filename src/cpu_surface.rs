use egui::{
    epaint::{Primitive, Vertex, WHITE_UV},
    ClippedPrimitive, Color32, ImageData, TextureFilter, TextureId, TextureOptions,
    TextureWrapMode, TexturesDelta,
};
use std::{collections::HashMap, io, mem, ptr};
use windows_sys::Win32::{
    Foundation::{POINT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA},
};

type Pixel = [u8; 4];
type Channels = [f32; 4];
const SUB: i64 = 256;

struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
    options: TextureOptions,
}

impl Texture {
    fn coord(&self, offset: i32, size: usize) -> usize {
        let size = size as i32;
        (match self.options.wrap_mode {
            TextureWrapMode::ClampToEdge => offset.clamp(0, size - 1),
            TextureWrapMode::Repeat => offset.rem_euclid(size),
            TextureWrapMode::MirroredRepeat => {
                let index = offset.rem_euclid(size * 2);
                index.min(size * 2 - index - 1)
            }
        }) as usize
    }

    fn sample(&self, uv: [f32; 2], nearest: bool) -> Channels {
        let [width, height] = self.size;
        let [uu, vv] = [uv[0] * width as f32, uv[1] * height as f32];
        if nearest {
            let col = self.coord(uu.floor() as i32, width);
            let row = self.coord(vv.floor() as i32, height);
            return self.pixels[row * width + col].to_array().map(f32::from);
        }
        let (left, top) = ((uu - 0.5).floor(), (vv - 0.5).floor());
        let (horizontal, vertical) = (uu - 0.5 - left, vv - 0.5 - top);
        let cols = [left as i32, left as i32 + 1].map(|offset| self.coord(offset, width));
        let rows = [top as i32, top as i32 + 1].map(|offset| self.coord(offset, height) * width);
        let corners = rows.map(|row| cols.map(|col| self.pixels[row + col].to_array()));
        std::array::from_fn(|channel| {
            let [upper, lower] = corners.map(|[first, last]| {
                first[channel] as f32 + (last[channel] as f32 - first[channel] as f32) * horizontal
            });
            upper + (lower - upper) * vertical
        })
    }
}

fn blend(dest: &mut Pixel, [red, green, blue, alpha]: Channels) {
    let remaining = 1.0 - alpha * (1.0 / 255.0);
    for (channel, source) in dest.iter_mut().zip([blue, green, red, alpha]) {
        *channel = (source + f32::from(*channel) * remaining + 0.5) as u8;
    }
}

#[derive(Clone, Copy)]
struct Point(i64, i64);

#[derive(Clone, Copy)]
struct Edge {
    origin: Point,
    dx: i64,
    dy: i64,
}

impl Edge {
    fn new(start: Point, end: Point) -> Self {
        Self {
            origin: start,
            dx: end.0 - start.0,
            dy: end.1 - start.1,
        }
    }

    fn at(self, point: Point) -> i64 {
        self.dx * (point.1 - self.origin.1) - self.dy * (point.0 - self.origin.0)
    }

    fn bias(self) -> i64 {
        i64::from(!(self.dy < 0 || (self.dy == 0 && self.dx > 0)))
    }
}

fn triangle(
    pixels: &mut [Pixel],
    stride: usize,
    clip: [i32; 4],
    scale: f32,
    mut vertices: [Vertex; 3],
    texture: &Texture,
    atlas: bool,
) {
    let quantize = |coord: f32| {
        (coord * scale * SUB as f32)
            .round()
            .clamp(-268435456., 268435456.) as i64
    };
    let mut points = vertices.map(|v| Point(quantize(v.pos.x), quantize(v.pos.y)));
    let area = Edge::new(points[0], points[1]).at(points[2]);
    if area == 0 {
        return;
    }
    if area < 0 {
        vertices.swap(1, 2);
        points.swap(1, 2);
    }
    let edges = [
        Edge::new(points[1], points[2]),
        Edge::new(points[2], points[0]),
        Edge::new(points[0], points[1]),
    ];
    let inv_area = 1.0 / area.abs() as f32;
    let x_step = edges.map(|edge| -edge.dy * SUB);
    let y_step = edges.map(|edge| edge.dx * SUB);
    let bias = edges.map(Edge::bias);
    let xs = points.map(|pos| pos.0);
    let ys = points.map(|pos| pos.1);
    let xmin = (xs.into_iter().min().unwrap().div_euclid(SUB) as i32).max(clip[0]);
    let ymin = (ys.into_iter().min().unwrap().div_euclid(SUB) as i32).max(clip[1]);
    let xmax = (xs.into_iter().max().unwrap().div_euclid(SUB) as i32 + 1).min(clip[2]);
    let ymax = (ys.into_iter().max().unwrap().div_euclid(SUB) as i32 + 1).min(clip[3]);
    if xmin >= xmax || ymin >= ymax {
        return;
    }

    let white = atlas && vertices.iter().all(|vertex| vertex.uv == WHITE_UV);
    let colors = vertices.map(|v| v.color.to_array().map(f32::from));
    let flat = colors[0] == colors[1] && colors[0] == colors[2];
    let uv = vertices.map(|v| [v.uv.x, v.uv.y]);
    let nearest = if texture.options.minification == texture.options.magnification {
        texture.options.magnification == TextureFilter::Nearest
    } else {
        let footprint = |step: [i64; 3]| {
            (0..2)
                .map(|axis| {
                    let grad = ((uv[1][axis] - uv[0][axis]) * step[1] as f32
                        + (uv[2][axis] - uv[0][axis]) * step[2] as f32)
                        * inv_area;
                    (grad * texture.size[axis] as f32).powi(2)
                })
                .sum::<f32>()
        };
        (if footprint(x_step).max(footprint(y_step)) > 1.0 {
            texture.options.minification
        } else {
            texture.options.magnification
        }) == TextureFilter::Nearest
    };
    let origin = Point(xmin as i64 * SUB + SUB / 2, ymin as i64 * SUB + SUB / 2);
    let mut row_values = edges.map(|edge| edge.at(origin));
    for row in ymin..ymax {
        let mut first = 0i64;
        let mut last = i64::from(xmax - xmin - 1);
        for edge in 0..3 {
            let value = row_values[edge] - bias[edge];
            let step = x_step[edge];
            if step > 0 && value < 0 {
                first = first.max((-value + step - 1) / step);
            } else if step < 0 {
                last = last.min(value.div_euclid(-step));
            } else if step == 0 && value < 0 {
                last = -1;
            }
        }
        if first <= last {
            let start = row as usize * stride + xmin as usize;
            let span = &mut pixels[start + first as usize..=start + last as usize];
            if white && flat {
                if colors[0][3] == 255.0 {
                    let [red, green, blue, alpha] = vertices[0].color.to_array();
                    span.fill([blue, green, red, alpha]);
                } else {
                    for pixel in span {
                        blend(pixel, colors[0]);
                    }
                }
            } else {
                let mut e1 = row_values[1] + first * x_step[1];
                let mut e2 = row_values[2] + first * x_step[2];
                for pixel in span {
                    let (w1, w2) = (e1 as f32 * inv_area, e2 as f32 * inv_area);
                    let mut color = if flat {
                        colors[0]
                    } else {
                        std::array::from_fn(|n| {
                            colors[0][n]
                                + (colors[1][n] - colors[0][n]) * w1
                                + (colors[2][n] - colors[0][n]) * w2
                        })
                    };
                    if !white {
                        let at = std::array::from_fn(|n| {
                            uv[0][n] + (uv[1][n] - uv[0][n]) * w1 + (uv[2][n] - uv[0][n]) * w2
                        });
                        let texel = texture.sample(at, nearest);
                        for channel in 0..4 {
                            color[channel] *= texel[channel] * (1.0 / 255.0);
                        }
                    }
                    blend(pixel, color);
                    e1 += x_step[1];
                    e2 += x_step[2];
                }
            }
        }
        for edge in 0..3 {
            row_values[edge] += y_step[edge];
        }
    }
}

pub struct Surface {
    hwnd: isize,
    dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    bits: *mut Pixel,
    size: [u32; 2],
    textures: HashMap<TextureId, Texture>,
}

impl Surface {
    pub fn new(hwnd: isize) -> io::Result<Self> {
        let dc = unsafe { CreateCompatibleDC(0) };
        if dc == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            hwnd,
            dc,
            bitmap: 0,
            original: 0,
            bits: ptr::null_mut(),
            size: [0; 2],
            textures: HashMap::new(),
        })
    }

    fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
        if self.size == [width, height] {
            return Ok(());
        }
        if width > i32::MAX as u32
            || height > i32::MAX as u32
            || u64::from(width) * u64::from(height) > (isize::MAX as u64 / 4)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "DIB dimensions out of range",
            ));
        }
        unsafe {
            let mut info: BITMAPINFO = mem::zeroed();
            info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width as i32;
            info.bmiHeader.biHeight = -(height as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = ptr::null_mut();
            let bitmap = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, 0, 0);
            if bitmap == 0 {
                return Err(io::Error::last_os_error());
            }
            let previous = SelectObject(self.dc, bitmap);
            if previous == 0 || previous == -1 {
                let err = io::Error::last_os_error();
                DeleteObject(bitmap);
                return Err(err);
            }
            if self.bitmap == 0 {
                self.original = previous;
            } else {
                DeleteObject(self.bitmap);
            }
            self.bitmap = bitmap;
            self.bits = bits.cast();
            self.size = [width, height];
        }
        Ok(())
    }

    fn update(&mut self, textures: &TexturesDelta) -> io::Result<()> {
        for (id, delta) in &textures.set {
            let size = delta.image.size();
            let data = match &delta.image {
                ImageData::Color(color) => std::borrow::Cow::Borrowed(color.pixels.as_slice()),
                ImageData::Font(font) => std::borrow::Cow::Owned(font.srgba_pixels(None).collect()),
            };
            if size.contains(&0) || size[0].checked_mul(size[1]) != Some(data.len()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid egui image dimensions",
                ));
            }
            if let Some([left, top]) = delta.pos {
                let target = self.textures.get_mut(id).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "missing egui texture for patch")
                })?;
                if left > target.size[0].saturating_sub(size[0])
                    || top > target.size[1].saturating_sub(size[1])
                    || size[0] > target.size[0]
                    || size[1] > target.size[1]
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "egui texture patch out of range",
                    ));
                }
                for (row, source) in data.chunks_exact(size[0]).enumerate() {
                    let start = (row + top) * target.size[0] + left;
                    target.pixels[start..start + size[0]].copy_from_slice(source);
                }
                target.options = delta.options;
            } else {
                self.textures.insert(
                    *id,
                    Texture {
                        size,
                        pixels: data.into_owned(),
                        options: delta.options,
                    },
                );
            }
        }
        Ok(())
    }

    pub fn paint(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        primitives: &[ClippedPrimitive],
        textures: &TexturesDelta,
    ) -> io::Result<()> {
        self.update(textures)?;
        let result = self.draw(width, height, scale, primitives);
        for id in &textures.free {
            self.textures.remove(id);
        }
        result
    }

    fn draw(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        primitives: &[ClippedPrimitive],
    ) -> io::Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        self.resize(width, height)?;
        let pixels =
            unsafe { std::slice::from_raw_parts_mut(self.bits, width as usize * height as usize) };
        pixels.fill([0; 4]);
        for primitive in primitives {
            let Primitive::Mesh(mesh) = &primitive.primitive else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "CPU renderer cannot draw an egui paint callback",
                ));
            };
            let texture = self.textures.get(&mesh.texture_id).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "egui mesh texture not allocated",
                )
            })?;
            let rect = primitive.clip_rect;
            let clip = [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
                .map(|coord| (coord * scale).round() as i32);
            let clip = [
                clip[0].max(0),
                clip[1].max(0),
                clip[2].min(width as i32),
                clip[3].min(height as i32),
            ];
            if clip[0] >= clip[2] || clip[1] >= clip[3] {
                continue;
            }
            for indices in mesh.indices.chunks_exact(3) {
                triangle(
                    pixels,
                    width as usize,
                    clip,
                    scale,
                    [indices[0], indices[1], indices[2]].map(|n| mesh.vertices[n as usize]),
                    texture,
                    mesh.texture_id == TextureId::default(),
                );
            }
        }
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                0,
                ptr::null(),
                &size,
                self.dc,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if self.bitmap != 0 {
                SelectObject(self.dc, self.original);
                DeleteObject(self.bitmap);
            }
            DeleteDC(self.dc);
        }
    }
}
