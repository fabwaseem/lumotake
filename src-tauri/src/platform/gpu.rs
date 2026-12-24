// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Direct3D 11 drawing shared by capture, preview and export.
use crate::core::art::{self, Bitmap};
use crate::core::camera::View;
use crate::core::events::Shape;
use crate::core::model::{Background, Style, hex};
use crate::core::scene::{Cam, Frame, Rect, Shadow};
use crate::error::{AppError, Result};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::PathBuf;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
    D3D_SRV_DIMENSION_TEXTURE2D, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice};
use windows::core::{Interface, PCSTR, s};

const SHADERS: &str = include_str!("shaders.hlsl");

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Draw {
    rect: [f32; 4],
    clip: [f32; 4],
    p: [[f32; 4]; 4],
    canvas: [f32; 2],
    radius: f32,
    alpha: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Ps {
    Gradient,
    Picture,
    Shadow,
    Video,
    Sprite,
    Ring,
    Cover,
    Y,
    Uv,
}

pub struct Gpu {
    pub device: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: HashMap<Ps, ID3D11PixelShader>,
    cb: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    over: ID3D11BlendState,
}

/// Turns the "succeeded but gave nothing" case into an error.
pub fn got<T>(v: Option<T>) -> Result<T> {
    v.ok_or_else(|| AppError::Gpu("the graphics driver returned nothing".into()))
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let mut code = None;
    let mut errors = None;
    // SAFETY: the source pointer and length describe one static string.
    let r = unsafe {
        D3DCompile(
            SHADERS.as_ptr().cast(), SHADERS.len(), None, None, None, entry, target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut errors),
        )
    };
    if let Err(e) = r {
        let detail = errors.map(|b| String::from_utf8_lossy(bytes(&b)).into_owned()).unwrap_or_default();
        return Err(AppError::Gpu(format!("shader: {e} {detail}")));
    }
    got(code)
}

fn bytes(b: &ID3DBlob) -> &[u8] {
    // SAFETY: a blob owns `GetBufferSize` bytes for as long as it lives.
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize()) }
}

fn f4(r: Rect) -> [f32; 4] {
    [r.x as f32, r.y as f32, r.w as f32, r.h as f32]
}

fn grow(r: Rect, by: f64) -> Rect {
    let (x, y) = ((r.x - by).floor(), (r.y - by).floor());
    Rect { x, y, w: (r.x + r.w + by).ceil() - x, h: (r.y + r.h + by).ceil() - y }
}

