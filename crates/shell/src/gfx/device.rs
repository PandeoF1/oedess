//! The one Direct3D device, its pipeline, and the compiled shaders.

use std::cell::{RefCell, RefMut};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use oedess_core::geom::Rect;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Direct2D::{
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_PACK_MATRIX_ROW_MAJOR};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::core::{Interface, PCSTR, Result, s};

use super::draw::Inst;

const SOURCE: &str = include_str!("shader.hlsl");
const SNOW: &str = concat!(include_str!("shader.hlsl"), include_str!("snow.hlsl"));
const MAN: &str = concat!(include_str!("shader.hlsl"), include_str!("snow.hlsl"), include_str!("snowman.hlsl"));
/// What each of them has to offer.
const ENTRIES: [(PCSTR, PCSTR); 5] = [
    (s!("vs_main"), s!("vs_5_0")),
    (s!("ps_ui"), s!("ps_5_0")),
    (s!("ps_glass"), s!("ps_5_0")),
    (s!("vs_screen"), s!("vs_5_0")),
    (s!("ps_blur"), s!("ps_5_0")),
];
const SNOW_ENTRIES: [(PCSTR, PCSTR); 2] = [(s!("vs_snow"), s!("vs_5_0")), (s!("ps_snow"), s!("ps_5_0"))];
const MAN_ENTRIES: [(PCSTR, PCSTR); 1] = [(s!("ps_man"), s!("ps_5_0"))];
/// The height of a bank, in pixels, that its texture writes as 1.
pub const HIGH: f32 = 512.0;
const MAX_INSTANCES: usize = 512;

pub struct Gfx {
    pub device: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub d2d: ID2D1DeviceContext,
    pub d2d_factory: ID2D1Factory1,
    pub dwrite: IDWriteFactory,
    vs: ID3D11VertexShader,
    ps_ui: ID3D11PixelShader,
    ps_glass: ID3D11PixelShader,
    /// Made the first time it snows: most people never see it.
    snow: RefCell<Snow>,
    layout: ID3D11InputLayout,
    vs_screen: ID3D11VertexShader,
    ps_blur: ID3D11PixelShader,
    instances: ID3D11Buffer,
    frame_cb: ID3D11Buffer,
    blur_cb: ID3D11Buffer,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    raster_scissor: ID3D11RasterizerState,
    sampler: ID3D11SamplerState,
    /// Everything is drawn by the processor: a virtual machine, or a missing driver.
    pub software: bool,
    /// Name of the graphics card.
    pub name: String,
    /// How the kernel calls it, and the memory it has of its own.
    pub luid: LUID,
    pub memory: u64,
}

/// A texture that shaders can read, and optionally draw into.
#[derive(Clone)]
pub struct Texture {
    pub tex: ID3D11Texture2D,
    pub srv: ID3D11ShaderResourceView,
    pub rtv: Option<ID3D11RenderTargetView>,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Pass {
    Ui,
    Glass,
    Snow,
    Man,
}

/// The shaders of the snow take seconds to compile. That is done next to everything else, once per version. It snows as soon as there
/// is snow: those made of it come later, and nobody has rolled one by then.
enum Snow {
    Unknown,
    Coming(Receiver<Compiled>),
    Ready(SnowKit),
    Missing,
}

type Compiled = Result<Vec<Vec<u8>>>;

struct SnowKit {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    ps_man: Option<ID3D11PixelShader>,
    later: Option<Receiver<Compiled>>,
    /// Numbers thrown beforehand, that all its roughness is made of, and how to read them: the same again past the edge.
    dice: ID3D11ShaderResourceView,
    again: ID3D11SamplerState,
    /// How high the banks are. See `heights`.
    high: Option<(ID3D11Texture2D, ID3D11ShaderResourceView, (u32, u32))>,
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let (device, ctx) = create_device()?;
            let dxgi: IDXGIDevice1 = device.cast()?;
            // One frame of latency: the dock must follow the pointer, not trail behind it.
            let _ = dxgi.SetMaximumFrameLatency(1);
            let card = dxgi.GetAdapter()?.GetDesc()?;

