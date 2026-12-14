#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            // Avoid blank transparent WebKitGTK surfaces on Wayland/NVIDIA/WSLg when DRM DMA-BUF fails.
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
        if std::env::var_os("WSL_DISTRO_NAME").is_some()
            && std::env::var_os("GDK_BACKEND").is_none()
        {
            // WSLg Weston leaves transparent Wayland WebKitGTK subsurfaces invisible; XWayland renders reliably.
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    quotapulse_lib::run();
}