impl Gpu {
    pub fn new() -> Result<Gpu> {
        let mut last = None;
        for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let (mut device, mut ctx) = (None, None);
            // SAFETY: both out pointers outlive the call.
            let r = unsafe {
                D3D11CreateDevice(
                    None::<&IDXGIAdapter>, driver, HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                    None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx),
                )
            };
            match r {
                Ok(()) => return Gpu::wrap(got(device)?, got(ctx)?),
                Err(e) => last = Some(e),
            }
        }
        Err(last.map_or_else(|| AppError::Gpu("no graphics device".into()), AppError::from))
    }

    /// Use a device made by someone else, such as the capture session.
    pub fn wrap(device: ID3D11Device, ctx: ID3D11DeviceContext) -> Result<Gpu> {
        // SAFETY: plain COM calls on live interfaces with valid descriptions.
        unsafe {
            let mt: ID3D11Multithread = device.cast()?;
            let _ = mt.SetMultithreadProtected(true);

            let vsb = compile(s!("vs"), s!("vs_5_0"))?;
            let mut vs = None;
            device.CreateVertexShader(bytes(&vsb), None, Some(&mut vs))?;
            let mut ps = HashMap::new();
            for (k, name) in [
                (Ps::Gradient, s!("ps_gradient")), (Ps::Picture, s!("ps_picture")), (Ps::Shadow, s!("ps_shadow")),
                (Ps::Video, s!("ps_video")), (Ps::Sprite, s!("ps_sprite")), (Ps::Ring, s!("ps_ring")), (Ps::Cover, s!("ps_cover")),
                (Ps::Y, s!("ps_y")), (Ps::Uv, s!("ps_uv")),
            ] {
                let b = compile(name, s!("ps_5_0"))?;
                let mut p = None;
                device.CreatePixelShader(bytes(&b), None, Some(&mut p))?;
                ps.insert(k, got(p)?);
            }
            let mut cb = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Draw>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut cb),
            )?;
            let mut sampler = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: D3D11_FLOAT32_MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut over = None;
            device.CreateBlendState(&bd, Some(&mut over))?;
            Ok(Gpu { vs: got(vs)?, ps, cb: got(cb)?, sampler: got(sampler)?, over: got(over)?, device, ctx })
        }
    }

    pub fn adapter_name(&self) -> String {
        let name = || -> windows::core::Result<String> {
            // SAFETY: queries on a live device.
            let d = unsafe { self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()? };
            let n = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
            Ok(String::from_utf16_lossy(&d.Description[..n]))
        };
        name().unwrap_or_else(|_| "Unknown graphics adapter".into())
    }

    pub fn texture(&self, w: u32, h: u32, format: DXGI_FORMAT, bind: D3D11_BIND_FLAG) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind.0 as u32,
            ..Default::default()
        };
        let mut t = None;
        // SAFETY: the description is complete and the out pointer is valid.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut t))? };
        got(t)
    }

    pub fn srv(&self, t: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView> {
        let mut v = None;
        // SAFETY: `t` belongs to this device.
        unsafe { self.device.CreateShaderResourceView(t, None, Some(&mut v))? };
        got(v)
    }

    pub fn rtv(&self, t: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        let mut v = None;
        // SAFETY: `t` belongs to this device.
        unsafe { self.device.CreateRenderTargetView(t, None, Some(&mut v))? };
        got(v)
    }

    /// Upload a bitmap with a full mip chain so it stays smooth when drawn small.
    pub fn upload(&self, b: &Bitmap) -> Result<ID3D11ShaderResourceView> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: b.w,
            Height: b.h,
            MipLevels: 0,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET).0 as u32,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            ..Default::default()
        };
        if b.px.len() < (b.w * b.h * 4) as usize {
            return Err(AppError::Gpu("image data is too short".into()));
        }
        let mut t = None;
        // SAFETY: the pixel buffer holds w * h * 4 bytes, checked above.
        unsafe {
            self.device.CreateTexture2D(&desc, None, Some(&mut t))?;
            let t = got(t)?;
            self.ctx.UpdateSubresource(&t, 0, None, b.px.as_ptr().cast(), b.w * 4, 0);
            let v = self.srv(&t)?;
            self.ctx.GenerateMips(&v);
            Ok(v)
        }
    }

    fn target(&self, rtv: &ID3D11RenderTargetView, w: f64, h: f64, blend: bool) {
        // SAFETY: binds live objects owned by this device.
        unsafe {
            self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            self.ctx.OMSetBlendState(if blend { Some(&self.over) } else { None }, None, u32::MAX);
            self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0, TopLeftY: 0.0, Width: w as f32, Height: h as f32, MinDepth: 0.0, MaxDepth: 1.0,
            }]));
            self.ctx.RSSetState(None);
            self.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            self.ctx.VSSetShader(&self.vs, None);
            self.ctx.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            self.ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            self.ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
        }
    }

    fn draw(&self, ps: Ps, d: &Draw, tex: [Option<ID3D11ShaderResourceView>; 2]) {
        // SAFETY: the constant buffer is exactly the size of `Draw`.
        unsafe {
            self.ctx.UpdateSubresource(&self.cb, 0, None, std::ptr::from_ref(d).cast(), 0, 0);
            self.ctx.PSSetShader(self.ps.get(&ps), None);
            self.ctx.PSSetShaderResources(0, Some(&tex));
            self.ctx.Draw(4, 0);
        }
    }

    fn unbind(&self) {
        // SAFETY: clearing bindings is always valid.
        unsafe {
            self.ctx.PSSetShaderResources(0, Some(&[None, None]));
            self.ctx.OMSetRenderTargets(None, None);
        }
    }

    /// Convert part of an RGB picture (`src` as fractions) into an NV12 texture slice.
    pub fn to_nv12(&self, from: &ID3D11ShaderResourceView, src: Rect, to: &ID3D11Texture2D, slice: u32) -> Result<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `to` is live and the views describe its two planes.
        unsafe { to.GetDesc(&mut desc) };
        for (ps, format, div) in [(Ps::Y, DXGI_FORMAT_R8_UNORM, 1.0), (Ps::Uv, DXGI_FORMAT_R8G8_UNORM, 2.0)] {
            let rd = D3D11_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2DArray: D3D11_TEX2D_ARRAY_RTV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 },
                },
            };
            let mut rtv = None;
            // SAFETY: as above.
            unsafe { self.device.CreateRenderTargetView(to, Some(&rd), Some(&mut rtv))? };
            let (w, h) = (desc.Width as f64 / div, desc.Height as f64 / div);
            self.target(&got(rtv)?, w, h, false);
            let d = Draw {
                rect: [0.0, 0.0, w as f32, h as f32],
                p: [f4(src), [0.0; 4], [0.0; 4], [0.0; 4]],
                canvas: [w as f32, h as f32],
                ..Default::default()
            };
            self.draw(ps, &d, [Some(from.clone()), None]);
        }
        self.unbind();
        Ok(())
    }
}