            let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = d2d_factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let code = programs("shaders", SOURCE, &ENTRIES)?;
            let (mut vs, mut vs_screen) = (None, None);
            let (mut ps_ui, mut ps_glass, mut ps_blur) = (None, None, None);
            device.CreateVertexShader(&code[0], None, Some(&mut vs))?;
            device.CreatePixelShader(&code[1], None, Some(&mut ps_ui))?;
            device.CreatePixelShader(&code[2], None, Some(&mut ps_glass))?;
            device.CreateVertexShader(&code[3], None, Some(&mut vs_screen))?;
            device.CreatePixelShader(&code[4], None, Some(&mut ps_blur))?;

            let names = [s!("RECT"), s!("AUX"), s!("COLORA"), s!("COLORB"), s!("PARAMA"), s!("PARAMB")];
            let elements = names.map(|name| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                AlignedByteOffset: D3D11_APPEND_ALIGNED_ELEMENT,
                InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
                InstanceDataStepRate: 1,
                ..Default::default()
            });
            let mut layout = None;
            device.CreateInputLayout(&elements, &code[0], Some(&mut layout))?;

            let mut blend = None;
            let mut desc = D3D11_BLEND_DESC::default();
            desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(&desc, Some(&mut blend))?;

            let (mut raster, mut raster_scissor) = (None, None);
            let mut desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            device.CreateRasterizerState(&desc, Some(&mut raster))?;
            desc.ScissorEnable = true.into();
            device.CreateRasterizerState(&desc, Some(&mut raster_scissor))?;

            let mut sampler = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    // Icons are minified; a slight bias keeps them crisp.
                    MipLODBias: -0.6,
                    MaxLOD: D3D11_FLOAT32_MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;

