use eframe::egui::{self, ClippedPrimitive, ImageData, TextureFilter, TextureId, TexturesDelta};
use std::collections::HashMap;
use std::ffi::CStr;
use std::mem::size_of;
use std::ptr;
use windows::core::PCSTR;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};

const HLSL_SRC: &[u8] = b"\
cbuffer Uniforms : register(b0) {
    float2 screen_size;
    float2 _pad;
};

struct VSIn {
    float2 pos : POSITION;
    float2 uv  : TEXCOORD0;
    float4 col : COLOR0;
};

struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
    float4 col : COLOR0;
};

Texture2D tex0 : register(t0);
SamplerState samp0 : register(s0);

VSOut vs_main(VSIn v) {
    VSOut o;
    float2 ndc = (v.pos / screen_size) * float2(2.0, -2.0) + float2(-1.0, 1.0);
    o.pos = float4(ndc, 0.0, 1.0);
    o.uv = v.uv;
    o.col = v.col;
    return o;
}

float4 ps_main(VSOut p) : SV_Target {
    return p.col * tex0.Sample(samp0, p.uv);
}
\0";

#[repr(C)]
#[derive(Clone, Copy)]
struct Uniforms {
    screen_size: [f32; 2],
    _pad: [f32; 2],
}

struct GpuTexture {
    texture: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
    nearest: bool,
}

pub struct D3D11EguiRenderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    constant_buffer: ID3D11Buffer,
    rasterizer_state: ID3D11RasterizerState,
    blend_state: ID3D11BlendState,
    depth_stencil_state: ID3D11DepthStencilState,
    sampler_linear: ID3D11SamplerState,
    sampler_nearest: ID3D11SamplerState,
    vertex_buffer: Option<ID3D11Buffer>,
    vertex_capacity: usize,
    index_buffer: Option<ID3D11Buffer>,
    index_capacity: usize,
    textures: HashMap<TextureId, GpuTexture>,
}

impl D3D11EguiRenderer {
    pub fn new(device: ID3D11Device, context: ID3D11DeviceContext) -> Result<Self, String> {
        unsafe {
            let vs_blob = compile_shader(b"vs_main\0", b"vs_4_0\0")?;
            let ps_blob = compile_shader(b"ps_main\0", b"ps_4_0\0")?;

            let vs_bytes = std::slice::from_raw_parts(
                vs_blob.GetBufferPointer() as *const u8,
                vs_blob.GetBufferSize(),
            );
            let ps_bytes = std::slice::from_raw_parts(
                ps_blob.GetBufferPointer() as *const u8,
                ps_blob.GetBufferSize(),
            );

            let mut vs: Option<ID3D11VertexShader> = None;
            device
                .CreateVertexShader(vs_bytes, None, Some(&mut vs))
                .map_err(|e| format!("CreateVertexShader failed: {e:?}"))?;
            let vs = vs.ok_or("CreateVertexShader returned None")?;

            let mut ps: Option<ID3D11PixelShader> = None;
            device
                .CreatePixelShader(ps_bytes, None, Some(&mut ps))
                .map_err(|e| format!("CreatePixelShader failed: {e:?}"))?;
            let ps = ps.ok_or("CreatePixelShader returned None")?;

            let layout_desc = [
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(b"POSITION\0".as_ptr()),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R32G32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: 0,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(b"TEXCOORD\0".as_ptr()),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R32G32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: 8,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(b"COLOR\0".as_ptr()),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    InputSlot: 0,
                    AlignedByteOffset: 16,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
            ];

            let mut input_layout: Option<ID3D11InputLayout> = None;
            device
                .CreateInputLayout(&layout_desc, vs_bytes, Some(&mut input_layout))
                .map_err(|e| format!("CreateInputLayout failed: {e:?}"))?;
            let input_layout = input_layout.ok_or("CreateInputLayout returned None")?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Uniforms>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            let mut constant_buffer: Option<ID3D11Buffer> = None;
            device
                .CreateBuffer(&cb_desc, None, Some(&mut constant_buffer))
                .map_err(|e| format!("CreateBuffer(CB) failed: {e:?}"))?;
            let constant_buffer = constant_buffer.ok_or("CreateBuffer(CB) returned None")?;

            let rs_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                ScissorEnable: true.into(),
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut rasterizer_state: Option<ID3D11RasterizerState> = None;
            device
                .CreateRasterizerState(&rs_desc, Some(&mut rasterizer_state))
                .map_err(|e| format!("CreateRasterizerState failed: {e:?}"))?;
            let rasterizer_state =
                rasterizer_state.ok_or("CreateRasterizerState returned None")?;

            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend_state: Option<ID3D11BlendState> = None;
            device
                .CreateBlendState(&blend_desc, Some(&mut blend_state))
                .map_err(|e| format!("CreateBlendState failed: {e:?}"))?;
            let blend_state = blend_state.ok_or("CreateBlendState returned None")?;

            let ds_desc = D3D11_DEPTH_STENCIL_DESC {
                DepthEnable: false.into(),
                StencilEnable: false.into(),
                ..Default::default()
            };
            let mut depth_stencil_state: Option<ID3D11DepthStencilState> = None;
            device
                .CreateDepthStencilState(&ds_desc, Some(&mut depth_stencil_state))
                .map_err(|e| format!("CreateDepthStencilState failed: {e:?}"))?;
            let depth_stencil_state =
                depth_stencil_state.ok_or("CreateDepthStencilState returned None")?;

            let sampler_linear = create_sampler(&device, false)?;
            let sampler_nearest = create_sampler(&device, true)?;

            Ok(Self {
                device,
                context,
                vs,
                ps,
                input_layout,
                constant_buffer,
                rasterizer_state,
                blend_state,
                depth_stencil_state,
                sampler_linear,
                sampler_nearest,
                vertex_buffer: None,
                vertex_capacity: 0,
                index_buffer: None,
                index_capacity: 0,
                textures: HashMap::new(),
            })
        }
    }