/// A decoded picture ready for sampling.
pub struct Nv12 {
    pub tex: ID3D11Texture2D,
    y: ID3D11ShaderResourceView,
    uv: ID3D11ShaderResourceView,
    pub w: u32,
    pub h: u32,
}

impl Nv12 {
    pub fn new(gpu: &Gpu, w: u32, h: u32) -> Result<Nv12> {
        let tex = gpu.texture(w, h, DXGI_FORMAT_NV12, D3D11_BIND_SHADER_RESOURCE)?;
        let view = |format| -> Result<ID3D11ShaderResourceView> {
            let d = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
                },
            };
            let mut v = None;
            // SAFETY: the view formats are the two planes of NV12.
            unsafe { gpu.device.CreateShaderResourceView(&tex, Some(&d), Some(&mut v))? };
            got(v)
        };
        Ok(Nv12 { y: view(DXGI_FORMAT_R8_UNORM)?, uv: view(DXGI_FORMAT_R8G8_UNORM)?, tex, w, h })
    }
}

/// A picture to draw into, with optional reading back to memory.
pub struct Canvas {
    pub tex: ID3D11Texture2D,
    pub srv: ID3D11ShaderResourceView,
    rtv: ID3D11RenderTargetView,
    staging: Option<ID3D11Texture2D>,
    pub w: u32,
    pub h: u32,
}

impl Canvas {
    pub fn new(gpu: &Gpu, w: u32, h: u32, readable: bool) -> Result<Canvas> {
        let tex = gpu.texture(w, h, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE)?;
        let staging = if readable {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut t = None;
            // SAFETY: complete description and valid out pointer.
            unsafe { gpu.device.CreateTexture2D(&desc, None, Some(&mut t))? };
            Some(got(t)?)
        } else {
            None
        };
        Ok(Canvas { srv: gpu.srv(&tex)?, rtv: gpu.rtv(&tex)?, tex, staging, w, h })
    }