            Ok(Self {
                instances: dynamic_buffer(&device, MAX_INSTANCES * size_of::<Inst>(), D3D11_BIND_VERTEX_BUFFER)?,
                frame_cb: dynamic_buffer(&device, 64, D3D11_BIND_CONSTANT_BUFFER)?,
                blur_cb: dynamic_buffer(&device, 16, D3D11_BIND_CONSTANT_BUFFER)?,
                vs: vs.unwrap(),
                ps_ui: ps_ui.unwrap(),
                ps_glass: ps_glass.unwrap(),
                snow: RefCell::new(Snow::Unknown),
                layout: layout.unwrap(),
                vs_screen: vs_screen.unwrap(),
                ps_blur: ps_blur.unwrap(),
                blend: blend.unwrap(),
                raster: raster.unwrap(),
                raster_scissor: raster_scissor.unwrap(),
                sampler: sampler.unwrap(),
                // Microsoft's basic renderer has a fixed identity.
                software: dxgi.GetAdapter()?.GetDesc()?.VendorId == 0x1414,
                name: crate::sys::from_wide(&card.Description),
                luid: card.AdapterLuid,
                memory: card.DedicatedVideoMemory as u64,
                device,
                ctx,
                d2d,
                d2d_factory,
                dwrite,
            })
        }
    }

    /// A BGRA texture; `pixels` is premultiplied and tightly packed.
    pub fn texture(&self, w: u32, h: u32, pixels: Option<&[u8]>, target: bool) -> Result<Texture> {
        self.texture_with(w, h, pixels, target, 0)
    }

    /// A texture that another device can open and write to.
    pub fn shared(&self, w: u32, h: u32) -> Result<Texture> {
        self.texture_with(w, h, None, true, D3D11_RESOURCE_MISC_SHARED.0 as u32)
    }

    fn texture_with(&self, w: u32, h: u32, pixels: Option<&[u8]>, target: bool, misc: u32) -> Result<Texture> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | if target { D3D11_BIND_RENDER_TARGET.0 } else { 0 }) as u32,
            MiscFlags: misc,
            ..Default::default()
        };
        let init = pixels.map(|p| {
            assert_eq!(p.len(), (w * h * 4) as usize);
            D3D11_SUBRESOURCE_DATA { pSysMem: p.as_ptr().cast(), SysMemPitch: w * 4, SysMemSlicePitch: 0 }
        });
        unsafe {
            let (mut tex, mut srv, mut rtv) = (None, None, None);
            self.device.CreateTexture2D(&desc, init.as_ref().map(|i| i as *const _), Some(&mut tex))?;
            let tex: ID3D11Texture2D = tex.unwrap();
            self.device.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
            if target {
                self.device.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
            }
            Ok(Texture { tex, srv: srv.unwrap(), rtv, w, h })
        }
    }

    /// Draws `runs` of instances into `rtv`.
    pub(super) fn submit(
        &self,
        target: &super::draw::Target,
        light: [f32; 8],
        insts: &[Inst],
        runs: &[super::draw::Run],
        views: [Option<ID3D11ShaderResourceView>; 5],
        covers: [Option<ID3D11ShaderResourceView>; 2],
    ) -> Result<()> {
        unsafe {
            let c = &self.ctx;
            let (w, h) = target.size;
            let frame = [[2.0 / w, 2.0 / h, 0.0, target.scale], target.backdrop];
            let mut all = [0.0f32; 16];
            all[..8].copy_from_slice(frame.as_flattened());
            all[8..].copy_from_slice(&light);
            self.write(&self.frame_cb, &all)?;

            c.OMSetRenderTargets(Some(&[Some(target.rtv.clone())]), None);
            if target.clear {
                c.ClearRenderTargetView(target.rtv, &[0.0; 4]);
            }
            let (x, y) = target.origin;
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: x, TopLeftY: y, Width: w, Height: h, MinDepth: 0.0, MaxDepth: 1.0 }]));
            c.RSSetState(&self.raster);
            let cut = runs.iter().any(|r| r.2.is_some());
            if cut {
                c.RSSetState(&self.raster_scissor);
            }
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.IASetInputLayout(&self.layout);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.VSSetShader(&self.vs, None);
            c.VSSetConstantBuffers(0, Some(&[Some(self.frame_cb.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.frame_cb.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&views));
            if covers[0].is_some() || covers[1].is_some() {
                c.PSSetShaderResources(7, Some(&covers));
            }

            let kit = self.kit();
            let (mut start, mut snowing) = (0usize, false);
            for &(pass, count, clip) in runs {
                if cut {
                    let [l, t, r, b] = clip.unwrap_or([0, 0, w.ceil() as i32, h.ceil() as i32]);
                    let (dx, dy) = (x as i32, y as i32);
                    c.RSSetScissorRects(Some(&[windows::Win32::Foundation::RECT {
                        left: l + dx,
                        top: t + dy,
                        right: r + dx,
                        bottom: b + dy,
                    }]));
                }
                let snows = matches!(pass, Pass::Snow | Pass::Man);
                if snows != snowing {
                    snowing = snows;
                    let kit = kit.as_ref().filter(|_| snows);
                    c.VSSetShader(kit.map_or(&self.vs, |k| &k.vs), None);
                    c.PSSetShaderResources(5, Some(&[kit.and_then(|k| Some(k.high.as_ref()?.1.clone())), kit.map(|k| k.dice.clone())]));
                    if let Some(k) = kit {
                        c.PSSetSamplers(1, Some(&[Some(k.again.clone())]));
                    }
                }
                let shader = match pass {
                    Pass::Ui => Some(&self.ps_ui),
                    Pass::Glass => Some(&self.ps_glass),
                    Pass::Snow => kit.as_ref().map(|k| &k.ps),
                    Pass::Man => kit.as_ref().and_then(|k| k.ps_man.as_ref()),
                };
                let Some(shader) = shader else {
                    start += count as usize;
                    continue;
                };
                c.PSSetShader(shader, None);
                for chunk in insts[start..start + count as usize].chunks(MAX_INSTANCES) {
                    self.write(&self.instances, chunk)?;
                    let (stride, offset) = (size_of::<Inst>() as u32, 0);
                    c.IASetVertexBuffers(0, 1, Some(&Some(self.instances.clone())), Some(&stride), Some(&offset));
                    c.DrawInstanced(4, chunk.len() as u32, 0, 0);
                }
                start += count as usize;
            }
            c.OMSetRenderTargets(None, None);
            c.PSSetShaderResources(0, Some(&[None, None, None, None, None]));
            Ok(())
        }
    }

    fn kit(&self) -> Option<RefMut<'_, SnowKit>> {
        RefMut::filter_map(self.snow.borrow_mut(), |s| if let Snow::Ready(k) = s { Some(k) } else { None }).ok()
    }

    /// Whether snow can be drawn. The first time, that takes a moment: `wait` for it, or ask again.
    pub fn can_snow(&self, wait: bool) -> bool {
        let mut snow = self.snow.borrow_mut();
        if let Snow::Unknown = *snow {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(programs("snow", SNOW, &SNOW_ENTRIES));
                let _ = tx.send(programs("snowman", MAN, &MAN_ENTRIES));
            });
            *snow = Snow::Coming(rx);
        }
        let next = |rx: &Receiver<Compiled>| match if wait { rx.recv().map_err(|_| TryRecvError::Disconnected) } else { rx.try_recv() } {
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(windows::Win32::Foundation::E_FAIL.into())),
            Ok(code) => Some(code),
        };
        if let Snow::Coming(rx) = &*snow {
            let Some(code) = next(rx) else { return false };
            let made = code.and_then(|c| self.make_snow(&c));
            *snow = match (made, std::mem::replace(&mut *snow, Snow::Missing)) {
                (Ok(k), Snow::Coming(rx)) => Snow::Ready(SnowKit { later: Some(rx), ..k }),
                (Err(e), _) => {
                    crate::log(&format!("it cannot snow: {e}"));
                    Snow::Missing
                }
                _ => Snow::Missing,
            };
        }
        let Snow::Ready(kit) = &mut *snow else { return false };
        if let Some(code) = kit.later.as_ref().and_then(next) {
            kit.later = None;
            let mut ps = None;
            match code.and_then(|c| unsafe { self.device.CreatePixelShader(&c[0], None, Some(&mut ps)) }) {
                Ok(()) => kit.ps_man = ps,
                Err(e) => crate::log(&format!("no snowmen: {e}")),
            }
        }
        true
    }

    fn make_snow(&self, code: &[Vec<u8>]) -> Result<SnowKit> {
        unsafe {
            let (mut vs, mut ps) = (None, None);
            self.device.CreateVertexShader(&code[0], None, Some(&mut vs))?;
            self.device.CreatePixelShader(&code[1], None, Some(&mut ps))?;
            let desc = D3D11_TEXTURE3D_DESC {
                Width: 32,
                Height: 32,
                Depth: 32,
                MipLevels: 1,
                Format: DXGI_FORMAT_R16_UNORM,
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            // The same throws every time.
            let mut x = 0x9e37_79b9u32;
            let mut dice = || {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 16) as u16
            };
            let all: Vec<u16> = (0..32 * 32 * 32).map(|_| dice()).collect();
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: all.as_ptr().cast(), SysMemPitch: 64, SysMemSlicePitch: 64 * 32 };
            let (mut tex, mut srv, mut again) = (None, None, None);
            self.device.CreateTexture3D(&desc, Some(&data), Some(&mut tex))?;
            self.device.CreateShaderResourceView(&tex.unwrap(), None, Some(&mut srv))?;
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_WRAP,
                AddressV: D3D11_TEXTURE_ADDRESS_WRAP,
                AddressW: D3D11_TEXTURE_ADDRESS_WRAP,
                MaxLOD: D3D11_FLOAT32_MAX,
                ..Default::default()
            };
            self.device.CreateSamplerState(&desc, Some(&mut again))?;
            Ok(SnowKit {
                vs: vs.unwrap(),
                ps: ps.unwrap(),
                ps_man: None,
                later: None,
                dice: srv.unwrap(),
                again: again.unwrap(),
                high: None,
            })
        }
    }

    /// How high the snow is, for all banks: `w` numbers per row, 65535 for `HIGH`.
    pub fn heights(&self, w: u32, all: &[u16]) -> Result<()> {
        let Some(mut kit) = self.kit() else { return Ok(()) };
        let h = all.len() as u32 / w.max(1);
        if w == 0 || h == 0 {
            return Ok(());
        }
        unsafe {
            if kit.high.as_ref().is_none_or(|t| t.2.0 != w || t.2.1 < h) {
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h.next_multiple_of(64),
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R16_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                };
                let (mut tex, mut srv) = (None, None);
                self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
                let tex: ID3D11Texture2D = tex.unwrap();
                self.device.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
                kit.high = Some((tex, srv.unwrap(), (w, desc.Height)));
            }
            let part = D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            let tex = &kit.high.as_ref().unwrap().0;
            self.ctx.UpdateSubresource(tex, 0, Some(&part), all.as_ptr().cast(), w * 2, 0);
        }
        Ok(())
    }

    /// Gives back what the snow needed.
    pub fn no_more_snow(&self) {
        *self.snow.borrow_mut() = Snow::Unknown;
    }

    /// One direction of a Gaussian blur from `src` into `dst`, limited to `area` (in uv).
    pub(super) fn blur(&self, src: &Texture, dst: &Texture, step: [f32; 2], sigma: f32, area: Rect) -> Result<()> {
        self.pass(src, dst, [step[0], step[1], sigma, 0.0], area, false)
    }

    /// `src` made smaller. Every pixel counts: skipping some makes patterns out of text.
    pub(super) fn shrink(&self, src: &Texture, dst: &Texture, area: Rect) -> Result<()> {
        // Texels of the source under one of the result, and how many samples, each worth two by two, that takes.
        let (kx, ky) = (src.w as f32 / dst.w as f32, src.h as f32 / dst.h as f32);
        let n = (kx.max(ky) * 0.5).ceil().clamp(1.0, 8.0);
        self.pass(src, dst, [kx / n / src.w as f32, ky / n / src.h as f32, 0.0, n], area, false)
    }

    /// `src` over `dst`, stretched to its size. `blend`: what is transparent in it lets `dst` through.
    pub(super) fn lay(&self, src: &Texture, dst: &Texture, area: Rect, blend: bool) -> Result<()> {
        self.pass(src, dst, [0.0, 0.0, 0.0, -1.0], area, blend)
    }

    /// All of `src` over the part `at` of `dst`, in pixels: left, top, width, height. It may go past the edges.
    pub fn put(&self, src: &Texture, dst: &Texture, at: [f32; 4], blend: bool) -> Result<()> {
        self.put_in(src, dst, at, Rect::new(0.0, 0.0, 1.0, 1.0), blend)
    }

    /// The same, inside `area` (0..=1) of `dst`.
    pub(super) fn put_in(&self, src: &Texture, dst: &Texture, at: [f32; 4], area: Rect, blend: bool) -> Result<()> {
        self.pass_at(src, dst, [0.0, 0.0, 0.0, -1.0], area, blend, at)
    }

    /// Lets shaders read a texture that somebody else has made.
    pub fn view(&self, tex: ID3D11Texture2D) -> Result<Texture> {
        unsafe {
            let (mut srv, mut desc) = (None, D3D11_TEXTURE2D_DESC::default());
            tex.GetDesc(&mut desc);
            self.device.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
            Ok(Texture { tex, srv: srv.unwrap(), rtv: None, w: desc.Width, h: desc.Height })
        }
    }

    fn pass(&self, src: &Texture, dst: &Texture, how: [f32; 4], area: Rect, blend: bool) -> Result<()> {
        self.pass_at(src, dst, how, area, blend, [0.0, 0.0, dst.w as f32, dst.h as f32])
    }

    fn pass_at(&self, src: &Texture, dst: &Texture, how: [f32; 4], area: Rect, blend: bool, at: [f32; 4]) -> Result<()> {
        use windows::Win32::Foundation::RECT;
        unsafe {
            let c = &self.ctx;
            self.write(&self.blur_cb, &how)?;
            let (w, h) = (dst.w as f32, dst.h as f32);
            c.PSSetShaderResources(0, Some(&[None]));
            c.OMSetRenderTargets(Some(std::slice::from_ref(&dst.rtv)), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: at[0],
                TopLeftY: at[1],
                Width: at[2],
                Height: at[3],
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            c.RSSetState(&self.raster_scissor);
            c.RSSetScissorRects(Some(&[RECT {
                left: (area.x * w).floor().max(0.0) as i32,
                top: (area.y * h).floor().max(0.0) as i32,
                right: (area.right() * w).ceil().min(w) as i32,
                bottom: (area.bottom() * h).ceil().min(h) as i32,
            }]));
            c.OMSetBlendState(if blend { Some(&self.blend) } else { None }, None, u32::MAX);
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs_screen, None);
            c.PSSetShader(&self.ps_blur, None);
            c.PSSetConstantBuffers(1, Some(&[Some(self.blur_cb.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&[Some(src.srv.clone())]));
            c.Draw(3, 0);
            c.OMSetRenderTargets(None, None);
            c.PSSetShaderResources(0, Some(&[None]));
            Ok(())
        }
    }

    unsafe fn write<T: Copy>(&self, buffer: &ID3D11Buffer, data: &[T]) -> Result<()> {
        unsafe {
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), map.pData.cast(), data.len());
            self.ctx.Unmap(buffer, 0);
            Ok(())
        }
    }

    /// Bytes of the graphics card that are ours at the moment.
    pub fn memory_used(&self) -> Option<u64> {
        unsafe {
            let adapter: IDXGIAdapter3 = self.device.cast::<IDXGIDevice>().ok()?.GetAdapter().ok()?.cast().ok()?;
            let mut i = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut i).ok()?;
            Some(i.CurrentUsage)
        }
    }

    /// Lets the driver and the heap drop what they keep for a busy application. Called when the shell goes idle.
    pub fn trim(&self) {
        unsafe {
            // Version 1, no flags. Without it, Windows holds on to what was freed.
            let how = [1u32, 0];
            let _ = HeapSetInformation(None, HeapOptimizeResources, Some(how.as_ptr().cast()), size_of_val(&how));
            self.ctx.ClearState();
            self.ctx.Flush();
            if let Ok(d) = self.device.cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }
}