    pub fn update_textures(&mut self, delta: &TexturesDelta) {
        for (id, image_delta) in &delta.set {
            let nearest = matches!(image_delta.options.magnification, TextureFilter::Nearest);
            let ImageData::Color(image) = &image_delta.image;
            let width = image.width() as u32;
            let height = image.height() as u32;
            if width == 0 || height == 0 {
                continue;
            }
            let raw_bytes: &[u8] = unsafe {
                std::slice::from_raw_parts(
                    image.pixels.as_ptr() as *const u8,
                    image.pixels.len() * 4,
                )
            };

            if let Some([x, y]) = image_delta.pos {
                if let Some(gpu_tex) = self.textures.get_mut(id) {
                    if x + width as usize <= gpu_tex.width as usize
                        && y + height as usize <= gpu_tex.height as usize
                    {
                        let r#box = D3D11_BOX {
                            left: x as u32,
                            top: y as u32,
                            front: 0,
                            right: x as u32 + width,
                            bottom: y as u32 + height,
                            back: 1,
                        };
                        unsafe {
                            self.context.UpdateSubresource(
                                &gpu_tex.texture,
                                0,
                                Some(&r#box),
                                raw_bytes.as_ptr() as *const _,
                                width * 4,
                                0,
                            );
                        }
                        gpu_tex.nearest = nearest;
                        continue;
                    }
                }
            }

            if let Some(gpu_tex) = self.create_gpu_texture(width, height, raw_bytes, nearest) {
                self.textures.insert(*id, gpu_tex);
            }
        }

        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    pub fn free_all_textures(&mut self) {
        self.textures.clear();
    }

    pub fn render(
        &mut self,
        rtv: &ID3D11RenderTargetView,
        width: u32,
        height: u32,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
    ) {
        if width == 0 || height == 0 {
            return;
        }

        unsafe {
            let clear = [0.0f32, 0.0, 0.0, 1.0];
            self.context.ClearRenderTargetView(rtv, &clear);
            self.context
                .OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);

            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            self.context.RSSetViewports(Some(&[vp]));

            // Update screen size constant buffer
            let screen_size = [
                width as f32 / pixels_per_point,
                height as f32 / pixels_per_point,
            ];
            let mut mapped_cb = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .context
                .Map(
                    &self.constant_buffer,
                    0,
                    D3D11_MAP_WRITE_DISCARD,
                    0,
                    Some(&mut mapped_cb),
                )
                .is_ok()
            {
                let u = Uniforms {
                    screen_size,
                    _pad: [0.0, 0.0],
                };
                ptr::copy_nonoverlapping(&u, mapped_cb.pData as *mut Uniforms, 1);
                self.context.Unmap(&self.constant_buffer, 0);
            }

            // Collect total vertex/index counts for a single dynamic upload per frame
            let mut total_verts = 0usize;
            let mut total_indices = 0usize;
            for prim in primitives {
                if let egui::epaint::Primitive::Mesh(mesh) = &prim.primitive {
                    total_verts += mesh.vertices.len();
                    total_indices += mesh.indices.len();
                }
            }
            if total_verts == 0 || total_indices == 0 {
                return;
            }

            self.ensure_vertex_buffer(total_verts);
            self.ensure_index_buffer(total_indices);

            let (Some(vb), Some(ib)) = (&self.vertex_buffer, &self.index_buffer) else {
                return;
            };

            // Upload all meshes into contiguous VB/IB regions
            let mut mapped_vb = D3D11_MAPPED_SUBRESOURCE::default();
            let mut mapped_ib = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .context
                .Map(vb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped_vb))
                .is_err()
            {
                return;
            }
            if self
                .context
                .Map(ib, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped_ib))
                .is_err()
            {
                self.context.Unmap(vb, 0);
                return;
            }