    /// Copy the finished picture into `out` as tightly packed RGBA.
    pub fn read(&self, gpu: &Gpu, out: &mut [u8]) -> Result<()> {
        let st = self.staging.as_ref().ok_or_else(|| AppError::Gpu("this picture cannot be read".into()))?;
        let row = self.w as usize * 4;
        if out.len() < row * self.h as usize {
            return Err(AppError::Gpu("preview buffer is too small".into()));
        }
        // SAFETY: the mapping covers `RowPitch * h` bytes and is released before returning.
        unsafe {
            gpu.ctx.CopyResource(st, &self.tex);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            gpu.ctx.Map(st, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            for (y, dst) in out.chunks_exact_mut(row).take(self.h as usize).enumerate() {
                std::ptr::copy_nonoverlapping(m.pData.cast::<u8>().add(y * m.RowPitch as usize), dst.as_mut_ptr(), row);
            }
            gpu.ctx.Unmap(st, 0);
        }
        Ok(())
    }
}

/// A background picture with its width and height.
type Picture = (ID3D11ShaderResourceView, f64, f64);

/// Draws a `Frame`. The only place finished pictures are made.
pub struct Compositor {
    dir: PathBuf,
    cursors: HashMap<Shape, (ID3D11ShaderResourceView, (f64, f64))>,
    badge: Option<(String, u32, ID3D11ShaderResourceView, f64)>,
    title: Option<(String, u32, ID3D11ShaderResourceView, f64)>,
    picture: Option<(String, Option<Picture>)>,
}

impl Compositor {
    /// `dir` is the project folder, where background pictures live.
    pub fn new(dir: PathBuf) -> Compositor {
        Compositor { dir, cursors: HashMap::new(), badge: None, title: None, picture: None }
    }

    /// `win` is the window of the recording onto `screen`, which differs for a take of another shape.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, gpu: &Gpu, f: &Frame, style: &Style, screen: Option<&Nv12>, win: Rect, cam: Option<&Nv12>, to: &Canvas) -> Result<()> {
        gpu.target(&to.rtv, f.w, f.h, true);
        let base = Draw { canvas: [f.w as f32, f.h as f32], alpha: 1.0, ..Default::default() };
        let full = [0.0, 0.0, f.w as f32, f.h as f32];
        self.background(gpu, f, style, base, full)?;

