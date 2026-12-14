//! Minimal Windows Graphics Capture wrapper for the dao zai D3D11 spike.
//!
//! Uses polling (TryGetNextFrame) — no async event handler needed.
//! One D3D11 device drives both the swapchain and the capture frame pool, so
//! CopySubresourceRegion stays on the GPU: no cross-API sharing, no CPU readback,
//! and only the island-sized crop is kept as a sampled texture.

use windows::Win32::{
    Foundation::HWND,
    Graphics::{
        Direct3D11::{D3D11_BOX, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D},
        Dxgi::IDXGIDevice,
    },
};
use windows::core::Interface;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::factory;
use std::sync::atomic::{AtomicBool, Ordering};

/// 液态玻璃抓屏是否包含鼠标指针。默认关，避免光标污染主题采样。
static CURSOR_CAPTURE: AtomicBool = AtomicBool::new(false);
pub fn set_cursor_capture(enabled: bool) { CURSOR_CAPTURE.store(enabled, Ordering::Relaxed); }
fn cursor_capture() -> bool { CURSOR_CAPTURE.load(Ordering::Relaxed) }

/// 把裁剪框夹进实际帧与目标纹理；窗口移出屏幕时与旧整屏纹理一样靠 shader saturate 夹边。
fn clamped_crop(crop: (u32,u32,u32,u32), cap: (u32,u32), dst: (u32,u32)) -> Option<(u32,u32,u32,u32)> {
    let (cap_w, cap_h) = cap;
    let x = crop.0.min(cap_w.saturating_sub(1));
    let y = crop.1.min(cap_h.saturating_sub(1));
    let w = crop.2.min(cap_w - x).min(dst.0);
    let h = crop.3.min(cap_h - y).min(dst.1);
    (w > 0 && h > 0).then_some((x, y, w, h))
}

pub struct WgcCapture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession, // keep alive; Drop 里显式 Close 停止抓屏
    cursor_enabled: std::cell::Cell<bool>,
    width: u32,
    height: u32,
    diag_done: std::cell::Cell<bool>,
    size_checked: std::cell::Cell<bool>,
    size_warned: AtomicBool,
    /// 帧尺寸与 bg_tex 不一致（取走即清）。上层据此重建会话/纹理。
    size_mismatch: AtomicBool,
    /// 所抓显示器在虚拟桌面中的原点（物理像素），把窗口屏幕坐标换成纹理局部坐标用。
    capture_origin: (i32, i32),
}

impl Drop for WgcCapture {
    fn drop(&mut self) {
        // 显式关闭捕获会话，尽快停止 WGC 后台抓屏并释放帧池/驱动资源；
        // 不能只依赖 COM 引用计数延迟回收（懒释放时尤其需要立刻归还内存）。
        let _ = self.session.Close();
    }
}