            let vb_dst = mapped_vb.pData as *mut egui::epaint::Vertex;
            let ib_dst = mapped_ib.pData as *mut u32;
            let mut v_offset = 0usize;
            let mut i_offset = 0usize;
            for prim in primitives {
                if let egui::epaint::Primitive::Mesh(mesh) = &prim.primitive {
                    ptr::copy_nonoverlapping(
                        mesh.vertices.as_ptr(),
                        vb_dst.add(v_offset),
                        mesh.vertices.len(),
                    );
                    ptr::copy_nonoverlapping(
                        mesh.indices.as_ptr(),
                        ib_dst.add(i_offset),
                        mesh.indices.len(),
                    );
                    v_offset += mesh.vertices.len();
                    i_offset += mesh.indices.len();
                }
            }
            self.context.Unmap(ib, 0);
            self.context.Unmap(vb, 0);

            // Pipeline state
            self.context
                .IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.IASetInputLayout(&self.input_layout);
            let stride = size_of::<egui::epaint::Vertex>() as u32;
            let offset = 0u32;
            self.context
                .IASetVertexBuffers(0, 1, Some(&Some(vb.clone())), Some(&stride), Some(&offset));
            self.context
                .IASetIndexBuffer(ib, DXGI_FORMAT_R32_UINT, 0);
            self.context.VSSetShader(&self.vs, None);
            self.context
                .VSSetConstantBuffers(0, Some(&[Some(self.constant_buffer.clone())]));
            self.context.PSSetShader(&self.ps, None);
            self.context.RSSetState(&self.rasterizer_state);
            self.context
                .OMSetBlendState(&self.blend_state, Some(&[0.0; 4]), 0xFFFFFFFF);
            self.context
                .OMSetDepthStencilState(&self.depth_stencil_state, 0);