        if let Some(s) = f.shadow {
            shadow(gpu, base, f.content, f.radius, s);
        }
        let inside = Draw { clip: f4(f.content), radius: f.radius as f32, ..base };
        if let Some(v) = screen {
            // Blur only when the camera moves by more than a pixel while the shutter is open.
            let [a, b] = f.view;
            let sx = f.content.w / a.w;
            let sy = f.content.h / a.h;
            let moved = [(b.x - a.x) * sx, (b.y - a.y) * sy, (b.x + b.w - a.x - a.w) * sx, (b.y + b.h - a.y - a.h) * sy];
            let moved = moved.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let steps = if moved < 1.0 { 1.0 } else { (moved * 0.75).ceil().clamp(4.0, 24.0) };
            let (a, b) = if steps > 1.0 { (a, b) } else { (mid(a, b), mid(a, b)) };
            let bars = f32::from(u8::from(win.w > 1.0 || win.h > 1.0));
            let d = Draw {
                rect: f4(grow(f.content, 0.0)),
                p: [
                    view4(onto(win, expand(a, f.content))), view4(onto(win, expand(b, f.content))),
                    [v.w as f32, v.h as f32, steps as f32, 0.0], [bars, 0.0, 0.0, 0.0],
                ],
                ..inside
            };
            gpu.draw(Ps::Video, &d, [Some(v.y.clone()), Some(v.uv.clone())]);
            let now = mid(f.view[0], f.view[1]);
            for c in &f.covers {
                // The same place in the recording, for taking the colour from around it.
                let (kx, ky) = (now.w / f.content.w, now.h / f.content.h);
                let at = View { x: now.x + (c.x - f.content.x) * kx, y: now.y + (c.y - f.content.y) * ky, w: c.w * kx, h: c.h * ky };
                let clip = cross(*c, f.content);
                if clip.w <= 0.0 || clip.h <= 0.0 {
                    continue;
                }
                let d = Draw { rect: f4(grow(*c, 0.0)), clip: f4(clip), p: [[0.0; 4], view4(onto(win, at)), [0.0; 4], [bars, 0.0, 0.0, 0.0]], ..base };
                gpu.draw(Ps::Cover, &d, [Some(v.y.clone()), Some(v.uv.clone())]);
            }
        }
        let color = hex(&style.cursor.click_color);
        for r in &f.ripples {
            let area = Rect { x: r.x - r.r, y: r.y - r.r, w: r.r * 2.0, h: r.r * 2.0 };
            let d = Draw {
                rect: f4(grow(area, 1.0)),
                p: [
                    [r.x as f32, r.y as f32, r.r as f32, (r.r * 0.09).max(1.0) as f32],
                    [color[0], color[1], color[2], 1.0], [0.0; 4], [0.0; 4],
                ],
                alpha: r.alpha as f32,
                ..inside
            };
            gpu.draw(Ps::Ring, &d, [None, None]);
        }
        if let Some(c) = f.cursor {
            if let Entry::Vacant(e) = self.cursors.entry(c.shape) {
                let (b, hot) = art::cursor(c.shape);
                e.insert((gpu.upload(&b)?, hot));
            }
            if let Some((tex, hot)) = self.cursors.get(&c.shape) {
                let r = Rect { x: c.x - hot.0 * c.size, y: c.y - hot.1 * c.size, w: c.size, h: c.size };
                gpu.draw(Ps::Sprite, &Draw { rect: f4(r), alpha: c.alpha as f32, ..inside }, [Some(tex.clone()), None]);
            }
        }
        if let (Some(c), Some(v)) = (f.webcam, cam) {
            webcam(gpu, base, c, v);
        }
        if let Some(b) = &f.badge {
            let h = b.h.round().max(8.0) as u32;
            if self.badge.as_ref().is_none_or(|(l, k, ..)| *l != b.label || *k != h) {
                let img = art::badge(&b.label, h);
                self.badge = Some((b.label.clone(), h, gpu.upload(&img)?, img.w as f64));
            }
            if let Some((_, h, tex, w)) = &self.badge {
                let r = Rect { x: (b.cx - w / 2.0).round(), y: (b.cy - *h as f64 / 2.0).round(), w: *w, h: *h as f64 };
                gpu.draw(Ps::Sprite, &Draw { rect: f4(r), clip: full, alpha: b.alpha as f32, ..base }, [Some(tex.clone()), None]);
            }
        }
        if let Some(b) = &f.title {
            let h = b.h.round().max(8.0) as u32;
            if self.title.as_ref().is_none_or(|(l, k, ..)| *l != b.label || *k != h) {
                let img = art::title(&b.label, h);
                self.title = Some((b.label.clone(), h, gpu.upload(&img)?, img.w as f64));
            }
            if let Some((_, h, tex, w)) = &self.title {
                let r = Rect { x: (b.cx - w / 2.0).round(), y: (b.cy - *h as f64 / 2.0).round(), w: *w, h: *h as f64 };
                gpu.draw(Ps::Sprite, &Draw { rect: f4(r), clip: full, alpha: b.alpha as f32, ..base }, [Some(tex.clone()), None]);
            }
        }
        gpu.unbind();
        Ok(())
    }