impl WgcCapture {
    /// Capture the monitor that owns `hwnd` (not always the primary one).
    /// `device` should be the same device that drives the swapchain so
    /// CopyResource is a pure GPU-side operation.
    pub fn new(device: &ID3D11Device, hwnd: HWND) -> windows::core::Result<Self> {
        // WGC/WinRT requires a COM apartment. The app main thread may not have
        // one; initialize MTA (idempotent — RPC_E_CHANGED_MODE is harmless).
        let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        ) };

        // WinRT needs an IDirect3DDevice wrapping our DXGI device (same GPU).
        let dxgi: IDXGIDevice = device.cast()?;
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?;
        let d3d_device: IDirect3DDevice = inspectable.cast()?;

        // Create a capture item for the primary monitor via the interop factory.
        let interop: IGraphicsCaptureItemInterop =
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // 跨屏拖动后岛体可能在副屏：必须抓窗口所在屏，否则玻璃采样坐标对不上。
        let monitor = unsafe { windows::Win32::Graphics::Gdi::MonitorFromWindow(
            hwnd, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
        ) };
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let origin = if unsafe { GetMonitorInfoW(monitor, &mut mi).as_bool() } {
            (mi.rcMonitor.left, mi.rcMonitor.top)
        } else { (0, 0) };
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };

        // Use item.Size() (not monitor rect) per Microsoft guidance.
        let size = item.Size()?;
        let width = size.Width.max(1) as u32;
        let height = size.Height.max(1) as u32;

        // BufferCount=1：MAA 社区方案与 OBS 的区别在于我们每帧同步拷贝、不跨帧
        // 持有 Direct3D11CaptureFrame（grab_into 的循环已经丢弃旧帧），所以 1 帧
        // 足够且能少占一张全屏纹理。2560x1440 下省约 14MB 驱动/显存提交。
        // 代价是慢帧/深休眠时旧帧会被系统丢弃；对「取当前背景」的玻璃采样无害。
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &d3d_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            1,
            SizeInt32 { Width: width as i32, Height: height as i32 },
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        session.StartCapture()?;
        // Best-effort: hide the capture border (Windows 11 yellow frame).
        let _ = session.SetIsBorderRequired(false);
        // 光标默认不进画面；设置项可在运行期切换，sync 只在变化时调用系统。
        let _ = session.SetIsCursorCaptureEnabled(cursor_capture());

        Ok(Self { pool, session, cursor_enabled: std::cell::Cell::new(cursor_capture()), width, height,
                  diag_done: std::cell::Cell::new(false),
                  size_checked: std::cell::Cell::new(false),
                  size_warned: AtomicBool::new(false),
                  size_mismatch: AtomicBool::new(false),
                  capture_origin: origin })
    }

    pub fn size(&self) -> (u32, u32) { (self.width, self.height) }
    /// 所抓显示器在虚拟桌面中的原点（物理像素）。
    pub fn capture_origin(&self) -> (i32, i32) { self.capture_origin }

    fn sync_cursor_capture(&self) {
        let want = cursor_capture();
        if self.cursor_enabled.get() != want {
            let _ = self.session.SetIsCursorCaptureEnabled(want);
            self.cursor_enabled.set(want);
        }
    }

    /// 取走「帧尺寸与背景纹理不匹配」信号（取后清零，只报一次）。
    pub fn take_size_mismatch(&self) -> bool {
        self.size_mismatch.swap(false, Ordering::Relaxed)
    }

    /// Poll the newest frame and copy only `crop = (x, y, w, h)` in capture-pixel
    /// coordinates into `dst` (GPU-side, format must be B8G8R8A8_UNORM).
    /// OBS' WGC backend uses the same `CopySubresourceRegion(client_box)` pattern:
    /// the frame pool is still full-monitor, but we no longer keep a full-size
    /// background texture around just to sample the island-sized area.
    /// Returns true if a fresh frame was copied.
    pub fn grab_into(
        &self,
        ctx: &ID3D11DeviceContext,
        dst: &ID3D11Texture2D,
        crop: (u32, u32, u32, u32),
    ) -> bool {
        self.sync_cursor_capture();
        loop {
            let frame = match self.pool.TryGetNextFrame() {
                Ok(f) => f,
                Err(e) => {
                    if !self.diag_done.get() {
                        self.diag_done.set(true);
                        eprintln!("[wgc] TryGetNextFrame error first time: {:?}", e);
                    }
                    return false; // no new frame
                }
            };
            if !self.diag_done.get() {
                self.diag_done.set(true);
                eprintln!("[wgc] got first frame OK");
            }
            let surface = match frame.Surface() {
                Ok(s) => s,
                Err(e) => { if !self.diag_done.get() { self.diag_done.set(true); eprintln!("[wgc] Surface() failed: {:?}", e); } return false; }
            };
            // IDirect3DSurface is NOT directly castable to ID3D11Texture2D;
            // must go through IDirect3DDxgiInterfaceAccess::GetInterface().
            let access: IDirect3DDxgiInterfaceAccess = match surface.cast() {
                Ok(a) => a,
                Err(e) => { if !self.diag_done.get() { self.diag_done.set(true); eprintln!("[wgc] cast access failed: {:?}", e); } return false; }
            };
            let src: ID3D11Texture2D = match unsafe { access.GetInterface() } {
                Ok(t) => t,
                Err(e) => { if !self.diag_done.get() { self.diag_done.set(true); eprintln!("[wgc] GetInterface failed: {:?}", e); } return false; }
            };
            // 每帧校验帧尺寸是否仍等于建池时的 item.Size()。社区 streaming 项目
            // （含 OBS）都是每帧校验描述符、不匹配就重建会话，绝不带着错位尺寸
            // 继续跑。目标纹理现在是岛体大小，不再要求与帧同尺寸。
            use windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC;
            let mut sd = unsafe { std::mem::zeroed::<D3D11_TEXTURE2D_DESC>() };
            let mut dd = unsafe { std::mem::zeroed::<D3D11_TEXTURE2D_DESC>() };
            unsafe { src.GetDesc(&mut sd); dst.GetDesc(&mut dd); }
            if !self.size_checked.get() {
                self.size_checked.set(true);
                eprintln!("[wgc] first frame src {}x{} dst(crop) {}x{}", sd.Width, sd.Height, dd.Width, dd.Height);
            }
            if sd.Width != self.width || sd.Height != self.height {
                self.size_mismatch.store(true, Ordering::Relaxed);
                if !self.size_warned.swap(true, Ordering::Relaxed) {
                    let m = format!("frame size {}x{} != pool {}x{}, signal rebuild",
                                    sd.Width, sd.Height, self.width, self.height);
                    eprintln!("[wgc] {}", m);
                    crate::wgc::log(&format!("wgc: {}", m));
                }
                return false;
            }
            self.size_warned.store(false, Ordering::Relaxed);
            let Some((x, y, w, h)) = clamped_crop(crop, (self.width, self.height), (dd.Width, dd.Height)) else {
                return false;
            };
            let box_ = D3D11_BOX {
                left: x, top: y, front: 0,
                right: x + w, bottom: y + h, back: 1,
            };
            unsafe { ctx.CopySubresourceRegion(dst, 0, 0, 0, 0, &src, 0, Some(&box_)) };
            return true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clamped_crop;

    #[test]
    fn crop_is_clamped_to_frame_and_destination() {
        assert_eq!(clamped_crop((100, 50, 520, 270), (2560, 1440), (520, 270)),
                   Some((100, 50, 520, 270)));
        // 窗口在副屏负坐标 / 移出屏幕：夹到帧内，交给 shader saturate 补边。
        assert_eq!(clamped_crop((0, u32::MAX, 520, 270), (1920, 1080), (520, 270)),
                   Some((0, 1079, 520, 1)));
        // 目标纹理比裁剪区小：按目标尺寸截，避免 CopySubresourceRegion 越界。
        assert_eq!(clamped_crop((10, 10, 500, 300), (1920, 1080), (200, 100)),
                   Some((10, 10, 200, 100)));
        assert_eq!(clamped_crop((1920, 0, 10, 10), (1920, 1080), (10, 10)), Some((1919, 0, 1, 10)));
    }
}