unsafe fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    unsafe {
        let adapter = CreateDXGIFactory1::<IDXGIFactory6>().ok().and_then(|f| display_adapter(&f));
        let attempts = [(adapter, D3D_DRIVER_TYPE_UNKNOWN), (None, D3D_DRIVER_TYPE_HARDWARE), (None, D3D_DRIVER_TYPE_WARP)];
        let mut last = windows::core::Error::from_hresult(DXGI_ERROR_UNSUPPORTED);
        for (adapter, kind) in attempts {
            if kind == D3D_DRIVER_TYPE_UNKNOWN && adapter.is_none() {
                continue;
            }
            match device_on(adapter.as_ref(), kind) {
                Ok(d) => return Ok(d),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

/// The card the main monitor is plugged into: the screen can only be captured from there. On a laptop with two of them that
/// is normally the small one, and the big one stays asleep. A desktop computer may also have one that drives nothing.
unsafe fn display_adapter(f: &IDXGIFactory6) -> Option<IDXGIAdapter> {
    let at = |i| unsafe { f.EnumAdapterByGpuPreference::<IDXGIAdapter>(i, DXGI_GPU_PREFERENCE_MINIMUM_POWER).ok() };
    let all: Vec<IDXGIAdapter> = (0..).map_while(at).collect();
    let main = |a: &&IDXGIAdapter| {
        let mut outputs = (0..).map_while(|i| unsafe { a.EnumOutputs(i).ok()?.GetDesc().ok() }).map(|d| d.DesktopCoordinates);
        outputs.any(|r| (r.left, r.top) == (0, 0))
    };
    let any = |a: &&IDXGIAdapter| unsafe { a.EnumOutputs(0) }.is_ok();
    all.iter().find(main).or_else(|| all.iter().find(any)).or(all.first()).cloned()
}

pub fn device_on(adapter: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut ctx) = (None, None);
    unsafe {
        D3D11CreateDevice(
            adapter,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut ctx),
        )?
    };
    Ok((device.unwrap(), ctx.unwrap()))
}

unsafe fn dynamic_buffer(device: &ID3D11Device, size: usize, bind: D3D11_BIND_FLAG) -> Result<ID3D11Buffer> {
    unsafe {
        let mut b = None;
        device.CreateBuffer(
            &D3D11_BUFFER_DESC {
                ByteWidth: size as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: bind.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            },
            None,
            Some(&mut b),
        )?;
        Ok(b.unwrap())
    }
}

/// Compiled shaders, one after the other as in `entries`. They are kept in a file: this is only slow the first time.
fn programs(name: &str, source: &str, entries: &[(PCSTR, PCSTR)]) -> Result<Vec<Vec<u8>>> {
    // FNV-1a of the source: a new shader gets a new file.
    let hash = source.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let folder = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("oedess"));
    let path = folder.as_ref().map(|d| d.join(format!("{name}-{hash:016x}.bin")));
    let kept = path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| unpack(&b));
    if let Some(code) = kept.filter(|c| c.len() == entries.len()) {
        return Ok(code);
    }
    let code = entries.iter().map(|(entry, model)| compile(source, *entry, *model)).collect::<Result<Vec<_>>>()?;
    if let (Some(folder), Some(path)) = (folder, path) {
        // Best effort: without a cache the shaders are simply compiled again next time.
        let _ = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&path, pack(&code)));
        // Those of earlier versions are of no use to anybody.
        let old = |f: &std::fs::DirEntry| f.path() != path && f.file_name().to_string_lossy().starts_with(&format!("{name}-"));
        for f in std::fs::read_dir(folder).into_iter().flatten().flatten().filter(old) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    Ok(code)
}