    fn background(&mut self, gpu: &Gpu, f: &Frame, style: &Style, base: Draw, full: [f32; 4]) -> Result<()> {
        let solid = |from: [f32; 3], to: [f32; 3], angle: f64| {
            let a = angle.to_radians();
            let c = |v: [f32; 3]| [v[0], v[1], v[2], 1.0];
            let d = Draw { rect: full, p: [c(from), c(to), [a.sin() as f32, -a.cos() as f32, 0.0, 0.0], [0.0; 4]], ..base };
            gpu.draw(Ps::Gradient, &d, [None, None]);
        };
        match &style.background {
            Background::Solid { color } => solid(hex(color), hex(color), 0.0),
            Background::Gradient { from, to, angle } => solid(hex(from), hex(to), *angle),
            Background::Image { file, blur } => {
                if self.picture.as_ref().is_none_or(|p| p.0 != *file) {
                    let img = (!file.is_empty()).then(|| image::open(self.dir.join(file)).ok()).flatten();
                    let tex = match img {
                        Some(i) => {
                            // Four thousand pixels is enough for every export size.
                            let i = if i.width().max(i.height()) > 4096 { i.thumbnail(4096, 4096) } else { i }.to_rgba8();
                            let (w, h) = i.dimensions();
                            Some((gpu.upload(&Bitmap { w, h, px: i.into_raw() })?, w as f64, h as f64))
                        }
                        None => None,
                    };
                    self.picture = Some((file.clone(), tex));
                }
                match self.picture.as_ref().and_then(|p| p.1.as_ref()) {
                    Some((tex, w, h)) => {
                        let r = (f.w / f.h) / (w / h);
                        let (vw, vh) = (r.min(1.0), (1.0 / r).min(1.0));
                        let src = [((1.0 - vw) / 2.0) as f32, ((1.0 - vh) / 2.0) as f32, vw as f32, vh as f32];
                        // Blur follows the picture, not the output size.
                        let b = blur * 0.06 * w.min(*h);
                        let d = Draw { rect: full, p: [src, [b as f32, 0.0, 0.0, 0.0], [0.0; 4], [0.0; 4]], ..base };
                        gpu.draw(Ps::Picture, &d, [Some(tex.clone()), None]);
                    }
                    None => solid([0.16; 3], [0.16; 3], 0.0),
                }
            }
        }
        Ok(())
    }
}

fn cross(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect { x, y, w: (a.x + a.w).min(b.x + b.w) - x, h: (a.y + a.h).min(b.y + b.h) - y }
}

/// A view of the recording as a view of the take behind it.
fn onto(win: Rect, v: View) -> View {
    View { x: win.x + v.x * win.w, y: win.y + v.y * win.h, w: v.w * win.w, h: v.h * win.h }
}

fn view4(v: View) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.w as f32, v.h as f32]
}

fn mid(a: View, b: View) -> View {
    View { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0, w: (a.w + b.w) / 2.0, h: (a.h + b.h) / 2.0 }
}

/// The quad is snapped outward to whole pixels, so widen the view by the same amount.
fn expand(v: View, c: Rect) -> View {
    let g = grow(c, 0.0);
    let (sx, sy) = (v.w / c.w, v.h / c.h);
    View { x: v.x + (g.x - c.x) * sx, y: v.y + (g.y - c.y) * sy, w: g.w * sx, h: g.h * sy }
}

fn shadow(gpu: &Gpu, base: Draw, r: Rect, radius: f64, s: Shadow) {
    let d = Draw {
        rect: f4(grow(r, s.blur * 2.0 + s.dy)),
        clip: f4(r),
        p: [[s.blur as f32, s.dy as f32, 0.0, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]],
        radius: radius as f32,
        alpha: s.alpha as f32,
        ..base
    };
    gpu.draw(Ps::Shadow, &d, [None, None]);
}

fn webcam(gpu: &Gpu, base: Draw, c: Cam, v: &Nv12) {
    shadow(gpu, base, c.rect, c.radius, c.shadow);
    let r = (c.rect.w / c.rect.h) / (v.w as f64 / v.h as f64);
    let (vw, vh) = (r.min(1.0), (1.0 / r).min(1.0));
    let view = view4(expand(View { x: (1.0 - vw) / 2.0, y: (1.0 - vh) / 2.0, w: vw, h: vh }, c.rect));
    let d = Draw {
        rect: f4(grow(c.rect, 0.0)),
        clip: f4(c.rect),
        p: [view, view, [v.w as f32, v.h as f32, 1.0, f32::from(c.mirror)], [0.0; 4]],
        radius: c.radius as f32,
        ..base
    };
    gpu.draw(Ps::Video, &d, [Some(v.y.clone()), Some(v.uv.clone())]);
}