            // Draw each clipped mesh
            let mut v_base = 0i32;
            let mut i_start = 0u32;
            for prim in primitives {
                let egui::epaint::Primitive::Mesh(mesh) = &prim.primitive else {
                    continue;
                };
                let count = mesh.indices.len() as u32;
                let v_count = mesh.vertices.len() as i32;

                if count > 0 {
                    let clip = prim.clip_rect;
                    let left = (clip.min.x * pixels_per_point).floor().clamp(0.0, width as f32) as i32;
                    let top = (clip.min.y * pixels_per_point).floor().clamp(0.0, height as f32) as i32;
                    let right = (clip.max.x * pixels_per_point).ceil().clamp(0.0, width as f32) as i32;
                    let bottom = (clip.max.y * pixels_per_point).ceil().clamp(0.0, height as f32) as i32;

                    if right > left && bottom > top {
                        if let Some(gpu_tex) = self.textures.get(&mesh.texture_id) {
                            let scissor = RECT {
                                left,
                                top,
                                right,
                                bottom,
                            };
                            self.context.RSSetScissorRects(Some(&[scissor]));
                            let sampler = if gpu_tex.nearest {
                                &self.sampler_nearest
                            } else {
                                &self.sampler_linear
                            };
                            self.context
                                .PSSetSamplers(0, Some(&[Some(sampler.clone())]));
                            self.context
                                .PSSetShaderResources(0, Some(&[Some(gpu_tex.srv.clone())]));
                            self.context.DrawIndexed(count, i_start, v_base);
                        }
                    }
                }

                v_base += v_count;
                i_start += count;
            }
        }
    }

    fn create_gpu_texture(
        &self,
        width: u32,
        height: u32,
        raw_bytes: &[u8],
        nearest: bool,
    ) -> Option<GpuTexture> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let init_data = D3D11_SUBRESOURCE_DATA {
                pSysMem: raw_bytes.as_ptr() as *const _,
                SysMemPitch: width * 4,
                SysMemSlicePitch: 0,
            };
            let mut texture: Option<ID3D11Texture2D> = None;
            self.device
                .CreateTexture2D(&desc, Some(&init_data), Some(&mut texture))
                .ok()?;
            let texture = texture?;

            let mut srv: Option<ID3D11ShaderResourceView> = None;
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut srv))
                .ok()?;
            let srv = srv?;

            Some(GpuTexture {
                texture,
                srv,
                width,
                height,
                nearest,
            })
        }
    }

    fn ensure_vertex_buffer(&mut self, required: usize) {
        if self.vertex_capacity >= required && self.vertex_buffer.is_some() {
            return;
        }
        let new_cap = (required * 2).max(4096);
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: (new_cap * size_of::<egui::epaint::Vertex>()) as u32,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut buf: Option<ID3D11Buffer> = None;
        unsafe {
            if self.device.CreateBuffer(&desc, None, Some(&mut buf)).is_ok() {
                self.vertex_buffer = buf;
                self.vertex_capacity = new_cap;
            }
        }
    }

    fn ensure_index_buffer(&mut self, required: usize) {
        if self.index_capacity >= required && self.index_buffer.is_some() {
            return;
        }
        let new_cap = (required * 2).max(16384);
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: (new_cap * size_of::<u32>()) as u32,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_INDEX_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut buf: Option<ID3D11Buffer> = None;
        unsafe {
            if self.device.CreateBuffer(&desc, None, Some(&mut buf)).is_ok() {
                self.index_buffer = buf;
                self.index_capacity = new_cap;
            }
        }
    }
}

unsafe fn compile_shader(entry: &[u8], target: &[u8]) -> Result<ID3DBlob, String> {
    let mut blob: Option<ID3DBlob> = None;
    let mut err_blob: Option<ID3DBlob> = None;
    let hr = unsafe {
        D3DCompile(
            HLSL_SRC.as_ptr() as *const _,
            HLSL_SRC.len() - 1,
            PCSTR::null(),
            None,
            None,
            PCSTR(entry.as_ptr()),
            PCSTR(target.as_ptr()),
            0,
            0,
            &mut blob,
            Some(&mut err_blob),
        )
    };
    if hr.is_err() {
        let msg = err_blob
            .map(|b| unsafe {
                CStr::from_ptr(b.GetBufferPointer() as *const i8)
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_else(|| format!("{hr:?}"));
        return Err(format!("D3DCompile failed: {msg}"));
    }
    blob.ok_or_else(|| "D3DCompile returned None".to_string())
}

unsafe fn create_sampler(device: &ID3D11Device, nearest: bool) -> Result<ID3D11SamplerState, String> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: if nearest {
            D3D11_FILTER_MIN_MAG_MIP_POINT
        } else {
            D3D11_FILTER_MIN_MAG_MIP_LINEAR
        },
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MinLOD: 0.0,
        MaxLOD: D3D11_FLOAT32_MAX,
        ..Default::default()
    };
    let mut sampler: Option<ID3D11SamplerState> = None;
    unsafe {
        device
            .CreateSamplerState(&desc, Some(&mut sampler))
            .map_err(|e| format!("CreateSamplerState failed: {e:?}"))?;
    }
    sampler.ok_or_else(|| "CreateSamplerState returned None".to_string())
}