fn pack(code: &[Vec<u8>]) -> Vec<u8> {
    code.iter().flat_map(|c| (c.len() as u32).to_le_bytes().into_iter().chain(c.iter().copied())).collect()
}

fn unpack(mut b: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let (len, rest) = b.split_first_chunk::<4>()?;
        let (code, rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        if !code.starts_with(b"DXBC") {
            return None;
        }
        out.push(code.to_vec());
        b = rest;
    }
    Some(out)
}

type D3DCompileFn = unsafe extern "system" fn(
    *const core::ffi::c_void,
    usize,
    PCSTR,
    *const core::ffi::c_void,
    *const core::ffi::c_void,
    PCSTR,
    PCSTR,
    u32,
    u32,
    *mut *mut core::ffi::c_void,
    *mut *mut core::ffi::c_void,
) -> windows::core::HRESULT;

fn compile(source: &str, entry: PCSTR, model: PCSTR) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    unsafe {
        // Loaded by hand so that it can be unloaded right after.
        let dll = LoadLibraryExW(windows::core::w!("d3dcompiler_47.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let f = GetProcAddress(dll, s!("D3DCompile")).ok_or_else(windows::core::Error::from_thread)?;
        let f: D3DCompileFn = std::mem::transmute(f);
        let (mut code, mut errors) = (std::ptr::null_mut(), std::ptr::null_mut());
        let hr = f(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::null(),
            std::ptr::null(),
            std::ptr::null(),
            entry,
            model,
            D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_PACK_MATRIX_ROW_MAJOR,
            0,
            &mut code,
            &mut errors,
        );
        let take = |p: *mut core::ffi::c_void| {
            (!p.is_null()).then(|| {
                let b = ID3DBlob::from_raw(p);
                std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec()
            })
        };
        let (code, errors) = (take(code), take(errors));
        let _ = FreeLibrary(dll);
        hr.ok().map_err(|e| {
            let text = errors.map(|e| String::from_utf8_lossy(&e).into_owned()).unwrap_or_default();
            windows::core::Error::new(e.code(), format!("shader {}: {text}", entry.display()))
        })?;
        Ok(code.unwrap_or_default())
    }
}
